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
//! as `x` (`chucks` → `chux`). Number tokens are matched by number chunks with the same digits
//! (`100,000` → `҈` "*100.000*"), and the words `at`, `and`, `plus`, `percent` may be spelled
//! by their symbol. The reranker decides which tilings actually sound right.

use crate::chunks::{BOUNDARY, ChunkKind, ChunkSet, Script, Trie};
use crate::count::{self, CountMode};
use crate::model::ModelProfile;
use crate::search::{Join, Limits, versions};
use std::collections::HashMap;

/// One piece of the phrase to cover.
enum Seg {
    /// Lowercase letters of a word, and chunks that may stand for the whole word (`@` for "at").
    Letters(Vec<u8>, Vec<u32>),
    /// A number or symbol token: the chunks whose digits/symbols match it.
    Fixed(Vec<u32>),
}

/// Tilings enumerated per tiling kept, before ranking.
const POOL_FACTOR: usize = 25;

/// Letter clusters that `x` spells, at the cost of one edit.
const X_CLUSTERS: [&[u8]; 3] = [b"cks", b"ks", b"cs"];

/// A chunk that covers `len` letters from the current offset with `edits` edits. `spaced`: it
/// also ends with a word boundary, so it closes the word (`kaka ` for "kaka"). `joined`: it is
/// a joining version that adds no grapheme.
struct Found {
    len: usize,
    chunk: u32,
    edits: usize,
    spaced: bool,
    joined: bool,
}

/// How to tile: the budget, the edits allowed, how many tilings to return, and whether a space
/// may separate words.
pub(crate) struct Spelling {
    pub(crate) lim: Limits,
    pub(crate) max_edits: usize,
    pub(crate) limit: usize,
    pub(crate) spaces: bool,
}

/// Letters that can stand in for each other at the cost of one edit.
fn similar(a: u8, b: u8) -> bool {
    const CLASSES: [&[u8]; 6] = [b"aeiouy", b"ckq", b"sz", b"fv", b"gj", b"iy"];
    a != b && CLASSES.iter().any(|c| c.contains(&a) && c.contains(&b))
}

/// How tilings rank among those with the same edits: the most reliable scripts, then the
/// fewest units, then the fewest codepoints.
fn rank(profile: &ModelProfile, lim: Limits, s: &str) -> (u32, usize, usize) {
    let risk = s
        .chars()
        .map(|c| (profile.script(Script::of(c)).risk * 1000.0).round() as u32)
        .sum::<u32>();
    let cp = s.chars().count();
    let units = if lim.graphemes {
        count::count(s, CountMode::Graphemes)
    } else {
        cp
    };
    (risk, units, cp)
}

fn alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

struct Tiler<'a> {
    chunks: &'a ChunkSet,
    profile: &'a ModelProfile,
    segs: Vec<Seg>,
    lim: Limits,
    /// Units used and the join state after each prefix of the path: `states[i]` is after
    /// `path[..i]`.
    states: Vec<(usize, Join)>,
    /// Letters that may cost no grapheme: they appear in a joining version, or, with conjoining
    /// jamo, in a Hangul syllable (which joins after a jamo L).
    free: [bool; 256],
    /// Applied to each complete tiling before it is kept.
    relax: &'a dyn Fn(&mut Vec<u32>),
    max_edits: usize,
    limit: usize,
    /// Whether a space codepoint may separate words.
    spaces: bool,
    /// (text, edits, letters spelled with boundaries as spaces).
    out: Vec<(String, usize, String)>,
    /// Counting graphemes: where each spelling is in `out`. Most letters can also be a mark, so
    /// one spelling has very many tilings; only the best of each is kept, and the pool counts
    /// spellings.
    spellings: HashMap<String, usize>,
    /// Counting graphemes: complete tilings seen in this pass, and the most to see.
    leaves: usize,
    max_leaves: usize,
    /// Longest chunk, in letters (for pruning).
    max_letters: usize,
}

