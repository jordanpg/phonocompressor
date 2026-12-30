//! Transliteration table and the chunk inventory the search tiles with.
//!
//! Reading model T (docs/PLAN.md): the TTS turns each codepoint into a Latin chunk (as Python
//! `unidecode` and Rust `deunicode` do) and reads the concatenation as English. A *chunk* is the Latin string of
//! one codepoint; the search picks one representative codepoint per distinct chunk.
//!
//! A Latin string can have two versions: one that starts a grapheme (`t`) and one that joins
//! the character before it (combining `ͭ`, U+036D). Only grapheme counting gains from the
//! joining one ([`crate::count`]), so the trie's [`Trie::step`] sees start versions only.

use crate::model::{ModelProfile, ScriptReading};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Raw transliteration of each codepoint (the builder's table, from `deunicode`), e.g. `嬶` → `"Kaka "`.
#[derive(Serialize, Deserialize, Default)]
pub struct Translit {
    #[serde(serialize_with = "crate::data::sorted_map")]
    pub map: HashMap<char, String>,
}

impl Translit {
    /// Parse a TSV table: `HEX<TAB>"json string"` (what `phono-build --dump-translit` writes).
    pub fn parse_tsv(text: &str) -> Result<Self, String> {
        let mut map = HashMap::new();
        for (n, line) in text.lines().enumerate() {
            let (hex, json) = line
                .split_once('\t')
                .ok_or_else(|| format!("line {}: no tab", n + 1))?;
            let cp = u32::from_str_radix(hex, 16).map_err(|e| format!("line {}: {e}", n + 1))?;
            let ch = char::from_u32(cp).ok_or_else(|| format!("line {}: bad codepoint", n + 1))?;
            map.insert(
                ch,
                unescape_json(json).ok_or_else(|| format!("line {}: bad string {json}", n + 1))?,
            );
        }
        Ok(Translit { map })
    }

    pub fn get(&self, c: char) -> &str {
        self.map.get(&c).map(|s| s.as_str()).unwrap_or("")
    }

    /// Transliterate a whole string.
    pub fn latin(&self, text: &str) -> String {
        text.chars().map(|c| self.get(c)).collect()
    }
}

fn unescape_json(s: &str) -> Option<String> {
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            '/' => out.push('/'),
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'u' => {
                let hex: String = chars.by_ref().take(4).collect();
                out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Script blocks from the community list. How each is read depends on the TTS model
/// ([`crate::model::ModelProfile::scripts`]).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Script {
    Latin,
    Hangul,
    Yi,
    CjkCompat,
    Cherokee,
    Ucas,
    Ethiopic,
    HangulCompatJamo,
    HangulJamo,
    Runic,
    Armenian,
    Hiragana,
    Katakana,
    CjkUnified,
    /// U+0483–0489 combining Cyrillic number signs (`҈` → "*100.000*").
    CyrillicNumber,
    /// U+0363–036F combining Latin small letters (`ͭ` → "t"). They join the character before
    /// them, so they only give joining versions of chunks ([`Script::joins`]).
    CombiningLatin,
    /// U+1DD3–1DF4, more combining Latin letters (`ᷤ` → "s", `ᷯ` → "sh"), as
    /// [`Script::CombiningLatin`].
    CombiningLatinSupplement,
    Devanagari,
    Cyrillic,
    Other,
}

impl Script {
    /// How many scripts there are.
    pub const COUNT: usize = 20;

    /// Every script, in declaration order.
    pub const ALL: [Script; Script::COUNT] = [
        Script::Latin,
        Script::Hangul,
        Script::Yi,
        Script::CjkCompat,
        Script::Cherokee,
        Script::Ucas,
        Script::Ethiopic,
        Script::HangulCompatJamo,
        Script::HangulJamo,
        Script::Runic,
        Script::Armenian,
        Script::Hiragana,
        Script::Katakana,
        Script::CjkUnified,
        Script::CyrillicNumber,
        Script::CombiningLatin,
        Script::CombiningLatinSupplement,
        Script::Devanagari,
        Script::Cyrillic,
        Script::Other,
    ];

    /// Position in [`Script::ALL`], for per-script tables.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The script's name in options and messages (`hangul`, `cjk-compat`).
    pub fn name(self) -> &'static str {
        match self {
            Script::Latin => "latin",
            Script::Hangul => "hangul",
            Script::Yi => "yi",
            Script::CjkCompat => "cjk-compat",
            Script::Cherokee => "cherokee",
            Script::Ucas => "ucas",
            Script::Ethiopic => "ethiopic",
            Script::HangulCompatJamo => "hangul-compat-jamo",
            Script::HangulJamo => "hangul-jamo",
            Script::Runic => "runic",
            Script::Armenian => "armenian",
            Script::Hiragana => "hiragana",
            Script::Katakana => "katakana",
            Script::CjkUnified => "cjk-unified",
            Script::CyrillicNumber => "cyrillic-number",
            Script::CombiningLatin => "combining-latin",
            Script::CombiningLatinSupplement => "combining-latin-supplement",
            Script::Devanagari => "devanagari",
            Script::Cyrillic => "cyrillic",
            Script::Other => "other",
        }
    }

    /// The script called `name` ([`Script::name`], any case).
    pub fn from_name(name: &str) -> Result<Script, String> {
        Script::ALL
            .into_iter()
            .find(|s| s.name().eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| {
                format!(
                    "unknown script `{name}`; known scripts: {}",
                    names(Script::ALL)
                )
            })
    }

    pub fn of(c: char) -> Script {
        match c as u32 {
            0x20..=0x7E => Script::Latin,
            0x0363..=0x036F => Script::CombiningLatin,
            0x0483..=0x0489 => Script::CyrillicNumber,
            0x0400..=0x04FF => Script::Cyrillic,
            0x0530..=0x058F => Script::Armenian,
            0x0900..=0x097F => Script::Devanagari,
            0x1100..=0x11FF => Script::HangulJamo,
            0x1200..=0x137F => Script::Ethiopic,
            0x13A0..=0x13FF => Script::Cherokee,
            0x1DD3..=0x1DF4 => Script::CombiningLatinSupplement,
            0x1400..=0x167F => Script::Ucas,
            0x16A0..=0x16FF => Script::Runic,
            0x3040..=0x309F => Script::Hiragana,
            0x30A0..=0x30FF => Script::Katakana,
            0x3130..=0x318F => Script::HangulCompatJamo,
            0x3300..=0x33FF => Script::CjkCompat,
            0x4E00..=0x9FFF => Script::CjkUnified,
            0xA000..=0xA48F => Script::Yi,
            0xAC00..=0xD7A3 => Script::Hangul,
            _ => Script::Other,
        }
    }

    /// Whether the script's characters join the character before them into one grapheme
    /// (UAX #29 Extend), rather than start one. Such a script only gives joining versions.
    pub fn joins(self) -> bool {
        matches!(
            self,
            Script::CombiningLatin | Script::CombiningLatinSupplement
        )
    }

    /// Whether the script gives joining versions: it [`joins`](Script::joins), or, like
    /// conjoining jamo, joins some characters before it ([`Hangul`]) and starts a grapheme
    /// after others, so it gives start versions too.
    pub fn has_joining_versions(self) -> bool {
        self.joins() || self == Script::HangulJamo
    }
}

/// A character's Hangul syllable type (UAX #29): leading consonant, vowel or trailing
/// consonant jamo, or a precomposed syllable with or without a trailing consonant.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Hangul {
    L,
    V,
    T,
    LV,
    LVT,
}

