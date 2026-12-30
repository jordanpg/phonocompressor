//! Find a string of at most N graphemes or codepoints ([`CountMode`]) whose TTS reading sounds
//! like a target phrase.
//!
//! Two stages:
//! 1. **Generate.** A beam search over target phone positions. Each step either spells the next
//!    1–2 target phones with English spelling options from the G2P units (`K` → c, k, ck;
//!    `K S` → x), walking those letters through the chunk trie, where a chunk can close and a
//!    new one start between any two letters; or drops a target phone at its scorer cost; or
//!    matches a whole phonetic chunk (`҈` = "one hundred thousand", `㌀` = "apartment") against a
//!    span of target phones. Spaces are optional chunks, free at word boundaries (or never
//!    used, with [`SearchConfig::spaces`] off). Counting graphemes, a chunk that can join the
//!    character before it uses its joining version (`ͭ` for `t`), which costs no grapheme;
//!    graphemes left over are then spent on start versions where the risk says they read
//!    more reliably.
//! 2. **Re-rank.** Every finished candidate is re-read the way the TTS would read it
//!    ([`crate::reading`]: unidecode, then English) and scored against the target
//!    ([`crate::score`]). Generation costs only decide what gets re-read.

use crate::Engine;
use crate::chunks::{BOUNDARY, Chunk, ChunkKind, ChunkSet, Hangul, Script, Trie};
use crate::count::{self, CountMode};
use crate::fasthash::FastMap;
use crate::phone::{PHONE_CODES, Phone};
use crate::reading::{Word, reading_key};
use crate::score::{Scorer, TargetPhone};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct SearchConfig {
    /// The budget in [`SearchConfig::count`]'s unit, spaces included.
    pub budget: usize,
    /// How the budget is counted: graphemes as the chat counts, or codepoints as the long-form
    /// TTS does ([`crate::count`]).
    pub count: CountMode,
    /// A codepoint cap that holds in both modes: the long-form TTS's limit
    /// ([`count::MAX_CODEPOINTS`]).
    pub max_codepoints: usize,
    pub top_n: usize,
    /// Entries kept per target position.
    pub beam: usize,
    /// Entries kept per (trie node, chunks used, flags) at a position, inside a chunk.
    pub per_state: usize,
    /// Same, at chunk boundaries (trie root). Every path that just closed a chunk lands in the
    /// same few root states, so a small cap here would collapse the candidate set to a handful.
    pub per_root: usize,
    /// Spelling options tried per phone sequence.
    pub spellings_per_phone: usize,
    /// Finished candidates re-read and scored.
    pub rerank: usize,
    /// Candidates that tile the phrase's real spelling ([`crate::tile`]), added to the rerank.
    pub spelled: usize,
    /// The letter edits they may make; a long phrase gets more ([`SearchConfig::edits_for`]).
    pub spelled_edits: usize,
    /// Ranking cost per codepoint, so near-ties go to the shorter answer. Predictions are
    /// nowhere near precise to 0.005, and filler letters the scorer finds almost free (`e` in
    /// `gigamaxedong`) are still heard (exp3/exp5: "gigamaxidong"). Not part of `fidelity`.
    /// Counting codepoints only; see [`SearchConfig::length_cost`].
    pub codepoint_cost: f32,
    /// Counting graphemes: the ranking cost per grapheme, and a smaller one per codepoint, so
    /// near-ties go to fewer graphemes, then fewer codepoints.
    pub grapheme_cost: f32,
    pub grapheme_codepoint_cost: f32,
    /// Whether a space codepoint may separate words. Off, words run together except where a
    /// chunk ends in a boundary itself (`嬶` "Kaka "), which costs nothing extra. For measuring
    /// what a space is worth (#11).
    pub spaces: bool,
    /// How candidates are scored; `None` uses the engine's model profile.
    pub predict: Option<crate::Predict>,
}

/// See [`SearchConfig::edits_for`].
const LETTERS_PER_EDIT: usize = 15;
const MAX_EDITS: usize = 6;

impl SearchConfig {
    /// What ranking charges for a candidate's length ([`SearchConfig::codepoint_cost`],
    /// [`SearchConfig::grapheme_cost`]).
    pub fn length_cost(&self, graphemes: usize, codepoints: usize) -> f32 {
        match self.count {
            CountMode::Codepoints => self.codepoint_cost * codepoints as f32,
            CountMode::Graphemes => {
                self.grapheme_cost * graphemes as f32
                    + self.grapheme_codepoint_cost * codepoints as f32
            }
        }
    }

    /// A length to compare candidates by: the budget's unit, then codepoints.
    fn size(&self, text: &str) -> (usize, usize) {
        (count::count(text, self.count), text.chars().count())
    }

    /// Letter edits the spelled candidates for a phrase may make: [`Self::spelled_edits`], or one
    /// per [`LETTERS_PER_EDIT`] letters if that is more. A small budget leaves a long phrase few
    /// spellings, and few of those good.
    fn edits_for(&self, letters: usize) -> usize {
        if self.spelled_edits == 0 {
            return 0;
        }
        (letters / LETTERS_PER_EDIT)
            .min(MAX_EDITS)
            .max(self.spelled_edits)
    }

    /// Whether `text` fits the budget and the codepoint cap.
    pub fn fits(&self, text: &str) -> bool {
        count::count(text, self.count) <= self.budget && text.chars().count() <= self.max_codepoints
    }
}