impl Tiler<'_> {
    /// Letters left to cover from (segment, offset), and how many of them need a unit (a
    /// grapheme, or a codepoint) of their own; a number token counts as one of each.
    fn remaining(&self, seg: usize, off: usize) -> (usize, usize) {
        let mut letters = 0;
        let mut need = 0;
        for (k, s) in self.segs[seg..].iter().enumerate() {
            match s {
                Seg::Letters(l, _) => {
                    let l = &l[if k == 0 { off.min(l.len()) } else { 0 }..];
                    letters += l.len();
                    need += if self.lim.graphemes {
                        l.iter().filter(|&&b| !self.free[b as usize]).count()
                    } else {
                        l.len()
                    };
                }
                Seg::Fixed(_) => {
                    letters += 1;
                    need += 1;
                }
            }
        }
        (letters, need)
    }

    /// Append `chunk` if it fits the budget.
    fn push(&mut self, path: &mut Vec<u32>, chunk: u32) -> bool {
        let (units, join) = *self.states.last().expect("the empty path has a state");
        let (add, next) = if self.lim.graphemes {
            join.after(self.chunks.get(chunk), self.lim.jamo)
        } else {
            (1, Join::Base)
        };
        let units = units + usize::from(add);
        if units > self.lim.max || path.len() >= self.lim.cap {
            return false;
        }
        path.push(chunk);
        self.states.push((units, next));
        true
    }

    fn pop(&mut self, path: &mut Vec<u32>) {
        path.pop();
        self.states.pop();
    }

    fn go(&mut self, seg: usize, off: usize, path: &mut Vec<u32>, edits: usize) {
        if self.out.len() >= self.limit || self.leaves >= self.max_leaves {
            return;
        }
        if seg == self.segs.len() {
            if self.lim.graphemes && edits < self.max_edits {
                return; // Kept by an earlier pass.
            }
            let mut path = path.clone();
            (self.relax)(&mut path);
            let text: String = path.iter().map(|&c| self.chunks.get(c).ch).collect();
            let spelled: String = path
                .iter()
                .map(|&c| self.chunks.get(c).latin.as_str())
                .collect();
            let spelled = spelled.trim_end().to_string();
            if !self.lim.graphemes {
                self.out.push((text, edits, spelled));
                return;
            }
            self.leaves += 1;
            match self.spellings.get(&spelled) {
                Some(&i) => {
                    let new = (rank(self.profile, self.lim, &text), text.as_str());
                    let old = &self.out[i].0;
                    if new < (rank(self.profile, self.lim, old), old.as_str()) {
                        self.out[i].0 = text;
                    }
                }
                None => {
                    self.spellings.insert(spelled.clone(), self.out.len());
                    self.out.push((text, edits, spelled));
                }
            }
            return;
        }
        let (units, join) = *self.states.last().expect("the empty path has a state");
        let left = self.lim.max - units;
        let (letters, need) = self.remaining(seg, off);
        // Counting graphemes, letters that can join cost nothing, but the first character
        // always costs one.
        let start = self.lim.graphemes && !join.joinable() && letters > 0;
        // Saturating: a budget or cap can be any usize (`--max`, the binding's `budget`).
        if (need > 0 || start) && (left == 0 || need > left.saturating_mul(self.max_letters))
            || letters > (self.lim.cap - path.len()).saturating_mul(self.max_letters)
        {
            return;
        }
        match &self.segs[seg] {
            Seg::Fixed(options) => {
                for c in options.clone() {
                    if self.push(path, c) {
                        self.boundary(seg + 1, path, edits);
                        self.pop(path);
                    }
                }
            }
            Seg::Letters(letters, whole) => {
                if off == letters.len() {
                    return self.boundary(seg + 1, path, edits);
                }
                let (letters, whole) = (letters.clone(), whole.clone());
                if off == 0 {
                    for c in whole {
                        if self.push(path, c) {
                            self.boundary(seg + 1, path, edits);
                            self.pop(path);
                        }
                    }
                }
                // Longest chunks first: fewer units. Of the same length, a joining version
                // first: it costs no grapheme.
                let mut found: Vec<Found> = Vec::new();
                let join = self.states.last().expect("the empty path has a state").1;
                self.walk(
                    &letters,
                    off,
                    (Trie::ROOT, 0, 0),
                    (self.max_edits - edits, join),
                    &mut found,
                );
                found.sort_by_key(|f| (f.edits, std::cmp::Reverse(f.len), !f.joined, f.spaced));
                for f in found {
                    if !self.push(path, f.chunk) {
                        continue;
                    }
                    if f.spaced {
                        self.go(seg + 1, 0, path, edits + f.edits);
                    } else {
                        self.go(seg, off + f.len, path, edits + f.edits);
                    }
                    self.pop(path);
                }
                // Drop this letter.
                if edits < self.max_edits {
                    self.go(seg, off + 1, path, edits + 1);
                }
            }
        }
    }

    /// Chunks matching `letters[start..]`, found by walking the trie from `node` with `used`
    /// letters covered and `edits` ≤ `budget` edits so far. Each match gives its
    /// [`versions`] after `join`, the state before it.
    fn walk(
        &self,
        letters: &[u8],
        start: usize,
        (node, used, edits): (u32, usize, usize),
        (budget, join): (usize, Join),
        found: &mut Vec<Found>,
    ) {
        let trie = &self.chunks.trie;
        let any = self.lim.graphemes && (join.joinable() || self.lim.jamo);
        let step = |node: u32, symbol: u8| {
            if any {
                trie.step_any(node, symbol)
            } else {
                trie.step(node, symbol)
            }
        };
        if used > 0 {
            for (chunk, units, _) in versions(self.chunks, &self.lim, join, node) {
                found.push(Found {
                    len: used,
                    chunk,
                    edits,
                    spaced: false,
                    joined: units == 0,
                });
            }
            if start + used == letters.len()
                && let Some(chunk) = trie.step(node, BOUNDARY).and_then(|n| trie.chunk_at(n))
            {
                found.push(Found {
                    len: used,
                    chunk,
                    edits,
                    spaced: true,
                    joined: false,
                });
            }
        }
        let rest = &letters[start + used..];
        let Some(&want) = rest.first() else { return };
        let opts = (budget, join);
        if let Some(next) = step(node, want) {
            self.walk(letters, start, (next, used + 1, edits), opts, found);
        }
        if edits < budget {
            for alt in (b'a'..=b'z').filter(|&alt| similar(want, alt)) {
                if let Some(next) = step(node, alt) {
                    self.walk(letters, start, (next, used + 1, edits + 1), opts, found);
                }
            }
            if let Some(next) = step(node, b'x') {
                for cluster in X_CLUSTERS.iter().filter(|c| rest.starts_with(c)) {
                    self.walk(
                        letters,
                        start,
                        (next, used + cluster.len(), edits + 1),
                        opts,
                        found,
                    );
                }
            }
        }
    }

    /// Between words: run on, or spend a unit on a space.
    fn boundary(&mut self, seg: usize, path: &mut Vec<u32>, edits: usize) {
        self.go(seg, 0, path, edits);
        if self.spaces
            && seg < self.segs.len()
            && seg > 0
            && let Some(space) = self
                .chunks
                .trie
                .step(Trie::ROOT, BOUNDARY)
                .and_then(|n| self.chunks.trie.chunk_at(n))
            && self.push(path, space)
        {
            self.go(seg, 0, path, edits);
            self.pop(path);
        }
    }
}