impl Hangul {
    pub fn of(c: char) -> Option<Hangul> {
        match c as u32 {
            0x1100..=0x115F | 0xA960..=0xA97C => Some(Hangul::L),
            0x1160..=0x11A7 | 0xD7B0..=0xD7C6 => Some(Hangul::V),
            0x11A8..=0x11FF | 0xD7CB..=0xD7FB => Some(Hangul::T),
            n @ 0xAC00..=0xD7A3 if (n - 0xAC00) % 28 == 0 => Some(Hangul::LV),
            0xAC00..=0xD7A3 => Some(Hangul::LVT),
            _ => None,
        }
    }

    /// Whether `next` continues a grapheme that ends in `self` (GB6–GB8).
    pub fn joins(self, next: Hangul) -> bool {
        use Hangul::*;
        matches!(
            (self, next),
            (L, L | V | LV | LVT) | (V | LV, V | T) | (T | LVT, T)
        )
    }
}

/// How a joining version joins, which tells apart the joining versions of one Latin string.
fn join_class(c: char) -> u8 {
    match Hangul::of(c) {
        None => 0,
        Some(Hangul::L) => 1,
        Some(Hangul::V) => 2,
        Some(_) => 3,
    }
}

fn names(scripts: impl IntoIterator<Item = Script>) -> String {
    scripts
        .into_iter()
        .map(Script::name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Which scripts the search may use. Only scripts the model reads by transliteration
/// ([`ScriptReading::Transliterated`]) are ever searched.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Scripts {
    /// The model's defaults ([`crate::model::ScriptProfile::default_on`]).
    #[default]
    Default,
    /// Every script the model reads by transliteration, including the ones off by default.
    All,
    /// Exactly these. Naming one the model doesn't read by transliteration is an error.
    Only(Vec<Script>),
}

impl Scripts {
    /// [`Scripts::Only`] from script names ([`Script::name`]).
    pub fn from_names<S: AsRef<str>>(names: &[S]) -> Result<Scripts, String> {
        let scripts = names
            .iter()
            .map(|n| Script::from_name(n.as_ref()))
            .collect::<Result<_, _>>()?;
        Ok(Scripts::Only(scripts))
    }

    /// The same selection with [`Scripts::Only`] sorted and deduplicated, so equal sets compare
    /// equal.
    pub fn normalized(self) -> Scripts {
        match self {
            Scripts::Only(mut v) => {
                v.sort();
                v.dedup();
                Scripts::Only(v)
            }
            other => other,
        }
    }

    /// Whether the search may use `s` under `profile`, before [`ChunkSet::new`]'s own
    /// transliteration check.
    fn allows(&self, profile: &ModelProfile, s: Script) -> bool {
        match self {
            Scripts::Default => profile.script(s).default_on,
            Scripts::All => true,
            Scripts::Only(v) => v.contains(&s),
        }
    }

    /// Reject an empty list, or a script `profile`'s model doesn't read by transliteration.
    fn check(&self, profile: &ModelProfile) -> Result<(), String> {
        let Scripts::Only(v) = self else {
            return Ok(());
        };
        let usable = || {
            names(
                Script::ALL
                    .into_iter()
                    .filter(|&s| profile.script(s).reading == ScriptReading::Transliterated),
            )
        };
        if v.is_empty() {
            return Err(format!(
                "no scripts given; name at least one of: {}",
                usable()
            ));
        }
        for &s in v {
            let why = match profile.script(s).reading {
                ScriptReading::Transliterated => continue,
                ScriptReading::Native => "is read natively by",
                ScriptReading::Unmeasured => "has not been measured on",
                ScriptReading::Dropped => "is dropped (never said) by",
            };
            return Err(format!(
                "script `{}` {why} {}, so the search can't use it; scripts it can use: {}",
                s.name(),
                profile.id(),
                usable()
            ));
        }
        Ok(())
    }
}

/// How a chunk is used by the search.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChunkKind {
    /// Letters a–z and word boundaries (space): tiled letter by letter through the trie.
    Spelling,
    /// Contains digits or symbols read as words (`*100.000*`, `@`): matched by its phones.
    Phonetic,
}