impl Default for SearchConfig {
    fn default() -> Self {
        SearchConfig {
            budget: 6,
            count: CountMode::Graphemes,
            max_codepoints: count::MAX_CODEPOINTS,
            top_n: 10,
            beam: 20000,
            per_state: 2,
            per_root: 16,
            spellings_per_phone: 10,
            rerank: 600,
            spelled: 400,
            spelled_edits: 2,
            codepoint_cost: 0.005,
            grapheme_cost: 0.005,
            grapheme_codepoint_cost: 0.001,
            spaces: true,
            predict: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub text: String,
    pub latin: String,
    pub words: Vec<Word>,
    pub fidelity: f32,
    /// Graphemes, as the chat counts them ([`count::count`]).
    pub graphemes: usize,
    pub codepoints: usize,
    pub gen_cost: f32,
}

// Generation cost weights (relative to scorer deletion costs of ~0.35–1.0).
const SPELL_W: f32 = 0.25;
const CLOSE_COST: f32 = 0.03;
const SPACE_MID_WORD: f32 = 0.4;
const SILENT_COST: f32 = 0.3;
const NEAR_MAX_COST: f32 = 0.4;
const NEAR_PER_PHONE: usize = 4;

const FLAG_SPACE: u8 = 1; // last emitted symbol was a space
const FLAG_SILENT: u8 = 2; // a silent-letter unit was used at this position

/// What the next chunk may join, counting graphemes (UAX #29). A combining mark joins any
/// character before it, a space included, but not the start of the text. A Hangul jamo or
/// syllable joins some Hangul types before it ([`Hangul::joins`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub(crate) enum Join {
    /// Nothing before: the start of the text.
    Start,
    /// After a character only a combining mark can join.
    Base,
    /// After a Hangul jamo or syllable of this type.
    Hangul(Hangul),
}

impl Join {
    /// Every state, in [`Join::index`] order.
    pub(crate) const ALL: [Join; 7] = [
        Join::Start,
        Join::Base,
        Join::Hangul(Hangul::L),
        Join::Hangul(Hangul::V),
        Join::Hangul(Hangul::T),
        Join::Hangul(Hangul::LV),
        Join::Hangul(Hangul::LVT),
    ];

    /// This state's place in [`Join::ALL`].
    pub(crate) fn index(self) -> usize {
        match self {
            Join::Start => 0,
            Join::Base => 1,
            Join::Hangul(t) => 2 + t as usize,
        }
    }

    /// Whether a joining version may follow.
    pub(crate) fn joinable(self) -> bool {
        self != Join::Start
    }

    /// Graphemes `chunk` adds after this state, and the state after it. Without `hangul`
    /// (no conjoining jamo in the chunk set), Hangul syllables are like any other character:
    /// they only join after a jamo, so tracking their type would only split states.
    pub(crate) fn after(self, chunk: &Chunk, hangul: bool) -> (u16, Join) {
        if chunk.script.joins() {
            return (u16::from(self == Join::Start), Join::Base);
        }
        match Hangul::of(chunk.ch).filter(|_| hangul) {
            Some(t) => {
                let joined = matches!(self, Join::Hangul(prev) if prev.joins(t));
                (u16::from(!joined), Join::Hangul(t))
            }
            None => (1, Join::Base),
        }
    }
}

/// The versions a chunk may close as ([`versions`]): (chunk, units it adds, state after it).
#[derive(Default)]
pub(crate) struct Versions {
    v: [(u32, u16, Option<Join>); 5],
    n: usize,
}

impl IntoIterator for Versions {
    type Item = (u32, u16, Join);
    type IntoIter = std::iter::FilterMap<
        std::iter::Take<std::array::IntoIter<(u32, u16, Option<Join>), 5>>,
        fn((u32, u16, Option<Join>)) -> Option<(u32, u16, Join)>,
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.v
            .into_iter()
            .take(self.n)
            .filter_map(|(c, u, j)| Some((c, u, j?)))
    }
}

/// The versions the chunk ending at trie `node` may close as after `join`, at most one per
/// state after it, with the fewest units (on a tie, the start version). Counting codepoints,
/// just the start version. Counting graphemes, a combining letter that can join replaces its
/// start version; a jamo that doesn't join is kept too when it leads to another state, as an
/// L jamo does (`ᄂ` then `테` is one grapheme, `n` then `테` two). A combining letter never
/// starts the text.
pub(crate) fn versions(set: &ChunkSet, lim: &Limits, join: Join, node: u32) -> Versions {
    let trie = &set.trie;
    let mut out = Versions::default();
    let start = trie.chunk_at(node);
    if !lim.graphemes {
        if let Some(c) = start {
            out.v[0] = (c, 1, Some(Join::Base));
            out.n = 1;
        }
        return out;
    }
    for c in start.into_iter().chain(trie.joins_at(node).iter().copied()) {
        let chunk = set.get(c);
        if chunk.script.joins() && !join.joinable() {
            continue;
        }
        let (units, after) = join.after(chunk, lim.jamo);
        match out.v[..out.n].iter().position(|v| v.2 == Some(after)) {
            Some(i) if units < out.v[i].1 => out.v[i] = (c, units, Some(after)),
            Some(_) => {}
            None if out.n < out.v.len() => {
                out.v[out.n] = (c, units, Some(after));
                out.n += 1;
            }
            None => {}
        }
    }
    out
}