/// Tilings of `phrase`'s spelling within `how.lim` with ≤ `how.max_edits` letter edits, fewest
/// edits first (at most `how.limit`). Returns (text, edits). Without `how.spaces`, words are
/// only separated by chunks that end in a boundary (`嬶` "Kaka "). `relax` may change each
/// tiling's chunks before it is ranked (swapping joined letters back where graphemes are spare).
pub(crate) fn tile(
    chunks: &ChunkSet,
    profile: &ModelProfile,
    phrase: &str,
    how: &Spelling,
    relax: &dyn Fn(&mut Vec<u32>),
) -> Vec<(String, usize)> {
    let Spelling {
        lim,
        max_edits,
        limit,
        spaces,
    } = *how;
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
    for token in phrase.split_whitespace() {
        let letters: Vec<u8> = token
            .bytes()
            .filter(u8::is_ascii_alphabetic)
            .map(|b| b.to_ascii_lowercase())
            .collect();
        if !letters.is_empty() {
            let whole = std::str::from_utf8(&letters)
                .ok()
                .and_then(|w| symbols.get(w))
                .cloned()
                .unwrap_or_default();
            segs.push(Seg::Letters(letters, whole));
        } else if alnum(token).is_empty() {
            // Punctuation (`-`, `!`): nothing to say. (v4 matched it with every symbol chunk,
            // so "joe mama - ha ha" came out with an `@` that the TTS read as "at".)
        } else if let Some(options) = fixed.get(&alnum(token)) {
            segs.push(Seg::Fixed(options.clone()));
        } else {
            return Vec::new(); // A number or symbol we have no chunk for.
        }
    }
    if segs.is_empty() {
        return Vec::new();
    }
    let max_letters = chunks
        .chunks
        .iter()
        .map(|c| c.latin.trim().len())
        .max()
        .unwrap_or(1);
    // Enumerate a wide pool, then keep the best `limit`. Depth-first order alone would fill the
    // cap with variants of whatever prefix it tries first (`푼Ճ…` before `푼ch…`).
    let pool = limit.saturating_mul(POOL_FACTOR);
    let mut free = [false; 256];
    for c in &chunks.chunks {
        if c.joins || (lim.jamo && c.script == Script::Hangul) {
            for b in c.latin.bytes() {
                free[b as usize] = true;
            }
        }
    }
    let mut t = Tiler {
        chunks,
        profile,
        segs,
        lim,
        states: vec![(0, Join::Start)],
        free,
        relax,
        max_edits,
        limit: pool,
        spaces,
        out: Vec::new(),
        spellings: HashMap::new(),
        leaves: 0,
        max_leaves: usize::MAX,
        max_letters,
    };
    // Exact tilings first, then one edit, then two: if the pool fills, it holds the closest.
    // Counting graphemes, the pool counts spellings, each pass keeps only tilings with exactly
    // its number of edits and has a pool of its own (else the exact pass would use it all),
    // and each pass sees at most `pool` × POOL_FACTOR complete tilings.
    for budget in 0..=max_edits {
        t.max_edits = budget;
        if lim.graphemes {
            t.limit = t.out.len() + pool;
            t.leaves = 0;
            t.max_leaves = pool.saturating_mul(POOL_FACTOR);
        }
        t.go(0, 0, &mut Vec::new(), 0);
    }
    let mut all: Vec<(String, usize, String)> = t.out;
    // Fewest edits, then by `rank`.
    all.sort_by_cached_key(|(s, e, _)| (*e, rank(profile, lim, s), s.clone()));
    // Tilings that spell the same letters read alike: keep the best of each, so the rerank
    // budget goes to distinct spellings rather than re-chunkings of one.
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<(String, usize)> = all
        .into_iter()
        .filter(|(_, _, spelled)| seen.insert(spelled.clone()))
        .map(|(s, e, _)| (s, e))
        .collect();
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunks::Translit;
    use crate::model::FLASH_V2_5;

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
        };
        tile(set, &FLASH_V2_5, phrase, &how, &|_| {})
    }

    /// Tilings within `max` graphemes, with no swapping back.
    fn tiles_in_graphemes(set: &ChunkSet, phrase: &str, max: usize) -> Vec<(String, usize)> {
        tiles_relaxed(set, phrase, max, &|_| {})
    }

    fn tiles_relaxed(
        set: &ChunkSet,
        phrase: &str,
        max: usize,
        relax: &dyn Fn(&mut Vec<u32>),
    ) -> Vec<(String, usize)> {
        let how = Spelling {
            lim: Limits {
                graphemes: true,
                max,
                cap: 500,
                jamo: false,
            },
            max_edits: 0,
            limit: 1000,
            spaces: true,
        };
        tile(set, &FLASH_V2_5, phrase, &how, relax)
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
        // A letter joins wherever it can; `relax` is what swaps it back when graphemes are
        // spare (the search swaps by risk, as for generation).
        assert_eq!(tiles_in_graphemes(&set, "joy", 3)[0].0, "j\u{366}y");
        let plain = |path: &mut Vec<u32>| {
            for c in path.iter_mut() {
                let latin = &set.get(*c).latin;
                if set.get(*c).joins {
                    *c = (0..set.chunks.len() as u32)
                        .find(|&s| !set.get(s).joins && &set.get(s).latin == latin)
                        .expect("a plain letter");
                }
            }
        };
        assert_eq!(tiles_relaxed(&set, "joy", 3, &plain)[0].0, "joy");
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
        let how = |max| Spelling {
            lim: Limits {
                graphemes: true,
                max,
                cap: 500,
                jamo: true,
            },
            max_edits: 0,
            limit: 1000,
            spaces: true,
        };
        // L `ᄂ`, LV `테`, T `ᆫ`: one grapheme. A jamo L that doesn't join still lets `테` join it.
        let out = tile(&set, &FLASH_V2_5, "nten", &how(1), &|_| {});
        assert_eq!(out, vec![("\u{1102}테\u{11AB}".to_string(), 0)]);
        // With graphemes to spare, the same spelling with the least script risk, then the
        // fewest graphemes: jamo have no risk on Flash (exp22).
        let out = tile(&set, &FLASH_V2_5, "nten", &how(3), &|_| {});
        assert_eq!(out, vec![("\u{1102}테\u{11AB}".to_string(), 0)]);
    }

    #[test]
    fn numbers_use_number_chunks() {
        let out = tiles(&set(), "100,000 bad", 6, 0, 100, true);
        assert!(out.iter().any(|(t, _)| t.starts_with('҈')), "{out:?}");
    }
}