#[derive(Clone, Debug)]
pub struct Chunk {
    pub ch: char,
    /// Normalized Latin: lowercase letters, `' '` for any boundary; or the raw text for phonetic chunks.
    pub latin: String,
    /// `latin` with the model's capitals: a jamo's `Z` can end a word, where it is read as the
    /// letter's name ([`crate::reading::reading_key`]).
    pub(crate) cased: String,
    pub script: Script,
    pub kind: ChunkKind,
    /// A joining version of its Latin string: `ch` joins the character before it into one
    /// grapheme ([`Script::joins`]), or some characters before it (conjoining jamo,
    /// [`Hangul`]). The trie keeps it apart ([`Trie::joins_at`]).
    pub joins: bool,
}

/// Symbols some model reads as a word. A chunk containing one is read through the reader (see
/// `normalize`); whether a model actually voices it is [`crate::reading::ReaderParams::symbol_words`].
pub const SYMBOL_WORDS: &[(char, &str)] =
    &[('@', "at"), ('&', "and"), ('+', "plus"), ('%', "percent")];

/// Word a symbol is read as by some model, if any.
pub fn symbol_word(c: char) -> Option<&'static str> {
    SYMBOL_WORDS.iter().find(|&&(s, _)| s == c).map(|&(_, w)| w)
}

