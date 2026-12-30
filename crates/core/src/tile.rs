//! Candidates that spell the phrase: tile its real spelling with chunks.
//!
//! The phonetic generator in [`crate::search`] spells phone by phone, so it rarely produces a
//! word's actual spelling. But an English TTS reads real spellings most reliably, and the
//! community's best messages tile the English spelling directly: `ꃬꏜ몰ꄂf록` is
//! ve·ry·mol·dy·f·rog, `ㅊ헻ㅋ힘` is c·hec·k·him. For a username, tiling its letters makes the TTS
//! read it exactly as it would read the name itself.
//!
//! This tiles the phrase's letters with chunks within the budget. A space between words is
//! optional (it costs a unit; `spaces: false` never spends one), and a chunk that ends in a
//! word boundary (CJK `嬶` "Kaka ") can end a word and supply that space itself. Counting
//! graphemes, a letter after any character, a space included, may be a combining letter that
//! joins it for free, so a phrase can be spelled literally: `lͤͭ ͥͭ ͬͥͩͤ` is "let it ride" in 3
//! graphemes. Letters with no combining form (j, q, y) need a character of their own. Up to
//! `max_edits` letter edits are
//! allowed: dropping a target letter (silent or doubled letters: `doug` → `dug`), swapping it
//! for a similar letter (vowels for vowels, c/k/q, s/z, f/v, g/j), or spelling `ks`/`cks`/`cs`
//! as `x` (`chucks` → `chux`). A number is spelled as its words (`82` → "eighty two"), or matched
//! by a number chunk with the same digits (`100,000` → `҈` "*100.000*"). A symbol the model says
//! is spelled as its word, and the words `at`, `and`, `plus`, `percent` may be spelled by their
//! symbol. The reranker decides which tilings actually sound right.
//!
//! The tiler is exact: it returns the cheapest distinct spellings, each as its cheapest tiling,
//! fewest edits first, where the cost is what the re-rank charges a string for its scripts and
//! its length ([`Charges`]). One spelling can have millions of tilings (most letters can also be
//! a mark, and with conjoining jamo an L, V or T), so it doesn't enumerate them. A backward pass
//! finds the least cost of finishing from every state (position, join state, edits and units
//! left); a best-first search then uses it as an exact bound, so it only ever extends tilings
//! that can be finished, cheapest first.

use crate::chunks::{BOUNDARY, ChunkKind, ChunkSet, Trie, symbol_word};
use crate::model::ModelProfile;
use crate::reading::{number_end, number_token_words, reading_key};
use crate::search::{Join, Limits};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// One piece of the phrase, as the model would say it.
enum Piece {
    /// Lowercase letters of a word, or the word a symbol is read as.
    Word(Vec<u8>),
    /// A number: its digits, and the words it is read as.
    Number(String, Vec<&'static str>),
    /// Something else, which only a chunk with the same text can spell.
    Other(String),
}

/// One word, or part of the phrase, to cover.
enum Seg {
    /// Lowercase letters of a word, and chunks that may stand for this word and the ones after
    /// it, for `span` words in all (`@` for "at", `҈` for "one hundred thousand").
    Letters {
        letters: Vec<u8>,
        whole: Vec<u32>,
        span: usize,
    },
    /// Text that only these chunks spell.
    Fixed(Vec<u32>),
}

/// Letters that can be written another way, sounding the same, at the cost of one edit. (Single
/// letters for each other: [`similar`].)
const REWRITES: [(&[u8], &[u8]); 6] = [
    (b"cks", b"x"),
    (b"ks", b"x"),
    (b"cs", b"x"),
    (b"ck", b"k"),
    (b"f", b"ph"),
    (b"y", b"ee"),
];

/// What a tiling is charged, in the re-rank's own terms: its script risk and its length.
#[derive(Clone, Copy)]
pub(crate) struct Charges {
    /// Multiplier on a codepoint's script risk ([`crate::Predict::risk_scale`]).
    pub(crate) risk_scale: f32,
    /// Per unit (a grapheme, or a codepoint when counting those).
    pub(crate) unit: f32,
    /// Per codepoint, on top.
    pub(crate) codepoint: f32,
}

/// How to tile: the budget, the edits allowed, how many spellings to return, whether a space
/// may separate words, and what tilings are ranked by.
pub(crate) struct Spelling {
    pub(crate) lim: Limits,
    pub(crate) max_edits: usize,
    pub(crate) limit: usize,
    pub(crate) spaces: bool,
    pub(crate) charges: Charges,
}

/// Costs are whole numbers, so that sums compare exactly: this many per point of fidelity.
const COST_SCALE: f32 = 100_000.0;

/// The most states to tabulate (256 MB). Only a text of hundreds of letters, with a budget of
/// dozens of graphemes that the codepoint cap also limits, needs more; it gets no spelled tilings.
const MAX_STATES: usize = 1 << 26;

/// No way to finish.
const NEVER: u32 = u32::MAX;

/// Letters that can stand in for each other at the cost of one edit.
fn similar(a: u8, b: u8) -> bool {
    const CLASSES: [&[u8]; 6] = [b"aeiouy", b"ckq", b"sz", b"fv", b"gj", b"iy"];
    a != b && CLASSES.iter().any(|c| c.contains(&a) && c.contains(&b))
}

fn alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// One way on from a position: a chunk, or nothing (the next word runs on, or a dropped letter).
struct Arc {
    to: u32,
    edits: u32,
    chunk: Option<u32>,
    /// Cost of the chunk itself, without its units.
    cost: u32,
    /// Units the chunk adds and the join state after it, by the state before it. `None`: it
    /// can't follow (a combining letter can't start the text).
    after: [Option<(u32, u8)>; Join::ALL.len()],
}

/// A partial tiling: where it is and what it may still spend.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct State {
    pos: u32,
    join: u8,
    edits: u32,
    units: u32,
    codepoints: u32,
}