/// The budget as generation and the spelled tiler apply it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// Whether units are graphemes (else codepoints).
    pub(crate) graphemes: bool,
    /// The most units (graphemes, or codepoints) a candidate may use.
    pub(crate) max: usize,
    /// The most codepoints.
    pub(crate) cap: usize,
    /// Counting graphemes, whether the chunk set has conjoining jamo, so Hangul types matter.
    pub(crate) jamo: bool,
}

impl Limits {
    pub(crate) fn new(cfg: &SearchConfig, set: &ChunkSet) -> Self {
        let graphemes = cfg.count == CountMode::Graphemes;
        Limits {
            graphemes,
            jamo: graphemes && set.chunks.iter().any(|c| c.script == Script::HangulJamo),
            max: if graphemes {
                cfg.budget
            } else {
                cfg.budget.min(cfg.max_codepoints)
            },
            cap: cfg.max_codepoints,
        }
    }

    /// Whether a chunk opened after `e` can still fit: it costs a codepoint and, unless it
    /// may close as a joining version, a unit.
    fn open_fits(&self, e: &Entry) -> bool {
        let unit = !(self.graphemes && e.join.joinable());
        e.k as usize + usize::from(unit) <= self.max && (e.cp as usize) < self.cap
    }

    /// Whether `e`, with its open chunk if any, fits.
    fn fits(&self, e: &Entry) -> bool {
        if e.node == Trie::ROOT {
            e.k as usize <= self.max && e.cp as usize <= self.cap
        } else {
            self.open_fits(e)
        }
    }
}

struct PhoneticChunk {
    chunk: u32,
    phones: Vec<Phone>,
}

/// Precomputed search tables for an engine. Build once, reuse across queries.
pub struct Searcher<'a> {
    engine: &'a Engine,
    scorer: Scorer<'a>,
    near: Vec<Vec<(Phone, f32)>>,
    phonetic: Vec<PhoneticChunk>,
    space_chunk: Option<u32>,
    /// Trie node reached by a boundary from the root: an open space chunk (or one of the few
    /// chunks that start with a boundary, like `™` " tm ").
    space_node: Option<u32>,
    /// For each joining version, the start version of the same Latin string, if there is one.
    start_version: HashMap<u32, u32>,
}

#[derive(Clone, Copy)]
struct Entry {
    cost: f32,
    node: u32,
    /// Units used by the closed chunks: graphemes or codepoints ([`Limits`]).
    k: u16,
    /// Codepoints used by the closed chunks.
    cp: u16,
    join: Join,
    flags: u8,
    path: u32,
}

const NO_PATH: u32 = u32::MAX;

/// Arena of closed chunks: each step points at its predecessor.
#[derive(Default)]
struct Paths {
    steps: Vec<(u32, u32)>, // (parent, chunk)
}

impl Paths {
    fn push(&mut self, parent: u32, chunk: u32) -> u32 {
        self.steps.push((parent, chunk));
        (self.steps.len() - 1) as u32
    }

    /// Forget the steps from `len` on: those of entries that weren't kept.
    fn truncate(&mut self, len: usize) {
        self.steps.truncate(len);
    }

    /// Last two letters of the closed chunks on this path: the orthographic context English
    /// reading depends on (`to|c…` vs `toe|c…`), which the trie node alone doesn't capture.
    fn context(&self, chunks: &ChunkSet, mut at: u32) -> u16 {
        let mut letters = [0u8; 2];
        let mut n = 0;
        while at != NO_PATH && n < 2 {
            let (parent, chunk) = self.steps[at as usize];
            for &b in chunks.get(chunk).latin.as_bytes().iter().rev() {
                if n < 2 {
                    letters[n] = b;
                    n += 1;
                }
            }
            at = parent;
        }
        u16::from(letters[0]) | u16::from(letters[1]) << 8
    }

    fn chunks(&self, mut at: u32) -> Vec<u32> {
        let mut out = Vec::new();
        while at != NO_PATH {
            let (parent, chunk) = self.steps[at as usize];
            out.push(chunk);
            at = parent;
        }
        out.reverse();
        out
    }
}

/// Entries at one target position, at most `per_state` per state ([`Layer::key`]).
struct Layer {
    states: FastMap<(u64, u8), Vec<Entry>>,
}

impl Layer {
    fn new() -> Self {
        Layer {
            states: FastMap::default(),
        }
    }

    /// (node, k, context) and (join, flags), packed: hashing them is much of the search.
    fn key(e: &Entry, context: u16) -> (u64, u8) {
        (
            u64::from(e.node) << 32 | u64::from(e.k) << 16 | u64::from(context),
            (e.join.index() as u8) << 2 | e.flags,
        )
    }