/// Normalize a raw transliteration, keeping its capitals. Returns None for chunks the search
/// can't use.
fn normalize(raw: &str) -> Option<(String, ChunkKind)> {
    if raw
        .chars()
        .any(|c| c.is_ascii_digit() || symbol_word(c).is_some())
    {
        return Some((raw.to_string(), ChunkKind::Phonetic));
    }
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphabetic() {
            out.push(c);
        } else if c == '\'' {
            // Apostrophes don't change the reading.
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    (!out.is_empty()).then_some((out, ChunkKind::Spelling))
}

/// Byte symbols in the trie: a–z and space.
pub const BOUNDARY: u8 = b' ';

#[derive(Default)]
pub struct Trie {
    nodes: Vec<TrieNode>,
}

#[derive(Default)]
struct TrieNode {
    children: Vec<(u8, u32)>,
    /// The start version that ends here.
    chunk: Option<u32>,
    /// The joining versions that end here: a combining letter first, then jamo L, V, T.
    join: Vec<u32>,
    /// A start version ends here or below, so [`Trie::step`] may enter.
    starts: bool,
}

impl Trie {
    pub const ROOT: u32 = 0;

    pub fn new() -> Self {
        Trie {
            nodes: vec![TrieNode {
                starts: true,
                ..TrieNode::default()
            }],
        }
    }

    /// Add a start version.
    pub fn insert(&mut self, symbols: &[u8], chunk: u32) {
        let node = self.path(symbols, true);
        self.nodes[node as usize].chunk = Some(chunk);
    }

    /// Add a joining version.
    pub fn insert_join(&mut self, symbols: &[u8], chunk: u32) {
        let node = self.path(symbols, false);
        self.nodes[node as usize].join.push(chunk);
    }

    /// The node for `symbols`, made if needed; `starts` marks the nodes on the way.
    fn path(&mut self, symbols: &[u8], starts: bool) -> u32 {
        let mut node = Self::ROOT;
        for &s in symbols {
            node = match self.step_any(node, s) {
                Some(n) => n,
                None => {
                    self.nodes.push(TrieNode::default());
                    let n = (self.nodes.len() - 1) as u32;
                    let kids = &mut self.nodes[node as usize].children;
                    let pos = kids.partition_point(|&(c, _)| c < s);
                    kids.insert(pos, (s, n));
                    n
                }
            };
            self.nodes[node as usize].starts |= starts;
        }
        node
    }

    /// The child for `symbol` on the way to a start version. Nodes that lead only to joining
    /// versions are invisible here, so a search that never joins walks the trie it had before
    /// joining versions existed.
    pub fn step(&self, node: u32, symbol: u8) -> Option<u32> {
        self.step_any(node, symbol)
            .filter(|&n| self.nodes[n as usize].starts)
    }

    /// The child for `symbol`, towards a start or a joining version.
    pub fn step_any(&self, node: u32, symbol: u8) -> Option<u32> {
        let kids = &self.nodes[node as usize].children;
        kids.binary_search_by_key(&symbol, |&(c, _)| c)
            .ok()
            .map(|i| kids[i].1)
    }

    /// Start version that ends exactly at this node, if any.
    pub fn chunk_at(&self, node: u32) -> Option<u32> {
        self.nodes[node as usize].chunk
    }

    /// Joining versions that end exactly at this node: a combining letter first, then jamo.
    pub fn joins_at(&self, node: u32) -> &[u32] {
        &self.nodes[node as usize].join
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.len() <= 1
    }

    /// The letters spelled by each node (for debugging).
    pub fn node_strings(&self) -> Vec<String> {
        let mut out = vec![String::new(); self.nodes.len()];
        let mut stack = vec![Self::ROOT];
        while let Some(n) = stack.pop() {
            for &(c, child) in &self.nodes[n as usize].children {
                out[child as usize] = format!("{}{}", out[n as usize], c as char);
                stack.push(child);
            }
        }
        out
    }
}

/// One representative codepoint per distinct chunk and version, plus a trie over spelling
/// chunks. Start versions come first, in Latin order; then joining versions, in Latin order.
pub struct ChunkSet {
    pub chunks: Vec<Chunk>,
    pub trie: Trie,
}

impl ChunkSet {
    /// Chunks from the scripts `scripts` selects under `profile`. Errors on an empty
    /// [`Scripts::Only`] or a script the model doesn't read by transliteration.
    pub fn for_scripts(
        translit: &Translit,
        profile: &ModelProfile,
        scripts: &Scripts,
    ) -> Result<Self, String> {
        scripts.check(profile)?;
        Ok(Self::new(translit, profile, |s| scripts.allows(profile, s)))
    }

    /// Chunks from the scripts `profile` reads by transliteration and `allowed` accepts (for
    /// the model's defaults, `|s| profile.script(s).default_on`).
    pub fn new(
        translit: &Translit,
        profile: &ModelProfile,
        allowed: impl Fn(Script) -> bool,
    ) -> Self {
        // Start versions, and joining versions by how they join (a jamo L "n" and T "n" join
        // after different characters, so both are kept). Conjoining jamo give both.
        let mut best: [HashMap<(String, u8), Chunk>; 2] = Default::default();
        for (&ch, raw) in &translit.map {
            let script = Script::of(ch);
            if profile.script(script).reading != ScriptReading::Transliterated
                || !allowed(script)
                || ch.is_ascii_uppercase()
            {
                continue;
            }
            let Some((cased, kind)) = normalize(raw) else {
                continue;
            };
            let latin = match kind {
                ChunkKind::Spelling => cased.to_ascii_lowercase(),
                ChunkKind::Phonetic => cased.clone(),
            };
            if script.has_joining_versions() && kind != ChunkKind::Spelling {
                continue;
            }
            let versions = match (script.joins(), script.has_joining_versions()) {
                (true, _) => &[true][..],
                (false, true) => &[false, true][..],
                (false, false) => &[false][..],
            };
            for &joins in versions {
                let cand = Chunk {
                    ch,
                    latin: latin.clone(),
                    cased: cased.clone(),
                    script,
                    kind,
                    joins,
                };
                let best = &mut best[usize::from(joins)];
                let key = (latin.clone(), if joins { join_class(ch) } else { 0 });
                // Prefer the model's preferred scripts, then lowercase forms (Armenian `ճ` "ch" over `Ճ` "Ch").
                let caps = |c: char| translit.get(c).chars().any(|x| x.is_ascii_uppercase());
                let rank = |s: Script| profile.preference(s);
                match best.get(&key) {
                    Some(cur)
                        if (rank(cur.script), caps(cur.ch), cur.ch)
                            <= (rank(script), caps(ch), ch) => {}
                    _ => {
                        best.insert(key, cand);
                    }
                }
            }
        }
        let mut chunks: Vec<Chunk> = Vec::new();
        for versions in best {
            let mut v: Vec<((String, u8), Chunk)> = versions.into_iter().collect();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            chunks.extend(v.into_iter().map(|(_, c)| c));
        }
        let mut trie = Trie::new();
        for (i, c) in chunks.iter().enumerate() {
            match (c.kind, c.joins) {
                (ChunkKind::Spelling, false) => trie.insert(c.latin.as_bytes(), i as u32),
                (ChunkKind::Spelling, true) => trie.insert_join(c.latin.as_bytes(), i as u32),
                (ChunkKind::Phonetic, _) => {}
            }
        }
        ChunkSet { chunks, trie }
    }

    pub fn get(&self, id: u32) -> &Chunk {
        &self.chunks[id as usize]
    }

    /// How many chunks are joining versions.
    pub fn joining(&self) -> usize {
        self.chunks.iter().filter(|c| c.joins).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn translit(pairs: &[(char, &str)]) -> Translit {
        Translit {
            map: pairs.iter().map(|&(c, s)| (c, s.to_string())).collect(),
        }
    }

    #[test]
    fn parses_tsv_with_escapes() {
        let t =
            Translit::parse_tsv("5B36\t\"Kaka \"\n0022\t\"\\\"\"\n0488\t\"*100.000*\"\n").unwrap();
        assert_eq!(t.get('嬶'), "Kaka ");
        assert_eq!(t.get('"'), "\"");
        assert_eq!(t.latin("嬶҈"), "Kaka *100.000*");
    }

    #[test]
    fn picks_representatives_and_builds_trie() {
        let t = translit(&[
            ('a', "a"),
            ('A', "A"),
            ('바', "ba"),
            ('ꀠ', "ba"),
            ('嬶', "Kaka "),
            ('क', "k"),
            ('҈', "*100.000*"),
            (' ', " "),
            (',', ","),
        ]);
        let p = &crate::model::FLASH_V2_5;
        let set = ChunkSet::new(&t, p, |s| p.script(s).default_on);
        let by_latin: HashMap<&str, char> = set
            .chunks
            .iter()
            .map(|c| (c.latin.as_str(), c.ch))
            .collect();
        assert_eq!(by_latin["a"], 'a', "lowercase Latin, never uppercase");
        assert_eq!(by_latin["ba"], '바', "Hangul preferred over Yi");
        assert_eq!(
            by_latin["kaka "], '嬶',
            "CJK keeps its trailing word boundary"
        );
        assert_eq!(
            by_latin[" "], ' ',
            "space beats comma as the boundary chunk"
        );
        assert!(
            !by_latin.contains_key("k"),
            "Devanagari is read natively, so excluded"
        );
        assert_eq!(
            set.chunks.iter().find(|c| c.ch == '҈').unwrap().kind,
            ChunkKind::Phonetic
        );

        let walk = |s: &str| s.bytes().try_fold(Trie::ROOT, |n, b| set.trie.step(n, b));
        let ba = walk("ba").unwrap();
        assert_eq!(set.get(set.trie.chunk_at(ba).unwrap()).ch, '바');
        assert!(set.trie.chunk_at(walk("b").unwrap()).is_none());
        assert!(walk("100").is_none(), "phonetic chunks aren't in the trie");
    }

    #[test]
    fn combining_letters_give_joining_versions() {
        let t = translit(&[
            ('a', "a"),
            ('t', "t"),
            (' ', " "),
            ('\u{36D}', "t"),
            ('\u{36F}', "x"),
        ]);
        let p = &crate::model::FLASH_V2_5;
        let set = ChunkSet::for_scripts(&t, p, &Scripts::All).unwrap();
        let walk = |step: fn(&Trie, u32, u8) -> Option<u32>, s: &str| {
            s.bytes().try_fold(Trie::ROOT, |n, b| step(&set.trie, n, b))
        };
        let ch = |id: Option<u32>| id.map(|i| set.get(i).ch);

        // `t` has both versions; the start one is the plain letter.
        let t_node = walk(Trie::step, "t").unwrap();
        assert_eq!(ch(set.trie.chunk_at(t_node)), Some('t'));
        assert_eq!(
            ch(set.trie.joins_at(t_node).first().copied()),
            Some('\u{36D}')
        );
        assert!(set.get(set.trie.joins_at(t_node)[0]).joins);
        // `x` exists only as a joining version: `step` can't reach it.
        assert!(walk(Trie::step, "x").is_none());
        let node = walk(Trie::step_any, "x").unwrap();
        assert_eq!(set.trie.chunk_at(node), None);
        assert!(!set.trie.joins_at(node).is_empty());
        // Start versions keep the ids they had without joining versions.
        let starts = set.chunks.iter().take_while(|c| !c.joins).count();
        assert_eq!(starts, 3);
        assert_eq!(set.joining(), 2);
        assert!(set.chunks[starts..].iter().all(|c| c.joins));
        let plain = ChunkSet::new(&t, p, |s| !s.joins());
        assert_eq!(plain.joining(), 0);
        assert_eq!(
            plain.trie.len(),
            walk_len(&set),
            "same trie as seen by `step`"
        );
    }

    #[test]
    fn jamo_give_start_and_joining_versions() {
        let t = translit(&[
            ('n', "n"),
            ('ᄂ', "n"),
            ('ᆫ', "n"),
            ('ᅦ', "e"),
            ('\u{364}', "e"),
            ('테', "te"),
        ]);
        let p = &crate::model::FLASH_V2_5;
        let set = ChunkSet::for_scripts(&t, p, &Scripts::All).unwrap();
        let node = |s: &str| {
            s.bytes()
                .try_fold(Trie::ROOT, |n, b| set.trie.step_any(n, b))
                .unwrap()
        };
        let chars = |ids: &[u32]| ids.iter().map(|&i| set.get(i).ch).collect::<Vec<_>>();
        // Plain `n` is the start version; jamo L and T "n" join after different types.
        assert_eq!(set.get(set.trie.chunk_at(node("n")).unwrap()).ch, 'n');
        assert_eq!(chars(set.trie.joins_at(node("n"))), ['ᄂ', 'ᆫ']);
        // The combining letter comes before the jamo V.
        assert_eq!(chars(set.trie.joins_at(node("e"))), ['\u{364}', 'ᅦ']);
        assert_eq!(Hangul::of('테'), Some(Hangul::LV));
        assert_eq!(Hangul::of('잍'), Some(Hangul::LVT));
        assert!(Hangul::L.joins(Hangul::LV) && !Hangul::LV.joins(Hangul::LV));
        // Jamo off: no joining versions from them.
        let plain = ChunkSet::new(&t, p, |s| s != Script::HangulJamo);
        assert_eq!(plain.joining(), 1);
        assert!(plain.chunks.iter().all(|c| c.script != Script::HangulJamo));
    }

    /// Nodes `step` can reach.
    fn walk_len(set: &ChunkSet) -> usize {
        let mut n = 0;
        let mut stack = vec![Trie::ROOT];
        while let Some(node) = stack.pop() {
            n += 1;
            stack.extend(
                (b'a'..=b'z')
                    .chain([BOUNDARY])
                    .filter_map(|b| set.trie.step(node, b)),
            );
        }
        n
    }

    #[test]
    fn combining_letters_by_profile() {
        let t = translit(&[('a', "a"), ('\u{36D}', "t"), ('\u{1DE4}', "s")]);
        let flash = &crate::model::FLASH_V2_5;
        let joins = |set: &ChunkSet| -> Vec<char> {
            set.chunks
                .iter()
                .filter(|c| c.joins)
                .map(|c| c.ch)
                .collect()
        };
        // Flash: the main block is on by default; it drops the supplement (exp22).
        let default = ChunkSet::for_scripts(&t, flash, &Scripts::Default).unwrap();
        assert_eq!(joins(&default), ['\u{36D}']);
        let all = ChunkSet::for_scripts(&t, flash, &Scripts::All).unwrap();
        assert_eq!(joins(&all), ['\u{36D}']);
        let supp = Scripts::from_names(&["combining-latin-supplement"]).unwrap();
        let err = ChunkSet::for_scripts(&t, flash, &supp).err().unwrap();
        assert!(err.contains("dropped"), "{err}");
        // Multilingual v2 hasn't been measured on them.
        let ml = &crate::model::MULTILINGUAL_V2;
        let default = ChunkSet::for_scripts(&t, ml, &Scripts::Default).unwrap();
        assert!(joins(&default).is_empty());
        let only = Scripts::from_names(&["combining-latin"]).unwrap();
        let err = ChunkSet::for_scripts(&t, ml, &only).err().unwrap();
        assert!(err.contains("not been measured"), "{err}");
        assert_eq!(Script::of('\u{363}'), Script::CombiningLatin);
        assert_eq!(Script::of('\u{1DF4}'), Script::CombiningLatinSupplement);
        assert_eq!(
            Script::of('\u{301}'),
            Script::Other,
            "accents aren't letters"
        );
    }

    #[test]
    fn flash_v2_searches_devanagari_and_cyrillic() {
        let t = translit(&[
            ('k', "k"),
            ('क', "k"),
            ('श', "sh"),
            ('щ', "shch"),
            ('Щ', "Shch"),
            ('\u{1DE4}', "s"),
        ]);
        let v2 = crate::model::for_model("eleven_flash_v2").unwrap();
        let set = ChunkSet::for_scripts(&t, v2, &Scripts::Default).unwrap();
        let mut chars: Vec<char> = set.chunks.iter().map(|c| c.ch).collect();
        chars.sort();
        assert_eq!(chars, ['k', 'щ', 'श'], "a plain letter wins over `क`");
        let only = Scripts::from_names(&["devanagari", "cyrillic"]).unwrap();
        let set = ChunkSet::for_scripts(&t, v2, &only).unwrap();
        assert_eq!(set.chunks.len(), 3);
    }

    #[test]
    fn script_names_round_trip() {
        for s in Script::ALL {
            assert_eq!(Script::from_name(s.name()), Ok(s));
        }
        assert_eq!(Script::from_name("Hangul"), Ok(Script::Hangul));
        assert_eq!(Script::from_name("cjk-compat"), Ok(Script::CjkCompat));
        let mut names: Vec<&str> = Script::ALL.iter().map(|s| s.name()).collect();
        names.dedup();
        assert_eq!(names.len(), Script::ALL.len(), "names are unique");
    }

    #[test]
    fn unknown_script_name_lists_valid_names() {
        let err = Script::from_name("klingon").unwrap_err();
        assert!(err.contains("unknown script `klingon`"), "{err}");
        assert!(
            err.contains("hangul") && err.contains("cjk-compat"),
            "{err}"
        );
        let err = Scripts::from_names(&["hangul", "klingon"]).unwrap_err();
        assert!(err.contains("`klingon`"), "{err}");
    }

    fn fixture() -> Translit {
        translit(&[
            ('a', "a"),
            (' ', " "),
            ('바', "ba"),
            ('ꀠ', "ba"),
            ('ꀊ', "a"),
            ('ሀ', "ha"),
            ('क', "k"),
        ])
    }

    fn scripts_of(set: &ChunkSet) -> Vec<Script> {
        let mut s: Vec<Script> = set.chunks.iter().map(|c| c.script).collect();
        s.sort();
        s.dedup();
        s
    }

    #[test]
    fn keeps_only_allowed_scripts() {
        let p = &crate::model::FLASH_V2_5;
        let t = fixture();

        let only_yi = ChunkSet::for_scripts(&t, p, &Scripts::from_names(&["yi"]).unwrap()).unwrap();
        assert_eq!(scripts_of(&only_yi), [Script::Yi]);
        let by_latin: HashMap<&str, char> = only_yi
            .chunks
            .iter()
            .map(|c| (c.latin.as_str(), c.ch))
            .collect();
        assert_eq!(
            by_latin["ba"], 'ꀠ',
            "Yi represents `ba` once Hangul is out"
        );

        let default = ChunkSet::for_scripts(&t, p, &Scripts::Default).unwrap();
        assert_eq!(
            scripts_of(&default),
            [Script::Latin, Script::Hangul],
            "Ethiopic is off by default; Yi's `a` and `ba` lose to Latin and Hangul"
        );
        let all = ChunkSet::for_scripts(&t, p, &Scripts::All).unwrap();
        assert!(scripts_of(&all).contains(&Script::Ethiopic));
        assert!(!scripts_of(&all).contains(&Script::Devanagari));
    }

    #[test]
    fn rejects_scripts_the_model_cannot_use() {
        let p = &crate::model::FLASH_V2_5;
        let t = fixture();
        let err = |names: &[&str]| {
            ChunkSet::for_scripts(&t, p, &Scripts::from_names(names).unwrap())
                .err()
                .unwrap()
        };
        let native = err(&["hangul", "devanagari"]);
        assert!(
            native.contains("`devanagari`") && native.contains("natively"),
            "{native}"
        );
        assert!(
            native.contains("hangul") && !native.contains("cyrillic,"),
            "{native}"
        );
        let unmeasured = err(&["other"]);
        assert!(unmeasured.contains("not been measured"), "{unmeasured}");
        let none = err(&[]);
        assert!(none.contains("no scripts"), "{none}");
    }
}