/// The phrase as a graph: positions between its letters, words apart, and the arcs from each.
struct Graph {
    arcs: Vec<Vec<Arc>>,
    /// Sizes of the budget dimensions: the most units and codepoints left, at the start.
    units: u32,
    codepoints: u32,
    /// Whether the unit budget can bind; otherwise units aren't tracked.
    budgeted: bool,
    /// Whether the codepoint cap can bind; otherwise codepoints aren't tracked.
    capped: bool,
    unit_cost: u32,
}

impl Graph {
    fn new(chunks: &ChunkSet, profile: &ModelProfile, segs: &[Seg], how: &Spelling) -> Graph {
        let lim = &how.lim;
        let cost = |x: f32| (x * COST_SCALE).round() as u32;
        let arc = |to: usize, edits: usize, chunk: Option<u32>| Arc {
            to: to as u32,
            edits: edits as u32,
            chunk,
            cost: chunk.map_or(0, |c| {
                let risk = profile.script(chunks.get(c).script).risk;
                cost(risk * how.charges.risk_scale) + cost(how.charges.codepoint)
            }),
            after: Join::ALL.map(|j| match chunk {
                None => Some((0, j.index() as u8)),
                Some(_) if !lim.graphemes => Some((1, Join::Base.index() as u8)),
                Some(c) if chunks.get(c).script.joins() && !j.joinable() => None,
                Some(c) => {
                    let (units, next) = j.after(chunks.get(c), lim.jamo);
                    Some((u32::from(units), next.index() as u8))
                }
            }),
        };
        let trie = &chunks.trie;
        let space = trie
            .step(Trie::ROOT, BOUNDARY)
            .and_then(|n| trie.chunk_at(n))
            .filter(|_| how.spaces);
        let words: Vec<Option<Lattice>> = segs
            .iter()
            .map(|seg| match seg {
                Seg::Letters { letters, .. } => Some(Lattice::new(letters)),
                Seg::Fixed(_) => None,
            })
            .collect();
        // Positions up to `ends[k]` are word `k`'s; the one after starts the next, or is the goal.
        let mut next = 0;
        let ends: Vec<usize> = words
            .iter()
            .map(|word| {
                let end = next + word.as_ref().map_or(1, Lattice::end);
                next = end + 1;
                end
            })
            .collect();
        let mut arcs: Vec<Vec<Arc>> = Vec::new();
        for (k, seg) in segs.iter().enumerate() {
            let (base, end) = (arcs.len(), ends[k]);
            match (seg, &words[k]) {
                (Seg::Fixed(options), _) => {
                    arcs.push(options.iter().map(|&c| arc(end, 0, Some(c))).collect());
                }
                (Seg::Letters { whole, span, .. }, word) => {
                    let word = word.as_ref().expect("a word has a lattice");
                    for at in 0..word.end() {
                        let mut found = Vec::new();
                        let from = (Trie::ROOT, at, 0);
                        walk(chunks, lim, word, from, how.max_edits, &mut found);
                        found.sort_unstable();
                        found.dedup();
                        let mut out: Vec<Arc> = found
                            .into_iter()
                            .map(|(to, edits, spaced, chunk)| {
                                arc(base + to + usize::from(spaced), edits, Some(chunk))
                            })
                            .collect();
                        if at == 0 {
                            let end = ends[k + span - 1];
                            out.extend(whole.iter().map(|&c| arc(end, 0, Some(c))));
                        }
                        // Drop this letter.
                        if how.max_edits > 0
                            && let Ok(i) = word.letters.binary_search(&at)
                        {
                            out.push(arc(base + word.letters[i + 1], 1, None));
                        }
                        arcs.push(out);
                    }
                }
            }
            // Between words: run on, or spend a unit on a space.
            let mut out = vec![arc(end + 1, 0, None)];
            if k + 1 < segs.len()
                && let Some(space) = space
            {
                let mut space = arc(end + 1, 0, Some(space));
                // Not at the start of the text, after dropping the whole first word.
                space.after[Join::Start.index()] = None;
                out.push(space);
            }
            arcs.push(out);
        }
        // Every arc with a chunk moves on at least one position, so no tiling is longer.
        let longest = arcs.len() as u32;
        let fit = |x: usize| u32::try_from(x).unwrap_or(u32::MAX).min(longest);
        let capped = lim.graphemes && fit(lim.cap) < longest;
        // A unit takes at least a codepoint.
        let budgeted = fit(lim.max) < if capped { fit(lim.cap) } else { longest };
        Graph {
            units: if budgeted { fit(lim.max) } else { 0 },
            codepoints: if capped { fit(lim.cap) } else { 0 },
            budgeted,
            capped,
            unit_cost: cost(how.charges.unit),
            arcs,
        }
    }

    fn goal(&self) -> u32 {
        self.arcs.len() as u32
    }

    /// The state after `arc` from `s`, and the arc's cost, if the budget allows it.
    fn step(&self, s: State, arc: &Arc) -> Option<(State, u32)> {
        let (units, join) = arc.after[s.join as usize]?;
        let codepoints = u32::from(self.capped && arc.chunk.is_some());
        let next = State {
            pos: arc.to,
            join,
            edits: s.edits.checked_sub(arc.edits)?,
            units: s.units.checked_sub(if self.budgeted { units } else { 0 })?,
            codepoints: s.codepoints.checked_sub(codepoints)?,
        };
        Some((next, arc.cost + units * self.unit_cost))
    }
}

/// The least cost of reaching the goal from every state, spending exactly its edits.
struct Finish {
    cost: Vec<u32>,
    edits: usize,
    units: usize,
    codepoints: usize,
}