    /// Insert if it ranks among the best for its state. Returns whether it was kept.
    fn offer(&mut self, e: Entry, cfg: &SearchConfig, paths: &Paths, chunks: &ChunkSet) -> bool {
        let cap = if e.node == Trie::ROOT {
            cfg.per_root
        } else {
            cfg.per_state
        };
        let ctx = paths.context(chunks, e.path);
        let v = self.states.entry(Layer::key(&e, ctx)).or_default();
        if v.len() >= cap {
            let worst = v
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.cost.total_cmp(&b.1.cost))
                .map(|(i, w)| (i, w.cost));
            match worst {
                Some((i, c)) if e.cost < c => v[i] = e,
                _ => return false,
            }
        } else {
            v.push(e);
        }
        true
    }

    fn drain_sorted(&mut self, beam: usize) -> Vec<Entry> {
        let mut all: Vec<Entry> = self.states.drain().flat_map(|(_, v)| v).collect();
        // Full tie-break: HashMap order must not decide what survives the beam.
        all.sort_by(|a, b| {
            a.cost.total_cmp(&b.cost).then_with(|| {
                (a.node, a.k, a.cp, a.join, a.flags, a.path)
                    .cmp(&(b.node, b.k, b.cp, b.join, b.flags, b.path))
            })
        });
        all.truncate(beam);
        all
    }
}

impl<'a> Searcher<'a> {
    pub fn new(engine: &'a Engine) -> Self {
        let scorer = engine.scorer();
        let mut near = vec![Vec::new(); PHONE_CODES];
        for p in Phone::all() {
            let mut v: Vec<(Phone, f32)> = Phone::all()
                .filter(|q| q.base() != p.base())
                .map(|q| (q, scorer.sub_cost(p, q)))
                .filter(|&(_, c)| c <= NEAR_MAX_COST)
                .collect();
            v.sort_by(|a, b| a.1.total_cmp(&b.1));
            // One entry per base: spellings ignore stress anyway.
            v.dedup_by_key(|(q, _)| q.base());
            v.truncate(NEAR_PER_PHONE);
            near[p.code() as usize] = v;
        }

        let reader = engine.reader();
        let mut phonetic = Vec::new();
        let mut space_chunk = None;
        for (id, c) in engine.chunks.chunks.iter().enumerate() {
            let word = c.latin.trim();
            let use_phones = match c.kind {
                ChunkKind::Phonetic => true,
                // Long whole words (㌀ apartment, ㌖ kilometer) are hard to reach letter by letter.
                ChunkKind::Spelling => {
                    word.len() >= 6 && !word.contains(' ') && engine.lexicon.first(word).is_some()
                }
            };
            if use_phones {
                let phones: Vec<Phone> = reader
                    .read(word)
                    .into_iter()
                    .flat_map(|w| w.phones)
                    .collect();
                if !phones.is_empty() {
                    phonetic.push(PhoneticChunk {
                        chunk: id as u32,
                        phones,
                    });
                }
            }
            if c.latin == " " {
                space_chunk = Some(id as u32);
            }
        }
        let trie = &engine.chunks.trie;
        let start_version = (0..engine.chunks.chunks.len() as u32)
            .filter(|&id| engine.chunks.get(id).joins)
            .filter_map(|id| {
                let node = engine
                    .chunks
                    .get(id)
                    .latin
                    .bytes()
                    .try_fold(Trie::ROOT, |n, b| trie.step(n, b))?;
                Some((id, trie.chunk_at(node)?))
            })
            .collect();
        Searcher {
            engine,
            scorer,
            near,
            phonetic,
            space_chunk,
            space_node: trie.step(Trie::ROOT, BOUNDARY),
            start_version,
        }
    }

    pub fn phonetic_chunks(&self) -> usize {
        self.phonetic.len()
    }

    fn trie(&self) -> &Trie {
        &self.engine.chunks.trie
    }

    /// The trie node after `symbol` from `node`, inside a chunk opened in state `join`. Joining
    /// versions are only reachable where one may close the chunk.
    fn step(&self, lim: &Limits, join: Join, node: u32, symbol: u8) -> Option<u32> {
        if lim.graphemes && (join.joinable() || lim.jamo) {
            self.trie().step_any(node, symbol)
        } else {
            self.trie().step(node, symbol)
        }
    }

    /// Close `e`'s open chunk as each of its [`versions`] that fits. Gives the chunk and the
    /// entry after it, whose path the caller extends with the chunk.
    fn close(&self, lim: &Limits, e: &Entry) -> impl Iterator<Item = (u32, Entry)> {
        let e = *e;
        let lim = *lim;
        let versions = versions(&self.engine.chunks, &lim, e.join, e.node);
        versions
            .into_iter()
            .filter_map(move |(chunk, units, join)| {
                let closed = Entry {
                    cost: e.cost + CLOSE_COST,
                    node: Trie::ROOT,
                    k: e.k + units,
                    cp: e.cp + 1,
                    join,
                    ..e
                };
                lim.fits(&closed).then_some((chunk, closed))
            })
    }

    /// Walk `letters` from `e`, optionally closing the current chunk between letters. Results
    /// keep `e`'s flags.
    fn walk(
        &self,
        paths: &mut Paths,
        lim: &Limits,
        e: Entry,
        letters: &[u8],
        out: &mut Vec<Entry>,
    ) {
        let Some((&sym, rest)) = letters.split_first() else {
            out.push(e);
            return;
        };
        if let Some(next) = self.step(lim, e.join, e.node, sym)
            && lim.open_fits(&e)
        {
            self.walk(paths, lim, Entry { node: next, ..e }, rest, out);
        }
        if e.node == Trie::ROOT {
            return;
        }
        for (chunk, closed) in self.close(lim, &e) {
            if lim.open_fits(&closed)
                && let Some(next) = self.step(lim, closed.join, Trie::ROOT, sym)
            {
                let path = paths.push(e.path, chunk);
                self.walk(
                    paths,
                    lim,
                    Entry {
                        node: next,
                        path,
                        ..closed
                    },
                    rest,
                    out,
                );
            }
        }
    }