impl Finish {
    /// `None` if the table would pass [`MAX_STATES`].
    fn new(g: &Graph, max_edits: usize) -> Option<Finish> {
        let mut f = Finish {
            cost: Vec::new(),
            edits: max_edits.checked_add(1)?,
            units: g.units as usize + 1,
            codepoints: g.codepoints as usize + 1,
        };
        let goal = g.goal();
        let sizes = [goal as usize + 1, f.edits, f.units, f.codepoints];
        let states = sizes
            .into_iter()
            .try_fold(Join::ALL.len(), usize::checked_mul)
            .filter(|&n| n <= MAX_STATES)?;
        f.cost = vec![NEVER; states];
        for pos in (0..=goal).rev() {
            for join in 0..Join::ALL.len() as u8 {
                for edits in 0..f.edits as u32 {
                    for units in 0..f.units as u32 {
                        for codepoints in 0..f.codepoints as u32 {
                            let s = State {
                                pos,
                                join,
                                edits,
                                units,
                                codepoints,
                            };
                            let best = if pos == goal {
                                if edits == 0 { 0 } else { NEVER }
                            } else {
                                g.arcs[pos as usize]
                                    .iter()
                                    .filter_map(|a| g.step(s, a))
                                    .map(|(next, c)| f.get(next).saturating_add(c))
                                    .min()
                                    .unwrap_or(NEVER)
                            };
                            let at = f.index(s);
                            f.cost[at] = best;
                        }
                    }
                }
            }
        }
        Some(f)
    }

    fn index(&self, s: State) -> usize {
        let i = s.pos as usize * Join::ALL.len() + s.join as usize;
        let i = i * self.edits + s.edits as usize;
        let i = i * self.units + s.units as usize;
        i * self.codepoints + s.codepoints as usize
    }

    fn get(&self, s: State) -> u32 {
        self.cost[self.index(s)]
    }
}

/// The ways to spell a word, letter by letter. Nodes `0..=end` are in order, so every step goes
/// forward: a node before each letter of the word, and one between the letters of a rewrite.
struct Lattice {
    steps: Vec<Vec<Step>>,
    /// The node before each letter of the word, then the end.
    letters: Vec<usize>,
}

struct Step {
    to: usize,
    letter: u8,
    edits: usize,
}

impl Lattice {
    fn new(word: &[u8]) -> Lattice {
        let rewrites = |i: usize| {
            REWRITES
                .iter()
                .filter(move |(from, _)| word[i..].starts_with(from))
        };
        let mut letters = vec![0];
        for i in 0..word.len() {
            let between: usize = rewrites(i).map(|(_, to)| to.len() - 1).sum();
            letters.push(letters[i] + 1 + between);
        }
        let mut steps: Vec<Vec<Step>> = Vec::new();
        steps.resize_with(letters[word.len()], Vec::new);
        for (i, &want) in word.iter().enumerate() {
            let (at, next) = (letters[i], letters[i + 1]);
            let mut add = |from: usize, to, letter, edits| {
                steps[from].push(Step { to, letter, edits });
            };
            add(at, next, want, 0);
            for alt in (b'a'..=b'z').filter(|&alt| similar(want, alt)) {
                add(at, next, alt, 1);
            }
            let mut between = at + 1;
            for (from, to) in rewrites(i) {
                let (last, first) = to.split_last().expect("a rewrite to something");
                let mut node = at;
                for &letter in first {
                    add(node, between, letter, usize::from(node == at));
                    node = between;
                    between += 1;
                }
                add(
                    node,
                    letters[i + from.len()],
                    *last,
                    usize::from(node == at),
                );
            }
        }
        Lattice { steps, letters }
    }

    fn end(&self) -> usize {
        self.steps.len()
    }
}

/// Every chunk that spells a way on from node `at` of the word, within the edit budget, as (node
/// it ends at, edits, whether it includes the space after the word, chunk).
fn walk(
    chunks: &ChunkSet,
    lim: &Limits,
    word: &Lattice,
    (node, at, edits): (u32, usize, usize),
    budget: usize,
    found: &mut Vec<(usize, usize, bool, u32)>,
) {
    let trie = &chunks.trie;
    if node != Trie::ROOT {
        found.extend(trie.chunk_at(node).map(|c| (at, edits, false, c)));
        if lim.graphemes {
            found.extend(trie.joins_at(node).iter().map(|&c| (at, edits, false, c)));
        }
        if at == word.end()
            && let Some(chunk) = trie.step(node, BOUNDARY).and_then(|n| trie.chunk_at(n))
        {
            found.push((at, edits, true, chunk));
        }
    }
    for step in word.steps.get(at).into_iter().flatten() {
        let next = if lim.graphemes {
            trie.step_any(node, step.letter)
        } else {
            trie.step(node, step.letter)
        };
        if let Some(next) = next
            && edits + step.edits <= budget
        {
            let from = (next, step.to, edits + step.edits);
            walk(chunks, lim, word, from, budget, found);
        }
    }
}

/// The phrase's pieces: its words, with numbers as the model reads them and symbols as the words
/// they stand for, which is what the phrase says whether or not the model reads them. Other
/// punctuation has nothing to say, and doesn't end a word (`don't`, `well-known`).
fn pieces(profile: &ModelProfile, phrase: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    for token in phrase.split_whitespace() {
        let chars: Vec<char> = token.chars().collect();
        let before = out.len();
        let mut word: Vec<u8> = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            i += 1;
            let piece = if c.is_ascii_alphabetic() {
                word.push(c.to_ascii_lowercase() as u8);
                continue;
            } else if c.is_ascii_digit() {
                let start = i - 1;
                i = number_end(&chars, start);
                let number: String = chars[start..i].iter().collect();
                let words = number_token_words(&number, profile.reader.four_digit_pairs);
                if words.is_empty() {
                    // Too long to read.
                    Piece::Other(alnum(&number))
                } else {
                    Piece::Number(alnum(&number), words)
                }
            } else if let Some(symbol) = symbol_word(c) {
                Piece::Word(symbol.into())
            } else {
                continue;
            };
            if !word.is_empty() {
                out.push(Piece::Word(std::mem::take(&mut word)));
            }
            out.push(piece);
        }
        if !word.is_empty() {
            out.push(Piece::Word(word));
        } else if out.len() == before && !alnum(token).is_empty() {
            out.push(Piece::Other(alnum(token)));
        }
    }
    out
}

/// How many letters it takes to spell `phrase`, numbers and symbols as words.
pub(crate) fn letters(phrase: &str, profile: &ModelProfile) -> usize {
    pieces(profile, phrase)
        .iter()
        .map(|piece| match piece {
            Piece::Word(word) => word.len(),
            Piece::Number(_, words) => words.iter().map(|w| w.len()).sum(),
            Piece::Other(_) => 0,
        })
        .sum()
}

/// What to cover, or `None` if the phrase has something we can't spell.
fn segments(chunks: &ChunkSet, profile: &ModelProfile, phrase: &str) -> Option<Vec<Seg>> {
    let mut fixed: HashMap<String, Vec<u32>> = HashMap::new();
    let mut symbols: HashMap<&str, Vec<u32>> = HashMap::new();
    for (i, c) in chunks.chunks.iter().enumerate() {
        if c.kind == ChunkKind::Phonetic {
            fixed.entry(alnum(&c.latin)).or_default().push(i as u32);
            let mut it = c.latin.trim().chars();
            if let (Some(sym), None) = (it.next(), it.next())
                && let Some(word) = profile.reader.symbol_word(sym)
            {
                symbols.entry(word).or_default().push(i as u32);
            }
        }
    }
    let mut segs = Vec::new();
    for piece in pieces(profile, phrase) {
        match piece {
            Piece::Word(letters) => {
                let whole = std::str::from_utf8(&letters)
                    .ok()
                    .and_then(|w| symbols.get(w))
                    .cloned()
                    .unwrap_or_default();
                segs.push(Seg::Letters {
                    letters,
                    whole,
                    span: 1,
                });
            }
            Piece::Number(digits, words) => {
                // A chunk for the number stands for all its words, from the first.
                let mut whole = fixed.get(&digits).cloned().unwrap_or_default();
                let mut span = words.len();
                for word in words {
                    segs.push(Seg::Letters {
                        letters: word.into(),
                        whole: std::mem::take(&mut whole),
                        span: std::mem::replace(&mut span, 1),
                    });
                }
            }
            Piece::Other(text) => segs.push(Seg::Fixed(fixed.get(&text)?.clone())),
        }
    }
    Some(segs)
}

/// A partial tiling in the search. The order is the search's: the least cost of the whole tiling,
/// then the smallest text, which finds equally cheap tilings in text order.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Partial {
    /// The cost so far plus the least cost of finishing.
    total: u32,
    text: String,
    /// The letters `text` spells, with its boundaries as spaces, and the capitals that may
    /// change how it is read.
    spelled: String,
    cost: u32,
    state: State,
}

/// The best tilings of `phrase`'s spelling within `how.lim`, with ≤ `how.max_edits` letter
/// edits: the cheapest tiling ([`Charges`]) of each of the `how.limit` best spellings, fewest
/// edits first, then cheapest. Returns (text, edits). Without `how.spaces`, words are only
/// separated by chunks that end in a boundary (`嬶` "Kaka ").
pub(crate) fn tile(
    chunks: &ChunkSet,
    profile: &ModelProfile,
    phrase: &str,
    how: &Spelling,
) -> Vec<(String, usize)> {
    let segs = match segments(chunks, profile, phrase) {
        Some(segs) if !segs.is_empty() => segs,
        _ => return Vec::new(),
    };
    let g = Graph::new(chunks, profile, &segs, how);
    let Some(finish) = Finish::new(&g, how.max_edits) else {
        return Vec::new();
    };
    let mut out: Vec<(String, usize)> = Vec::new();
    let mut spellings: HashSet<String> = HashSet::new();
    for edits in 0..=how.max_edits {
        if out.len() >= how.limit {
            break;
        }
        cheapest(chunks, &g, &finish, edits as u32, &mut |text, spelled| {
            // Tilings that spell the same words read alike, so the first is enough. (Dropping a
            // whole word can leave two spaces.)
            let words = reading_key(&spelled.split_whitespace().collect::<Vec<_>>().join(" "));
            if !words.is_empty() && spellings.insert(words) {
                out.push((text, edits));
            }
            out.len() < how.limit
        });
    }
    out
}

/// Append a chunk's letters to the letters spelled so far. A lone capital that a lowercase letter
/// follows is inside a word, where its case isn't heard, so it is lowered: tilings that will read
/// alike then count as the same.
fn push_cased(spelled: &mut String, letters: &str) {
    let mut last = spelled.bytes().rev();
    let lone = last.next().is_some_and(|c| c.is_ascii_uppercase())
        && !last.next().is_some_and(|c| c.is_ascii_uppercase());
    if lone && letters.starts_with(|c: char| c.is_ascii_lowercase()) {
        let capital = spelled.pop().expect("it ends in a capital");
        spelled.push(capital.to_ascii_lowercase());
    }
    spelled.push_str(letters);
}