    /// Find the best-sounding codepoint strings for a phrase.
    pub fn search(&self, phrase: &str, cfg: &SearchConfig) -> Vec<Candidate> {
        let target = self.engine.target_of(phrase);
        let generated = self.generate(&target.phones, cfg);
        let passes = if cfg.count == CountMode::Graphemes {
            2
        } else {
            1
        };
        let lim = Limits::new(cfg, &self.engine.chunks);
        let spelled = crate::tile::tile(
            &self.engine.chunks,
            self.engine.profile,
            phrase,
            &crate::tile::Spelling {
                lim,
                max_edits: cfg.edits_for(crate::tile::letters(phrase, self.engine.profile)),
                limit: cfg.spelled,
                spaces: cfg.spaces,
                charges: crate::tile::Charges {
                    risk_scale: cfg
                        .predict
                        .unwrap_or(self.engine.profile.predict)
                        .risk_scale,
                    unit: cfg.length_cost(1, 0),
                    codepoint: cfg.length_cost(0, 1),
                },
            },
        );
        // Phonetic candidates first, then spelled ones not already among them.
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let all = generated
            .into_iter()
            .take(cfg.rerank * passes)
            .chain(spelled.into_iter().map(|(t, e)| (t, 1e6 + e as f32)))
            .filter(|(t, _)| seen.insert(t.clone()));
        self.rerank(&target, all, cfg)
    }

    /// Debugging aid: generation rank (0-based) of the candidate whose transliteration matches
    /// `text`'s, and the number of distinct candidates generated.
    pub fn generation_rank(
        &self,
        phrase: &str,
        text: &str,
        cfg: &SearchConfig,
    ) -> (Option<usize>, usize) {
        let target = self.engine.target_of(phrase);
        let latin = self.engine.translit.latin(text);
        let want = reading_key(&latin);
        let generated = self.generate_traced(&target.phones, cfg, Some(&latin.to_lowercase()));
        let rank = generated
            .iter()
            .position(|(t, _)| reading_key(&self.engine.translit.latin(t)) == want);
        (rank, generated.len())
    }

    /// Stage 1: distinct candidate strings (one per transliteration, fewest codepoints), cheapest
    /// generation cost first.
    fn generate(&self, target: &[TargetPhone], cfg: &SearchConfig) -> Vec<(String, f32)> {
        self.generate_traced(target, cfg, None)
    }

    /// Counting graphemes, generation runs twice: under the grapheme budget, and under the
    /// same number of codepoints, which fits it too. Under the looser count the beam fills
    /// with letter-by-letter spellings the budget no longer prunes, and can lose a short
    /// phonetic answer that the codepoint budget keeps (`҈㌀s` for "hundred thousand
    /// apartments"). Generation costs aren't comparable across the passes (the loose one is
    /// cheaper throughout), so the lists are interleaved, and [`Searcher::search`] re-ranks
    /// [`SearchConfig::rerank`] candidates from each.
    fn generate_traced(
        &self,
        target: &[TargetPhone],
        cfg: &SearchConfig,
        trace: Option<&str>,
    ) -> Vec<(String, f32)> {
        let loose = self.generate_pass(target, cfg, trace);
        if cfg.count != CountMode::Graphemes {
            return loose;
        }
        let tight = SearchConfig {
            count: CountMode::Codepoints,
            ..cfg.clone()
        };
        let tight = self.generate_pass(target, &tight, None);
        let (mut loose, mut tight) = (loose.into_iter(), tight.into_iter());
        let all = std::iter::from_fn(|| match (loose.next(), tight.next()) {
            (None, None) => None,
            (a, b) => Some(a.into_iter().chain(b)),
        })
        .flatten();
        let mut by_latin: HashMap<String, usize> = HashMap::new();
        let mut out: Vec<(String, f32)> = Vec::new();
        for (text, cost) in all {
            let key = reading_key(&self.engine.translit.latin(&text));
            match by_latin.get(&key) {
                Some(&i) if cfg.size(&out[i].0) > cfg.size(&text) => out[i].0 = text,
                Some(_) => {}
                None => {
                    by_latin.insert(key, out.len());
                    out.push((text, cost));
                }
            }
        }
        out
    }

    /// One generation pass under `cfg`'s count.
    fn generate_pass(
        &self,
        target: &[TargetPhone],
        cfg: &SearchConfig,
        trace: Option<&str>,
    ) -> Vec<(String, f32)> {
        let node_strings = trace.map(|_| self.trie().node_strings());
        let n = target.len();
        if n == 0 {
            return Vec::new();
        }
        let lim = Limits::new(cfg, &self.engine.chunks);
        let g2p = &self.engine.g2p;
        let chunks = &self.engine.chunks;
        let mut paths = Paths::default();
        let mut layers: Vec<Layer> = (0..=n).map(|_| Layer::new()).collect();
        layers[0].offer(
            Entry {
                cost: 0.0,
                node: Trie::ROOT,
                k: 0,
                cp: 0,
                join: Join::Start,
                flags: 0,
                path: NO_PATH,
            },
            cfg,
            &paths,
            chunks,
        );
        let mut goals: Vec<Entry> = Vec::new();
        let mut walked = Vec::new();
        let mut next = Vec::new();
        let phonetic_matches = self.phonetic_matches(target);

        for i in 0..=n {
            // Non-advancing moves: close the open chunk, emit a space, emit silent letters.
            let mut work = layers[i].drain_sorted(cfg.beam);
            let mut layer = Layer::new();
            for e in &work {
                layer.offer(*e, cfg, &paths, chunks);
            }
            // At the last position nothing follows, so state merging would only discard finished
            // candidates that differ from cheaper ones in ways only re-ranking can judge.
            if i == n {
                goals.extend(
                    work.iter()
                        .filter(|e| e.node == Trie::ROOT && e.k > 0)
                        .copied(),
                );
            }
            while let Some(e) = work.pop() {
                next.clear();
                if e.node != Trie::ROOT {
                    for (chunk, closed) in self.close(&lim, &e) {
                        let ends_space = self.engine.chunks.get(chunk).latin.ends_with(' ');
                        let flags = if ends_space {
                            e.flags | FLAG_SPACE
                        } else {
                            e.flags & !FLAG_SPACE
                        };
                        let path = paths.push(e.path, chunk);
                        next.push(Entry {
                            flags,
                            path,
                            ..closed
                        });
                    }
                }
                let at_boundary = i > 0 && i < n && target[i].word_start;
                if e.flags & FLAG_SPACE == 0 && i > 0 && i < n {
                    let space = if at_boundary { 0.0 } else { SPACE_MID_WORD };
                    // Without spaces, a boundary may only extend an open chunk (`kaka` → `kaka `).
                    let banned = (!cfg.spaces).then_some(self.space_node).flatten();
                    walked.clear();
                    let from = Entry {
                        cost: e.cost + space,
                        ..e
                    };
                    self.walk(&mut paths, &lim, from, &[BOUNDARY], &mut walked);
                    for w in &walked {
                        if Some(w.node) == banned {
                            continue;
                        }
                        next.push(Entry {
                            flags: e.flags | FLAG_SPACE,
                            ..*w
                        });
                    }
                }
                if e.flags & FLAG_SILENT == 0 {
                    for s in g2p.spellings(&[]).iter().take(3) {
                        walked.clear();
                        let from = Entry {
                            cost: e.cost + s.cost * SPELL_W + SILENT_COST,
                            ..e
                        };
                        self.walk(&mut paths, &lim, from, s.letters.as_bytes(), &mut walked);
                        for w in &walked {
                            next.push(Entry {
                                flags: (e.flags | FLAG_SILENT) & !FLAG_SPACE,
                                ..*w
                            });
                        }
                    }
                }
                for &ne in &next {
                    if !lim.fits(&ne) {
                        continue;
                    }
                    if i == n && ne.node == Trie::ROOT {
                        goals.push(ne);
                    }
                    if layer.offer(ne, cfg, &paths, chunks) {
                        work.push(ne);
                    }
                }
            }
            let entries = layer.drain_sorted(cfg.beam);
            if let (Some(want), Some(ns)) = (trace, &node_strings) {
                let mut best: Option<(String, f32, u16)> = None;
                for e in &entries {
                    let closed: String = paths
                        .chunks(e.path)
                        .iter()
                        .map(|&c| chunks.get(c).latin.to_lowercase())
                        .collect();
                    let s = closed + &ns[e.node as usize];
                    if want.starts_with(&s)
                        && best.as_ref().is_none_or(|b| {
                            (s.len(), std::cmp::Reverse(e.k)) > (b.0.len(), std::cmp::Reverse(b.2))
                        })
                    {
                        best = Some((s, e.cost, e.k));
                    }
                }
                let worst = entries.last().map(|e| e.cost).unwrap_or(0.0);
                eprintln!(
                    "layer {i:2} ({} entries, worst cost {worst:.2}): longest wanted prefix {best:?}",
                    entries.len()
                );
            }
            if i == n {
                break;
            }

            // Spellings of the next one or two phones (or a near neighbour of a single phone):
            // (phones covered, letters, cost).
            let mut options: Vec<(usize, &[u8], f32)> = Vec::new();
            for len in 1..=g2p.max_phones_per_unit().min(n - i) {
                let phones: Vec<Phone> = target[i..i + len].iter().map(|t| t.phone).collect();
                let near = &self.near[target[i].phone.code() as usize];
                let near = near.iter().filter(|_| len == 1).map(|&(q, c)| (vec![q], c));
                for (ph, extra) in std::iter::once((phones, 0.0)).chain(near) {
                    let spellings = g2p.spellings(&ph).iter().take(cfg.spellings_per_phone);
                    options.extend(
                        spellings.map(|s| (len, s.letters.as_bytes(), extra + s.cost * SPELL_W)),
                    );
                }
            }

            // Advancing moves.
            let t = target[i];
            for e in entries {
                let flags = e.flags & !(FLAG_SPACE | FLAG_SILENT);
                // Drop the target phone.
                let del = Entry {
                    cost: e.cost + self.scorer.del_cost(&t),
                    flags,
                    ..e
                };
                layers[i + 1].offer(del, cfg, &paths, chunks);
                for &(len, letters, cost) in &options {
                    walked.clear();
                    let from = Entry {
                        cost: e.cost + cost,
                        ..e
                    };
                    let steps = paths.steps.len();
                    self.walk(&mut paths, &lim, from, letters, &mut walked);
                    let mut kept = false;
                    for w in &walked {
                        kept |= layers[i + len].offer(Entry { flags, ..*w }, cfg, &paths, chunks);
                    }
                    // Most are not kept, and their steps were most of the search's memory.
                    if !kept {
                        paths.truncate(steps);
                    }
                }
                // Whole phonetic chunks: start versions, so one unit each.
                if e.node == Trie::ROOT && (e.k as usize) < lim.max && (e.cp as usize) < lim.cap {
                    for &(j, chunk, c) in &phonetic_matches[i] {
                        let path = paths.push(e.path, chunk);
                        let ne = Entry {
                            cost: e.cost + c,
                            node: Trie::ROOT,
                            k: e.k + 1,
                            cp: e.cp + 1,
                            join: Join::Base,
                            flags,
                            path,
                        };
                        layers[j].offer(ne, cfg, &paths, chunks);
                    }
                }
            }
        }

        goals.sort_by(|a, b| a.cost.total_cmp(&b.cost).then_with(|| a.path.cmp(&b.path)));
        // Many tilings spell the same Latin string; they read identically, so keep the shortest
        // and spend the re-ranking budget on distinct spellings.
        let mut by_latin: HashMap<String, usize> = HashMap::new();
        let mut out: Vec<(String, f32)> = Vec::new();
        for g in goals {
            let mut chunks = paths.chunks(g.path);
            // A trailing space is wasted budget.
            while chunks.last().is_some_and(|&c| Some(c) == self.space_chunk) {
                chunks.pop();
            }
            if lim.graphemes {
                self.spend_spare_graphemes(&mut chunks, cfg);
            }
            let text: String = chunks
                .iter()
                .map(|&c| self.engine.chunks.get(c).ch)
                .collect();
            if text.is_empty() {
                continue;
            }
            let key = reading_key(&self.engine.translit.latin(&text));
            match by_latin.get(&key) {
                Some(&i) if cfg.size(&out[i].0) > cfg.size(&text) => out[i].0 = text,
                Some(_) => {}
                None => {
                    by_latin.insert(key, out.len());
                    out.push((text, g.cost));
                }
            }
        }
        out
    }