/// Give `keep` the tilings with exactly `edits` edits (text, letters spelled), cheapest first,
/// until it returns false. A spelling's cheapest tiling comes before its others.
fn cheapest(
    chunks: &ChunkSet,
    g: &Graph,
    finish: &Finish,
    edits: u32,
    keep: &mut dyn FnMut(String, &str) -> bool,
) {
    let start = State {
        pos: 0,
        join: Join::Start.index() as u8,
        edits,
        units: g.units,
        codepoints: g.codepoints,
    };
    let mut queue: BinaryHeap<Reverse<Partial>> = BinaryHeap::new();
    let mut seen: HashSet<(State, String)> = HashSet::new();
    if finish.get(start) != NEVER {
        queue.push(Reverse(Partial {
            total: finish.get(start),
            text: String::new(),
            spelled: String::new(),
            cost: 0,
            state: start,
        }));
    }
    while let Some(Reverse(p)) = queue.pop() {
        if p.state.pos == g.goal() {
            if !keep(p.text, &p.spelled) {
                return;
            }
            continue;
        }
        // The same letters spelled up to the same state: the first to get there was cheapest.
        if !seen.insert((p.state, p.spelled.clone())) {
            continue;
        }
        for arc in &g.arcs[p.state.pos as usize] {
            let Some((state, c)) = g.step(p.state, arc) else {
                continue;
            };
            let rest = finish.get(state);
            if rest == NEVER {
                continue;
            }
            let (mut text, mut spelled) = (p.text.clone(), p.spelled.clone());
            if let Some(chunk) = arc.chunk {
                let chunk = chunks.get(chunk);
                text.push(chunk.ch);
                push_cased(&mut spelled, &chunk.cased);
            }
            queue.push(Reverse(Partial {
                total: p.cost + c + rest,
                text,
                spelled,
                cost: p.cost + c,
                state,
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunks::{Script, Translit};
    use crate::count::{self, CountMode};
    use crate::model::{FLASH_V2_5, MULTILINGUAL_V2};

    /// The re-rank's charges on Flash ([`crate::search::SearchConfig`]).
    fn charges(graphemes: bool) -> Charges {
        Charges {
            risk_scale: 1.3,
            unit: 0.005,
            codepoint: if graphemes { 0.001 } else { 0.0 },
        }
    }

    #[test]
    fn capitals_count_only_where_they_are_heard() {
        let spell = |parts: &[&str]| {
            let mut s = String::new();
            parts.iter().for_each(|p| push_cased(&mut s, p));
            s
        };
        assert_eq!(spell(&["ri", "Z", "e"]), "rize");
        assert_eq!(spell(&["ri", "Z", " ", "e"]), "riZ e");
        assert_eq!(spell(&["ri", "Z", "N", "e"]), "riZNe");
    }

    /// Tilings counted in codepoints, as before grapheme counting.
    fn tiles(
        set: &ChunkSet,
        phrase: &str,
        max: usize,
        max_edits: usize,
        limit: usize,
        spaces: bool,
    ) -> Vec<(String, usize)> {
        let lim = Limits {
            graphemes: false,
            max,
            cap: 500,
            jamo: false,
        };
        let how = Spelling {
            lim,
            max_edits,
            limit,
            spaces,
            charges: charges(false),
        };
        tile(set, &FLASH_V2_5, phrase, &how)
    }

    /// Exact spellings within `max` graphemes, without jamo.
    fn tiles_in_graphemes(set: &ChunkSet, phrase: &str, max: usize) -> Vec<(String, usize)> {
        tile(set, &FLASH_V2_5, phrase, &in_graphemes(set, max, 0))
    }

    /// Up to 1000 spellings within `max` graphemes, with jamo if the set has them.
    fn in_graphemes(set: &ChunkSet, max: usize, max_edits: usize) -> Spelling {
        Spelling {
            lim: Limits {
                graphemes: true,
                max,
                cap: 500,
                jamo: set.chunks.iter().any(|c| c.script == Script::HangulJamo),
            },
            max_edits,
            limit: 1000,
            spaces: true,
            charges: charges(true),
        }
    }

    /// Plain letters a–z, a space, and the combining letters of U+0363–036F.
    fn letters_and_marks() -> ChunkSet {
        let mut t = Translit::default();
        for b in b'a'..=b'z' {
            t.map.insert(b as char, (b as char).to_string());
        }
        t.map.insert(' ', " ".into());
        for (c, l) in ('\u{363}'..='\u{36F}').zip("aeioucdhmrtvx".chars()) {
            t.map.insert(c, l.to_string());
        }
        ChunkSet::new(&t, &FLASH_V2_5, |_| true)
    }

    fn set() -> ChunkSet {
        let pairs = [
            ('b', "b"),
            ('a', "a"),
            ('d', "d"),
            ('r', "r"),
            ('e', "e"),
            ('m', "m"),
            ('바', "ba"),
            ('드', "deu"),
            ('림', "rim"),
            ('ꀊ', "a"),
            ('ꏒ', "re"),
            ('҈', "*100.000*"),
            (' ', " "),
            ('嬶', "Kaka "),
            ('ꍱ', "chux"),
            ('@', "@"),
        ];
        let t = Translit {
            map: pairs.iter().map(|&(c, s)| (c, s.to_string())).collect(),
        };
        ChunkSet::new(&t, &FLASH_V2_5, |s| FLASH_V2_5.script(s).default_on)
    }

    #[test]
    fn tiles_exact_spelling_first() {
        let out = tiles(&set(), "bad dream", 6, 2, 100, true);
        assert!(!out.is_empty());
        assert_eq!(out[0].1, 0, "an exact tiling exists");
        let texts: Vec<&str> = out.iter().map(|(t, _)| t.as_str()).collect();
        assert!(
            texts.contains(&"바ddream")
                || texts.contains(&"바d dream")
                || texts.iter().any(|t| t.starts_with('바')),
            "{texts:?}"
        );
        assert!(out.iter().all(|(t, _)| t.chars().count() <= 6));
    }

    /// Any budget the CLI or the binding takes works: past the phrase's length, it no longer
    /// prunes, and `usize::MAX` doesn't overflow the pruning bound.
    #[test]
    fn a_budget_past_the_phrase_is_no_limit() {
        let roomy = tiles(&set(), "bad dream", 100, 1, 1000, true);
        assert!(!roomy.is_empty());
        assert_eq!(tiles(&set(), "bad dream", usize::MAX, 1, 1000, true), roomy);
        assert_eq!(tiles_in_graphemes(&set(), "bad dream", usize::MAX), {
            tiles_in_graphemes(&set(), "bad dream", 100)
        });
    }

    #[test]
    fn spaced_chunks_x_and_symbols() {
        let out = tiles(&set(), "kaka chucks at bad", 6, 1, 1000, true);
        let texts: Vec<&str> = out.iter().map(|(t, _)| t.as_str()).collect();
        assert!(texts.contains(&"嬶ꍱ@바d"), "{texts:?}");
        assert!(out.iter().any(|(t, e)| t == "嬶ꍱ@바d" && *e == 1));
    }

    #[test]
    fn no_spaces_keeps_boundary_chunks() {
        let spaced = tiles(&set(), "bad dream", 8, 0, 1000, true);
        assert!(spaced.iter().any(|(t, _)| t.contains(' ')), "{spaced:?}");
        let out = tiles(&set(), "bad dream", 8, 0, 1000, false);
        assert!(
            !out.is_empty() && out.iter().all(|(t, _)| !t.contains(' ')),
            "{out:?}"
        );
        let out = tiles(&set(), "kaka bad", 6, 0, 1000, false);
        assert!(out.iter().any(|(t, _)| t == "嬶바d"), "{out:?}");
    }

    #[test]
    fn punctuation_is_skipped() {
        let out = tiles(&set(), "bad - bad", 6, 0, 100, true);
        assert!(
            !out.is_empty() && out.iter().all(|(t, _)| !t.contains('@')),
            "{out:?}"
        );
    }

    #[test]
    fn codepoints_never_join() {
        let mut t = Translit::default();
        for (c, l) in [('b', "b"), ('a', "a"), ('d', "d"), (' ', " ")] {
            t.map.insert(c, l.into());
        }
        // Combining `ͣ` "a", `ͩ` "d" and `ᷨ` "b" (which Flash drops, so no version).
        for (c, l) in [('\u{363}', "a"), ('\u{369}', "d"), ('\u{1DE8}', "b")] {
            t.map.insert(c, l.into());
        }
        let set = ChunkSet::new(&t, &FLASH_V2_5, |_| true);
        assert_eq!(set.joining(), 2);
        let out = tiles(&set, "bad dad", 8, 0, 1000, true);
        assert!(out.iter().any(|(t, _)| t == "bad dad"), "{out:?}");
        assert!(
            out.iter()
                .all(|(t, _)| t.chars().all(|c| !Script::of(c).joins())),
            "{out:?}"
        );
    }

    #[test]
    fn six_words_in_six_graphemes() {
        let set = letters_and_marks();
        let phrase = "let it ride to the car";
        let out = tiles_in_graphemes(&set, phrase, 6);
        let literal = "l\u{364}\u{36D} \u{365}\u{36D} \u{36C}\u{365}\u{369}\u{364} \
                       \u{36D}\u{366} \u{36D}\u{36A}\u{364} \u{368}\u{363}\u{36C}";
        assert!(out.iter().any(|(t, _)| t == literal), "{out:?}");
        for (t, e) in &out {
            assert_eq!(*e, 0);
            assert!(count::count(t, CountMode::Graphemes) <= 6, "{t:?}");
        }
        // Spaces are optional: run together, the whole phrase is marks on the `l`.
        let out = tiles_in_graphemes(&set, phrase, 1);
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0].0.chars().filter(|&c| c == 'l').count(), 1);
    }

    #[test]
    fn letters_with_no_mark_fall_back_to_plain_letters() {
        let set = letters_and_marks();
        // j and y have no combining letter: each needs its own grapheme, the o can join.
        let out = tiles_in_graphemes(&set, "joy", 2);
        assert_eq!(out, vec![("j\u{366}y".to_string(), 0)]);
        assert!(tiles_in_graphemes(&set, "joy", 1).is_empty());
        // With graphemes to spare, a plain letter: its risk is less than the mark's, by more
        // than the grapheme it costs.
        assert_eq!(tiles_in_graphemes(&set, "joy", 3)[0].0, "joy");
    }

    #[test]
    fn jamo_join_by_type() {
        let mut t = Translit::default();
        for (c, l) in [
            ('n', "n"),
            ('t', "t"),
            ('e', "e"),
            ('ᄂ', "n"),
            ('ᆫ', "n"),
            ('테', "te"),
        ] {
            t.map.insert(c, l.into());
        }
        let set = ChunkSet::new(&t, &FLASH_V2_5, |_| true);
        // L `ᄂ`, LV `테`, T `ᆫ`: one grapheme. A jamo L that doesn't join still lets `테` join it.
        let out = tile(&set, &FLASH_V2_5, "nten", &in_graphemes(&set, 1, 0));
        assert_eq!(out, vec![("\u{1102}테\u{11AB}".to_string(), 0)]);
        // With graphemes to spare, the same spelling with the least script risk, then the
        // fewest graphemes: jamo have no risk on Flash (exp22).
        let out = tile(&set, &FLASH_V2_5, "nten", &in_graphemes(&set, 3, 0));
        assert_eq!(out, vec![("\u{1102}테\u{11AB}".to_string(), 0)]);
    }

    #[test]
    fn numbers_use_number_chunks() {
        let out = tiles(&set(), "100,000 bad", 6, 0, 100, true);
        assert!(out.iter().any(|(t, _)| t.starts_with('҈')), "{out:?}");
    }

    /// The spellings of `phrase` in plain letters: a–z, a space, `extra` chunks, no edits.
    fn spelled_out(phrase: &str, extra: &[(char, &str)], profile: &ModelProfile) -> Vec<String> {
        let mut t = Translit::default();
        for c in ('a'..='z').chain([' ']) {
            t.map.insert(c, c.into());
        }
        for &(c, l) in extra {
            t.map.insert(c, l.into());
        }
        let set = ChunkSet::new(&t, profile, |_| true);
        let how = in_graphemes(&set, 60, 0);
        let mut out: Vec<String> = tile(&set, profile, phrase, &how)
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        out.sort();
        out
    }

    #[test]
    fn numbers_are_spelled_as_words() {
        let out = |p| spelled_out(p, &[], &FLASH_V2_5);
        assert_eq!(out("82"), ["eighty two", "eightytwo"]);
        assert_eq!(out("17"), ["seventeen"]);
        assert_eq!(out("17"), out("seventeen"));
        assert_eq!(out("in 82 countries"), out("in eighty two countries"));
        assert_eq!(out("3.5"), out("three point five"));
        // Inside a word too: the reader says these digits.
        assert_eq!(out("gr8"), ["gr eight", "greight"]);
        assert_eq!(out("mp3s"), out("mp three s"));
    }

    #[test]
    fn a_number_with_its_own_chunk_is_also_spelled() {
        let extra = [('҈', "*100.000*"), ('㏩', "10")];
        let out = |p| spelled_out(p, &extra, &FLASH_V2_5);
        assert_eq!(out("10"), ["ten", "㏩"]);
        // The chunk stands for all of the number's words, and what follows goes on after them.
        let all = out("100,000 bad");
        for want in ["҈bad", "҈ bad", "one hundred thousand bad"] {
            assert!(all.iter().any(|t| t == want), "{want}: {all:?}");
        }
        assert!(!all.iter().any(|t| t.contains("҈hundred")), "{all:?}");
    }

    #[test]
    fn symbols_are_spelled_as_the_words_the_model_says() {
        let extra = [('%', "%")];
        let out = spelled_out("100%", &extra, &FLASH_V2_5);
        for want in ["one hundred percent", "one hundred%"] {
            assert!(out.iter().any(|t| t == want), "{want}: {out:?}");
        }
        assert!(!out.iter().any(|t| t == "one hundred"), "{out:?}");
        assert_eq!(
            spelled_out("5 @ 6", &[], &FLASH_V2_5),
            spelled_out("five at six", &[], &FLASH_V2_5)
        );
        // Multilingual v2 doesn't read `@`, so there the word has to be spelled.
        let extra = [('@', "@")];
        let has_sign = |p| {
            spelled_out("5 @ 6", &extra, p)
                .iter()
                .any(|t| t.contains('@'))
        };
        assert!(has_sign(&FLASH_V2_5));
        assert!(!has_sign(&MULTILINGUAL_V2));
        assert_eq!(
            spelled_out("5 @ 6", &extra, &MULTILINGUAL_V2),
            spelled_out("five at six", &extra, &MULTILINGUAL_V2)
        );
    }

    #[test]
    fn four_digit_numbers_are_spelled_as_the_model_reads_them() {
        let out = |p, m| spelled_out(p, &[], m);
        let v2 = crate::model::for_model("eleven_flash_v2").unwrap();
        assert_eq!(out("in 1984", v2), out("in nineteen eighty four", v2));
        assert_eq!(letters("1984", &FLASH_V2_5), "nineteeneightyfour".len());
        assert_eq!(
            letters("1984", &MULTILINGUAL_V2),
            "onethousandninehundredeightyfour".len()
        );
    }

    #[test]
    fn a_long_number_counts_as_its_letters() {
        assert_eq!(letters("bad 82 !", &FLASH_V2_5), 3 + 9);
        assert_eq!(letters("it's 100%", &FLASH_V2_5), 3 + 10 + 7);
    }

    /// Letters, marks, syllables, conjoining jamo, a space and a chunk with its own boundary.
    fn mixed() -> ChunkSet {
        let mut t = Translit::default();
        for (c, l) in [
            ('b', "b"),
            ('a', "a"),
            ('n', "n"),
            ('d', "d"),
            ('k', "k"),
            ('x', "x"),
            (' ', " "),
            ('\u{363}', "a"),
            ('\u{369}', "d"),
            ('\u{36F}', "x"),
            ('바', "ba"),
            ('나', "na"),
            ('안', "an"),
            ('ᄇ', "b"),
            ('ᄂ', "n"),
            ('ᅡ', "a"),
            ('ᆫ', "n"),
            ('ᆨ', "k"),
            ('ꀊ', "a"),
            ('Ꮎ', "na"),
            ('嬶', "Kaka "),
            ('e', "e"),
            ('p', "p"),
            ('\u{364}', "e"),
            ('\u{36A}', "h"),
            ('ᇁ', "p"),
            ('박', "bak"),
        ] {
            t.map.insert(c, l.into());
        }
        ChunkSet::new(&t, &FLASH_V2_5, |_| true)
    }

    /// Every spelling of `words` with up to `edits` edits, boundaries included, with its fewest
    /// edits: written apart from the tiler, letter by letter.
    fn spellings(words: &[&str], edits: usize) -> HashMap<String, usize> {
        let mut all: HashMap<String, usize> = HashMap::from([(String::new(), 0)]);
        for (k, word) in words.iter().enumerate() {
            // (letters covered, spelled so far) → edits.
            let mut at: Vec<HashMap<String, usize>> = vec![HashMap::new(); word.len() + 1];
            at[0] = all;
            let put = |m: &mut HashMap<String, usize>, s: String, e: usize| {
                if e <= edits {
                    let old = m.entry(s).or_insert(e);
                    *old = e.min(*old);
                }
            };
            for i in 0..word.len() {
                for (s, e) in at[i].clone() {
                    let want = word.as_bytes()[i];
                    put(&mut at[i + 1], format!("{s}{}", want as char), e);
                    put(&mut at[i + 1], s.clone(), e + 1);
                    for alt in (b'a'..=b'z').filter(|&alt| similar(want, alt)) {
                        put(&mut at[i + 1], format!("{s}{}", alt as char), e + 1);
                    }
                    for (from, to) in [
                        ("cks", "x"),
                        ("ks", "x"),
                        ("cs", "x"),
                        ("ck", "k"),
                        ("f", "ph"),
                        ("y", "ee"),
                    ] {
                        if word[i..].starts_with(from) {
                            put(&mut at[i + from.len()], format!("{s}{to}"), e + 1);
                        }
                    }
                }
            }
            all = at.pop().expect("the word's end");
            if k + 1 < words.len() {
                for (s, e) in all.clone() {
                    put(&mut all, format!("{s} "), e);
                }
            }
        }
        all.remove("");
        all
    }

    /// The least [`Charges`] of writing `spelled` within `max` graphemes, by trying every
    /// string of chunks and counting its graphemes as UAX #29 does.
    fn brute_force(set: &ChunkSet, spelled: &str, max: usize) -> Option<u32> {
        fn go(set: &ChunkSet, rest: &str, text: &mut String, max: usize, best: &mut Option<u32>) {
            if rest.is_empty() {
                let units = count::count(text, CountMode::Graphemes);
                if units <= max && !Script::of(text.chars().next().expect("a chunk")).joins() {
                    let c = charge(text);
                    *best = Some(best.map_or(c, |b| b.min(c)));
                }
                return;
            }
            for c in &set.chunks {
                // A chunk may bring the space after the last word, which says nothing.
                let after = rest
                    .strip_prefix(c.latin.as_str())
                    .or((c.latin.len() > 1 && c.latin.trim_end() == rest).then_some(""));
                if let Some(after) = after {
                    text.push(c.ch);
                    go(set, after, text, max, best);
                    text.pop();
                }
            }
        }
        let mut best = None;
        go(set, spelled, &mut String::new(), max, &mut best);
        best
    }

    /// What `text` is charged, counted from the string itself.
    fn charge(text: &str) -> u32 {
        let c = charges(true);
        let cost = |x: f32| (x * COST_SCALE).round() as u32;
        let units = count::count(text, CountMode::Graphemes) as u32;
        let chars = text.chars().map(|ch| {
            let risk = FLASH_V2_5.script(Script::of(ch)).risk;
            cost(risk * c.risk_scale) + cost(c.codepoint)
        });
        chars.sum::<u32>() + units * cost(c.unit)
    }

    /// Every spelling that fits is found, once, with its fewest edits and as its cheapest
    /// tiling, and the results are in order.
    #[test]
    fn matches_brute_force() {
        let set = mixed();
        for (phrase, edits) in [
            ("banana", 0),
            ("band", 1),
            ("naan", 2),
            ("kaka ban", 0),
            ("bad nan", 1),
            ("backs an", 1),
            ("a ban", 1),
            ("back", 1),
            ("any fad", 2),
        ] {
            let words: Vec<&str> = phrase.split(' ').collect();
            for max in 1..=5 {
                let mut want: HashMap<String, (usize, u32)> = HashMap::new();
                for (s, e) in spellings(&words, edits) {
                    // A dropped word leaves a space that says nothing.
                    if s.starts_with(' ') {
                        continue;
                    }
                    let trimmed = s.split_whitespace().collect::<Vec<_>>().join(" ");
                    let Some(c) = brute_force(&set, &s, max) else {
                        continue;
                    };
                    let old = want.entry(trimmed).or_insert((e, c));
                    *old = (*old).min((e, c));
                }
                let mut how = in_graphemes(&set, max, edits);
                how.limit = usize::MAX;
                let got = tile(&set, &FLASH_V2_5, phrase, &how);
                let of = |text: &str| -> String {
                    let latin = |ch| set.chunks.iter().find(|c| c.ch == ch).expect("a chunk");
                    let s: String = text.chars().map(|ch| latin(ch).latin.clone()).collect();
                    s.split_whitespace().collect::<Vec<_>>().join(" ")
                };
                let keys: Vec<(usize, u32)> = got.iter().map(|(t, e)| (*e, charge(t))).collect();
                assert!(keys.is_sorted(), "{phrase:?} in {max}: {got:?}");
                let found: HashMap<String, (usize, u32)> = got
                    .iter()
                    .zip(&keys)
                    .map(|((t, _), &k)| (of(t), k))
                    .collect();
                assert_eq!(found.len(), got.len(), "{phrase:?} in {max}: a repeat");
                assert_eq!(found, want, "{phrase:?} in {max} with {edits} edits");
                // A smaller limit gives the start of the same list.
                how.limit = 7;
                let first = tile(&set, &FLASH_V2_5, phrase, &how);
                assert_eq!(first, got[..got.len().min(7)], "{phrase:?} in {max}");
            }
        }
    }

    /// 60 letters, 20 words, with marks and jamo: more tilings than could be tried one by one.
    #[test]
    fn a_long_phrase_with_jamo() {
        let mut t = Translit::default();
        for c in letters_and_marks().chunks {
            t.map.insert(c.ch, c.latin);
        }
        for (range, letters) in [
            (
                '\u{1100}'..='\u{1112}',
                "g gg n d dd r m b bb s ss _ j jj c k t p h",
            ),
            ('\u{1161}'..='\u{1166}', "a ae ya yae eo e"),
            ('\u{11A8}'..='\u{11AF}', "g gg gs n nj nh d l"),
        ] {
            for (c, l) in range.zip(letters.split(' ')).filter(|(_, l)| *l != "_") {
                t.map.insert(c, l.into());
            }
        }
        let set = ChunkSet::new(&t, &FLASH_V2_5, |_| true);
        let phrase =
            "the red cat ate hot tomato and the mad rat had a hot red tea at the mat at home";
        for edits in [0, 2] {
            let mut how = in_graphemes(&set, 6, edits);
            how.limit = 400;
            let out = tile(&set, &FLASH_V2_5, phrase, &how);
            assert_eq!(out.len(), 400);
            for (t, _) in &out {
                assert!(count::count(t, CountMode::Graphemes) <= 6, "{t:?}");
            }
        }
    }

    /// A codepoint cap below what the graphemes allow is kept to, and found exactly.
    #[test]
    fn the_codepoint_cap_holds() {
        let set = mixed();
        let mut how = in_graphemes(&set, 2, 0);
        for cap in 0..=6 {
            how.lim.cap = cap;
            let out = tile(&set, &FLASH_V2_5, "band", &how);
            assert!(out.iter().all(|(t, _)| t.chars().count() <= cap), "{out:?}");
            // `바`, or `ᄇ` and `안`, then marks or jamo: "band" takes 3 codepoints.
            assert_eq!(out.is_empty(), cap < 3, "{cap}: {out:?}");
        }
    }

    /// The CLI and the npm package take any budget, for text of any length.
    #[test]
    fn any_budget_is_safe() {
        let set = mixed();
        let phrase = ["bandana"; 70].join(" ");
        // Units never outnumber codepoints, so past the cap the budget needs no tracking.
        let mut how = in_graphemes(&set, usize::MAX, 1);
        how.limit = 3;
        assert!(how.lim.cap < phrase.len());
        let out = tile(&set, &FLASH_V2_5, &phrase, &how);
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|(t, _)| t.chars().count() <= how.lim.cap));
        // Both bind, and the table would take gigabytes: leave it to generation.
        how.lim.max = 200;
        assert_eq!(tile(&set, &FLASH_V2_5, &phrase, &how), vec![]);
        // So would this many edits.
        how.lim.max = 6;
        how.max_edits = usize::MAX - 1;
        assert_eq!(tile(&set, &FLASH_V2_5, &phrase, &how), vec![]);
    }
}