    /// Counting graphemes, generation joins wherever it can. Where graphemes are left over, swap
    /// joining versions back to start versions (`ͭ` → `t`, the same reading) from the left, when
    /// the script risk saved is worth more than the grapheme it costs. (The spelled tiler weighs
    /// the two itself.)
    fn spend_spare_graphemes(&self, chunks: &mut [u32], cfg: &SearchConfig) {
        let set = &self.engine.chunks;
        let risk_scale = cfg
            .predict
            .unwrap_or(self.engine.profile.predict)
            .risk_scale;
        let risk = |c: u32| self.engine.risks[set.get(c).script.index()] * risk_scale;
        let text = |chunks: &[u32]| -> String { chunks.iter().map(|&c| set.get(c).ch).collect() };
        for i in 0..chunks.len() {
            let joined = chunks[i];
            let Some(&start) = self.start_version.get(&joined) else {
                continue;
            };
            if risk(joined) - risk(start) <= cfg.grapheme_cost {
                continue;
            }
            chunks[i] = start;
            if count::count(&text(chunks), CountMode::Graphemes) > cfg.budget {
                chunks[i] = joined;
                return;
            }
        }
    }

    /// For each start position: (end position, chunk, cost) of phonetic chunks that fit the span
    /// at less than half the cost of deleting it.
    fn phonetic_matches(&self, target: &[TargetPhone]) -> Vec<Vec<(usize, u32, f32)>> {
        let n = target.len();
        (0..n)
            .map(|i| {
                let mut v = Vec::new();
                for pc in &self.phonetic {
                    let lo = i + pc.phones.len().saturating_sub(2).max(1);
                    let hi = (i + pc.phones.len() + 2).min(n);
                    for j in lo..=hi {
                        let span = &target[i..j];
                        let c = self.scorer.cost(span, &pc.phones);
                        let budget: f32 = span.iter().map(|t| self.scorer.del_cost(t)).sum();
                        if c < 0.5 * budget {
                            v.push((j, pc.chunk, c));
                        }
                    }
                }
                v
            })
            .collect()
    }

    /// Stage 2: read each candidate the way the TTS would and score it against the target.
    fn rerank(
        &self,
        target: &crate::Target,
        generated: impl Iterator<Item = (String, f32)>,
        cfg: &SearchConfig,
    ) -> Vec<Candidate> {
        let predict = cfg.predict.unwrap_or(self.engine.profile.predict);
        let mut out: Vec<Candidate> = Vec::new();
        for (text, gen_cost) in generated.filter(|(t, _)| cfg.fits(t)) {
            let (latin, words) = self.engine.read(&text);
            let fidelity = self.engine.predict_read(&text, &words, target, &predict);
            out.push(Candidate {
                graphemes: count::count(&text, CountMode::Graphemes),
                codepoints: text.chars().count(),
                text,
                latin,
                words,
                fidelity,
                gen_cost,
            });
        }
        let rank = |c: &Candidate| c.fidelity - cfg.length_cost(c.graphemes, c.codepoints);
        let size = |c: &Candidate| match cfg.count {
            CountMode::Codepoints => (c.codepoints, c.codepoints),
            CountMode::Graphemes => (c.graphemes, c.codepoints),
        };
        out.sort_by(|a, b| {
            rank(b)
                .total_cmp(&rank(a))
                .then(size(a).cmp(&size(b)))
                .then(a.gen_cost.total_cmp(&b.gen_cost))
                .then_with(|| a.text.cmp(&b.text))
        });
        // Strings that differ only in case that isn't heard read identically; keep the shortest.
        let mut readings = std::collections::HashSet::new();
        out.retain(|c| readings.insert(reading_key(&c.latin)));
        out.truncate(cfg.top_n);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunks::Script;
    use unicode_segmentation::UnicodeSegmentation;

    #[test]
    fn long_phrases_get_more_edits() {
        let cfg = SearchConfig::default();
        let edits = |letters| cfg.edits_for(letters);
        assert_eq!([0, 10, 44].map(edits), [2; 3], "the default");
        assert_eq!([46, 60, 90].map(edits), [3, 4, 6], "one per 15 letters");
        assert_eq!(
            edits(10_000),
            6,
            "no more than that: the search grows with them"
        );
        let exact = SearchConfig {
            spelled_edits: 0,
            ..cfg.clone()
        };
        assert_eq!(exact.edits_for(60), 0, "0 means none");
    }

    #[test]
    fn join_states_are_indexed_in_order() {
        for (i, j) in Join::ALL.into_iter().enumerate() {
            assert_eq!(j.index(), i, "{j:?}");
        }
    }

    /// The search's running grapheme count ([`Join::after`]) agrees with UAX #29 on random
    /// chunk sequences: plain letters, a space, CJK, Hangul, Yi and combining letters from
    /// both blocks, which may come first, follow a space or each other.
    #[test]
    fn running_count_matches_unicode_segmentation() {
        let chunk = |ch: char| Chunk {
            ch,
            latin: String::new(),
            cased: String::new(),
            script: Script::of(ch),
            kind: ChunkKind::Spelling,
            joins: Script::of(ch).has_joining_versions(),
        };
        let count = |chars: &[char], hangul: bool| {
            let mut join = Join::Start;
            let mut graphemes = 0;
            for &c in chars {
                let (units, after) = join.after(&chunk(c), hangul);
                graphemes += units as usize;
                join = after;
            }
            graphemes
        };
        let marks = [
            'a', 't', ' ', '嬶', '바', 'ꀊ', '\u{363}', '\u{36D}', '\u{365}', '\u{1DE4}',
            '\u{1DEF}',
        ];
        // Jamo L `ᄂ` `ᄀ`, V `ᅦ` `ᅡ`, T `ᆫ` `ᇣ`; syllables LV `테` `바`, LVT `잍` `한`.
        let jamo = [
            'a', ' ', '\u{363}', '\u{36D}', 'ᄂ', 'ᄀ', 'ᅦ', 'ᅡ', 'ᆫ', 'ᇣ', '테', '바', '잍', '한',
        ];
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = |n: usize| {
            // xorshift64
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        // Without jamo in the set, Hangul types needn't be tracked.
        for (pool, hangul) in [(&marks[..], false), (&jamo[..], true)] {
            for _ in 0..5000 {
                let chars: Vec<char> = (0..1 + next(12)).map(|_| pool[next(pool.len())]).collect();
                let text: String = chars.iter().collect();
                assert_eq!(
                    count(&chars, hangul),
                    text.graphemes(true).count(),
                    "{text:?}"
                );
            }
        }
        assert_eq!(count(&['ᄂ', '테', 'ᅦ', 'ᆫ', 'ᇣ'], true), 1);
        assert_eq!(count(&['n', '테'], true), 2);
    }

    #[test]
    fn grapheme_ranking_charges_graphemes_then_codepoints() {
        let cfg = SearchConfig {
            count: CountMode::Graphemes,
            ..Default::default()
        };
        assert!(cfg.length_cost(5, 6) < cfg.length_cost(6, 6));
        assert!(
            cfg.length_cost(5, 9) < cfg.length_cost(6, 6),
            "a grapheme outweighs a few codepoints"
        );
        assert!(cfg.length_cost(5, 6) < cfg.length_cost(5, 7));
        let cfg = SearchConfig {
            count: CountMode::Codepoints,
            ..Default::default()
        };
        assert_eq!(cfg.length_cost(1, 6), cfg.codepoint_cost * 6.0);
    }

    #[test]
    fn fits_counts_the_budget_in_its_unit_under_the_cap() {
        // "let it": 2 graphemes, 5 codepoints.
        let text = "ꇌͭ ͥͭ";
        let cfg = |budget, count, max_codepoints| SearchConfig {
            budget,
            count,
            max_codepoints,
            ..Default::default()
        };
        assert!(cfg(2, CountMode::Graphemes, 500).fits(text));
        assert!(!cfg(1, CountMode::Graphemes, 500).fits(text));
        assert!(!cfg(2, CountMode::Graphemes, 4).fits(text), "over the cap");
        assert!(cfg(5, CountMode::Codepoints, 500).fits(text));
        assert!(!cfg(4, CountMode::Codepoints, 500).fits(text));
    }
}
