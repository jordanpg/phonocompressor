//! How an English TTS reads a Latin string (stage 2 of reading model T).
//!
//! Tokens: letter runs are words (dictionary pronunciation if known, else G2P; vowel-less runs
//! like `tm` are spelled out as letters), digit runs are numbers (`100.000` → one hundred
//! thousand), and a few symbols are words (`@` → at, per model). Everything else separates words.

use crate::g2p::G2p;
use crate::lexicon::Lexicon;
use crate::phone::Phone;

/// Where a word's pronunciation came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A dictionary word (CMUdict), including number words and symbols read as words.
    Dictionary,
    /// A vowel-less run spelled out letter by letter (`tm` → T M).
    Letters,
    /// Letter-to-sound for a string that is not a dictionary word.
    G2p,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub phones: Vec<Phone>,
    pub source: Source,
    /// Other plausible readings with their probability relative to `phones` (G2P n-best, only
    /// for words not in the dictionary). Used to score how much a candidate depends on the
    /// TTS reading an ambiguous spelling our way (`ge`: G or JH?).
    pub alternatives: Vec<(Vec<Phone>, f32)>,
}

/// How many G2P readings to consider per unknown word.
pub const READING_NBEST: usize = 3;

enum Token {
    Letters(String),
    /// A digit run. `glued`: letters follow with no separator (`3the`), which the TTS handles
    /// unpredictably (see [`ReaderParams::glued_number_drop`]).
    Number {
        text: String,
        glued: bool,
    },
    /// A lone `s` right after a number or an initialism (`2s`, `PCs`): a plural ending.
    Plural,
    Symbol(char),
}

/// Split a letter run around capitals the TTS reads as their own word:
/// - a run of two or more capitals inside a mixed-case run (`checkhimPC` → checkhim · PC, as
///   exp1 heard it);
/// - a single capital ending a run, after two or more lowercase letters: it is read as its
///   letter name. `timE` → "Tim A" (exp2), `nexT` → "next to" (exp4), `yurE` → "you're E"
///   (exp6): 6 of 6 clips. After one letter it stays in the word (`nO` → "no", 4 clips).
///
/// A single capital inside a run stays put: exp5 heard `tHe` as "the". Returns
/// (piece, is_capitals) spans.
fn split_caps(run: &[char]) -> Vec<(usize, usize, bool)> {
    let mixed =
        run.iter().any(|c| c.is_ascii_lowercase()) && run.iter().any(|c| c.is_ascii_uppercase());
    if !mixed {
        return vec![(0, run.len(), false)];
    }
    let mut out = Vec::new();
    let (mut i, mut start) = (0, 0);
    while i < run.len() {
        if run[i].is_ascii_uppercase() {
            let j = (i..run.len())
                .find(|&k| !run[k].is_ascii_uppercase())
                .unwrap_or(run.len());
            let trailing_letter = j - i == 1 && j == run.len() && i >= 2;
            if j - i >= 2 || trailing_letter {
                if i > start {
                    out.push((start, i, false));
                }
                out.push((i, j, true));
                start = j;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    if start < run.len() {
        out.push((start, run.len(), false));
    }
    out
}

/// `latin` without the differences in case that don't change its reading ([`split_caps`]): two
/// strings with the same key are read alike.
pub(crate) fn reading_key(latin: &str) -> String {
    let chars: Vec<char> = latin.chars().collect();
    let letter = |c: char| c.is_ascii_alphabetic() || c == '\'';
    let mut out = String::with_capacity(latin.len());
    let mut i = 0;
    while i < chars.len() {
        if !letter(chars[i]) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && letter(chars[i]) {
            i += 1;
        }
        for (a, b, caps) in split_caps(&chars[start..i]) {
            let piece = chars[start + a..start + b].iter();
            if caps {
                out.extend(piece);
            } else {
                out.extend(piece.map(char::to_ascii_lowercase));
            }
        }
    }
    out
}

/// The end of the number starting at `chars[start]`: digits, with `.` or `,` between them.
pub(crate) fn number_end(chars: &[char], start: usize) -> usize {
    let mut i = start;
    while i < chars.len()
        && (chars[i].is_ascii_digit()
            || (matches!(chars[i], '.' | ',')
                && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())))
    {
        i += 1;
    }
    i
}

fn tokenize(latin: &str, params: &ReaderParams) -> Vec<Token> {
    // Curly apostrophes read like straight ones (`you’re`).
    let chars: Vec<char> = latin
        .chars()
        .map(|c| {
            if matches!(c, '\u{2019}' | '\u{2018}') {
                '\''
            } else {
                c
            }
        })
        .collect();
    let mut out = Vec::new();
    let mut i = 0;
    // The previous token was a number or capitals and nothing separates it from here.
    let mut after_count = false;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphabetic() || (c == '\'' && i > 0 && chars[i - 1].is_ascii_alphabetic()) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphabetic() || chars[i] == '\'') {
                i += 1;
            }
            for (a, b, caps) in split_caps(&chars[start..i]) {
                let piece: String = chars[start + a..start + b].iter().collect();
                // Apostrophes stay for the dictionary lookup (`you're`); `letters` drops them otherwise.
                let w = piece.trim_end_matches('\'').to_ascii_lowercase();
                if after_count && piece == "s" {
                    out.push(Token::Plural);
                } else if !w.is_empty() {
                    out.push(Token::Letters(w));
                }
                after_count = caps;
            }
        } else if c.is_ascii_digit() {
            let start = i;
            i = number_end(&chars, start);
            let plural = chars.get(i) == Some(&'s')
                && !chars.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic());
            let glued = chars.get(i).is_some_and(|c| c.is_ascii_alphabetic()) && !plural;
            out.push(Token::Number {
                text: chars[start..i].iter().collect(),
                glued,
            });
            after_count = true;
        } else {
            if params.symbol_word(c).is_some() {
                out.push(Token::Symbol(c));
            }
            after_count = false;
            i += 1;
        }
    }
    out
}

const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

fn below_thousand(n: u64, out: &mut Vec<&'static str>) {
    if n >= 100 {
        out.push(ONES[(n / 100) as usize]);
        out.push("hundred");
    }
    let r = n % 100;
    if r >= 20 {
        out.push(TENS[(r / 10) as usize]);
        if !r.is_multiple_of(10) {
            out.push(ONES[(r % 10) as usize]);
        }
    } else if r > 0 || n == 0 {
        out.push(ONES[r as usize]);
    }
}

/// English words for a non-negative integer.
pub fn number_words(n: u64) -> Vec<&'static str> {
    let mut out = Vec::new();
    if n == 0 {
        out.push("zero");
        return out;
    }
    for (scale, name) in [
        (1_000_000_000_000, "trillion"),
        (1_000_000_000, "billion"),
        (1_000_000, "million"),
        (1_000, "thousand"),
        (1, ""),
    ] {
        let part = (n / scale) % 1000;
        if part > 0 {
            below_thousand(part, &mut out);
            if !name.is_empty() {
                out.push(name);
            }
        }
    }
    out
}

/// A four-digit number read as two two-digit ones: `1984` → nineteen eighty four, `1500` → fifteen
/// hundred. `None` for round thousands and what follows them up to nine (`3000`, `2005`), which
/// are read in full.
fn pair_words(n: u64) -> Option<Vec<&'static str>> {
    let (high, low) = (n / 100, n % 100);
    if !(10..=99).contains(&high) || (high.is_multiple_of(10) && low < 10) {
        return None;
    }
    let mut out = Vec::new();
    below_thousand(high, &mut out);
    match low {
        0 => out.push("hundred"),
        1..=9 => out.extend(["oh", ONES[low as usize]]),
        _ => below_thousand(low, &mut out),
    }
    Some(out)
}

/// Words for a digit run. Separators followed by exactly three digits group thousands
/// (`100.000`, `100,000`); any other separator is read as "point" with digits spelled out.
/// `pairs`: [`ReaderParams::four_digit_pairs`].
pub(crate) fn number_token_words(tok: &str, pairs: bool) -> Vec<&'static str> {
    if pairs
        && tok.len() == 4
        && let Some(words) = tok.parse().ok().and_then(pair_words)
    {
        return words;
    }
    let groups: Vec<&str> = tok.split(['.', ',']).collect();
    let grouped = groups.len() > 1 && groups[1..].iter().all(|g| g.len() == 3);
    if grouped || groups.len() == 1 {
        let digits: String = tok.chars().filter(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<u64>() {
            return number_words(n);
        }
    }
    let mut out = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        if i > 0 {
            out.push("point");
        }
        if i == 0 {
            out.extend(g.parse::<u64>().map(number_words).unwrap_or_default());
        } else {
            out.extend(
                g.chars()
                    .map(|d| ONES[d.to_digit(10).unwrap_or(0) as usize]),
            );
        }
    }
    out
}

pub struct Reader<'a> {
    pub lexicon: &'a Lexicon,
    pub g2p: &'a G2p,
    pub params: ReaderParams,
}

/// How the model splits and reads run-together letters and numbers. The values come from the
/// model's harness clips ([`crate::model::ModelProfile::reader`]).
#[derive(Clone, Copy, Debug)]
pub struct ReaderParams {
    /// Word splitting costs: each piece costs 1; a dictionary piece of only 3 letters costs this
    /// much extra (CMUdict is full of short names and acronyms).
    pub split_short_word: f32,
    /// Cost per letter of a piece left to G2P.
    pub split_g2p_letter: f32,
    /// Extra cost of a one-letter piece ("d" + "isis"): rarely how a reader splits a word.
    pub split_lone_letter: f32,
    /// Cost of a split between a consonant letter and a vowel letter (`mold|ifrog`, `is|epic`):
    /// readers carry the consonant over to the vowel (maximal onset).
    pub split_onset: f32,
    /// How often a number glued to following letters (`3the`, `2eut`) is dropped, relative to
    /// being read.
    pub glued_number_drop: f32,
    /// Whether a four-digit number is read in pairs (`1984` → nineteen eighty four, `1500` →
    /// fifteen hundred) rather than in full (one thousand nine hundred eighty four).
    pub four_digit_pairs: bool,
    /// Symbols read as words (`&` → and). Any other symbol separates words silently. A subset of
    /// [`crate::chunks::SYMBOL_WORDS`].
    pub symbol_words: &'static [(char, &'static str)],
    /// How the reader trusts the G2P on words not in the dictionary ([`G2pConfidence`]).
    pub g2p: G2pConfidence,
}

/// Which G2P readings of an unknown word the prediction averages over, and how much it trusts
/// the best one. The G2P is trained on dictionary words, so its probabilities say how English
/// spells a word, not how sure a TTS is to read a pseudo-word that way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct G2pConfidence {
    /// Readings kept per word (the best one and `nbest − 1` alternatives).
    pub nbest: usize,
    /// Alternatives weigh `(p / p_best)^(1 / temperature)`: above 1 the best reading is
    /// trusted less.
    pub temperature: f32,
    /// Readings that differ only in stress are one reading, with their probabilities summed,
    /// so the alternatives are different sounds rather than stress variants (`dox`: D AA1 K S,
    /// D AA0 K S, D AA2 K S).
    pub merge_stress: bool,
}

impl G2pConfidence {
    /// v2–v6: the 3 best readings as the G2P ranks them.
    pub const V2: G2pConfidence = G2pConfidence {
        nbest: READING_NBEST,
        temperature: 1.0,
        merge_stress: false,
    };
}

/// Readings decoded per kept reading when merging stress variants: most words have 2–4.
const MERGE_DECODE: usize = 4;

impl ReaderParams {
    /// Word this model reads a symbol as, if any.
    pub fn symbol_word(&self, c: char) -> Option<&'static str> {
        self.symbol_words
            .iter()
            .find(|&&(s, _)| s == c)
            .map(|&(_, w)| w)
    }
}

fn has_vowel(w: &str) -> bool {
    w.bytes().any(|b| b"aeiouy".contains(&b))
}

impl Reader<'_> {
    /// G2P reading plus alternatives weighted by probability relative to the best one
    /// ([`ReaderParams::g2p`]).
    fn g2p_word_nbest(&self, w: &str) -> Word {
        let conf = self.params.g2p;
        let keep = conf.nbest.max(1);
        let decoded = self.g2p.pronounce(
            w,
            if conf.merge_stress {
                keep * MERGE_DECODE
            } else {
                keep
            },
        );
        let best_lp = decoded.first().map(|(_, lp)| *lp).unwrap_or(0.0);
        // (phones, probability relative to the best decoded reading)
        let mut readings: Vec<(Vec<Phone>, f64)> = Vec::new();
        for (p, lp) in decoded {
            let rel = (lp - best_lp).exp();
            // Same phones whatever their stress (AA0, AA1 and AA2 are one).
            let same = |q: &Vec<Phone>| {
                q.len() == p.len()
                    && q.iter()
                        .zip(&p)
                        .all(|(a, b)| a.base() == b.base() && a.is_vowel() == b.is_vowel())
            };
            match readings
                .iter_mut()
                .find(|(q, _)| conf.merge_stress && same(q))
            {
                Some(r) => r.1 += rel,
                None => readings.push((p, rel)),
            }
        }
        // Merged readings can overtake the one that came first.
        readings.sort_by(|a, b| b.1.total_cmp(&a.1));
        readings.truncate(keep);
        let mut it = readings.into_iter();
        let (phones, best) = it.next().unwrap_or_default();
        let alternatives = it
            .map(|(p, rel)| (p, (rel / best).powf(1.0 / conf.temperature as f64) as f32))
            .collect();
        Word {
            text: w.to_string(),
            phones,
            source: Source::G2p,
            alternatives,
        }
    }

    /// Split a letter run into dictionary words where that covers it better than reading it
    /// whole. The TTS does this: exp1 heard "iowasux" as "Iowa sucks", "baddream" as "bad dream".
    /// Returns (piece, is_dictionary_word).
    pub fn segment<'w>(&self, w: &'w str) -> Vec<(&'w str, bool)> {
        let p = &self.params;
        let n = w.len();
        let bytes = w.as_bytes();
        let mut best: Vec<(f32, usize, bool)> = vec![(f32::INFINITY, 0, false); n + 1];
        best[0].0 = 0.0;
        for i in 0..n {
            if best[i].0.is_infinite() {
                continue;
            }
            let onset =
                if i > 0 && !b"aeiouy".contains(&bytes[i - 1]) && b"aeiou".contains(&bytes[i]) {
                    p.split_onset
                } else {
                    0.0
                };
            for j in i + 1..=n {
                let piece = &w[i..j];
                let lone = if piece.len() == 1 && n > 1 {
                    p.split_lone_letter
                } else {
                    0.0
                };
                let g2p_cost = 1.0 + p.split_g2p_letter * piece.len() as f32 + lone + onset;
                let dict_cost =
                    (piece.len() >= 3 && has_vowel(piece) && self.lexicon.first(piece).is_some())
                        .then_some(
                            1.0 + if piece.len() == 3 {
                                p.split_short_word
                            } else {
                                0.0
                            } + onset,
                        );
                let (cost, dict) = match dict_cost {
                    Some(d) if d <= g2p_cost => (d, true),
                    _ => (g2p_cost, false),
                };
                if best[i].0 + cost < best[j].0 {
                    best[j] = (best[i].0 + cost, i, dict);
                }
            }
        }
        let mut pieces = Vec::new();
        let mut j = n;
        while j > 0 {
            let (_, i, dict) = best[j];
            pieces.push((&w[i..j], dict));
            j = i;
        }
        pieces.reverse();
        pieces
    }

    fn letters(&self, w: &str, out: &mut Vec<Word>) {
        if w.contains('\'') {
            if let Some(p) = self.lexicon.first(w) {
                out.push(Word {
                    text: w.to_string(),
                    phones: p.to_vec(),
                    source: Source::Dictionary,
                    alternatives: vec![],
                });
                return;
            }
            let bare: String = w.chars().filter(|&c| c != '\'').collect();
            return self.letters(&bare, out);
        }
        if let Some(p) = self.lexicon.first(w) {
            out.push(Word {
                text: w.to_string(),
                phones: p.to_vec(),
                source: Source::Dictionary,
                alternatives: vec![],
            });
        } else if !has_vowel(w) {
            // No vowel letters: read as an initialism (`tm` → T M).
            let phones = w
                .chars()
                .flat_map(|c| {
                    self.lexicon
                        .first(&c.to_string())
                        .map(|p| p.to_vec())
                        .unwrap_or_default()
                })
                .collect();
            out.push(Word {
                text: w.to_string(),
                phones,
                source: Source::Letters,
                alternatives: vec![],
            });
        } else {
            for (piece, dict) in self.segment(w) {
                if dict {
                    let phones = self.lexicon.first(piece).unwrap_or_default().to_vec();
                    out.push(Word {
                        text: piece.to_string(),
                        phones,
                        source: Source::Dictionary,
                        alternatives: vec![],
                    });
                } else {
                    out.push(self.g2p_word_nbest(piece));
                }
            }
        }
    }

    fn word(&self, w: &str) -> Vec<Phone> {
        let mut out = Vec::new();
        self.letters(w, &mut out);
        out.into_iter().flat_map(|w| w.phones).collect()
    }

    /// Read a Latin string as English words.
    pub fn read(&self, latin: &str) -> Vec<Word> {
        let mut out: Vec<Word> = Vec::new();
        for tok in tokenize(latin, &self.params) {
            match tok {
                Token::Letters(w) => self.letters(&w, &mut out),
                Token::Number { text, glued } => {
                    let words = number_token_words(&text, self.params.four_digit_pairs);
                    if glued {
                        // One word, so the n-best expectation can drop it as a whole.
                        let phones = words.iter().flat_map(|w| self.word(w)).collect();
                        let text = words.join(" ");
                        out.push(Word {
                            text,
                            phones,
                            source: Source::Dictionary,
                            alternatives: vec![(vec![], self.params.glued_number_drop)],
                        });
                    } else {
                        for w in words {
                            out.push(Word {
                                text: w.to_string(),
                                phones: self.word(w),
                                source: Source::Dictionary,
                                alternatives: vec![],
                            });
                        }
                    }
                }
                Token::Plural => {
                    let last = out.last().and_then(|w| w.phones.last().copied());
                    out.push(Word {
                        text: "s".into(),
                        phones: plural_ending(last),
                        source: Source::Dictionary,
                        alternatives: vec![],
                    });
                }
                Token::Symbol(c) => {
                    let w = self.params.symbol_word(c).unwrap_or_default();
                    out.push(Word {
                        text: w.to_string(),
                        phones: self.word(w),
                        source: Source::Dictionary,
                        alternatives: vec![],
                    });
                }
            }
        }
        out.retain(|w| !w.phones.is_empty());
        out
    }
}

/// English plural ending after a word ending in `last`: /ɪz/ after sibilants, /s/ after other
/// voiceless consonants, /z/ otherwise.
fn plural_ending(last: Option<Phone>) -> Vec<Phone> {
    let p = |s: &str| Phone::parse(s).expect("ARPAbet");
    match last.map(|l| crate::phone::ARPABET[l.base() as usize]) {
        Some("S" | "Z" | "SH" | "ZH" | "CH" | "JH") => vec![p("IH0"), p("Z")],
        Some("P" | "T" | "K" | "F" | "TH") => vec![p("S")],
        _ => vec![p("Z")],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::g2p::{DEFAULT_ORDER, G2pModel, Unit};
    use crate::phone::{fmt_phones, parse_pron};

    /// A G2P that reads `ta` as T AA1, T AA0 or T EY1.
    fn toy_g2p() -> G2p {
        let u = |l: &str, p: &str| Unit {
            letters: l.into(),
            phones: parse_pron(p).unwrap(),
        };
        let words = [
            vec![u("t", "T"), u("a", "AA1")],
            vec![u("t", "T"), u("a", "AA1")],
            vec![u("t", "T"), u("a", "AA0")],
            vec![u("t", "T"), u("a", "EY1")],
        ];
        G2p::new(G2pModel::train(words.iter().map(|w| w.as_slice()), DEFAULT_ORDER).unwrap())
    }

    fn read_ta(g2p: &G2p, conf: G2pConfidence) -> Word {
        let lexicon = Lexicon::default();
        let params = ReaderParams {
            g2p: conf,
            ..crate::model::FLASH_V2_5.reader
        };
        Reader {
            lexicon: &lexicon,
            g2p,
            params,
        }
        .g2p_word_nbest("ta")
    }

    #[test]
    fn g2p_confidence_shapes_the_alternatives() {
        let g2p = toy_g2p();
        let v2 = read_ta(&g2p, G2pConfidence::V2);
        assert_eq!(fmt_phones(&v2.phones), "T AA1");
        let alts: Vec<String> = v2.alternatives.iter().map(|(p, _)| fmt_phones(p)).collect();
        assert!(alts.contains(&"T AA0".to_string()), "{alts:?}");
        let ey = |w: &Word| {
            w.alternatives
                .iter()
                .find(|(p, _)| fmt_phones(p) == "T EY1")
                .map(|&(_, r)| r)
                .expect("T EY1 is an alternative")
        };
        // Temperature 2: each weight is the square root of its weight at 1.
        let hot = read_ta(
            &g2p,
            G2pConfidence {
                temperature: 2.0,
                ..G2pConfidence::V2
            },
        );
        assert!((ey(&hot) - ey(&v2).sqrt()).abs() < 1e-5);
        // Merged: T AA0 joins T AA1, so the alternatives are other sounds and weigh less
        // against the larger best reading.
        let merged = read_ta(
            &g2p,
            G2pConfidence {
                merge_stress: true,
                ..G2pConfidence::V2
            },
        );
        assert_eq!(fmt_phones(&merged.phones), "T AA1");
        assert!(
            merged
                .alternatives
                .iter()
                .all(|(p, _)| fmt_phones(p) != "T AA0"),
            "{:?}",
            merged.alternatives
        );
        assert!(ey(&merged) < ey(&v2));
    }

    #[test]
    fn numbers() {
        assert_eq!(number_words(100_000).join(" "), "one hundred thousand");
        assert_eq!(number_words(21).join(" "), "twenty one");
        assert_eq!(number_words(1_000_005).join(" "), "one million five");
        let words = |t| number_token_words(t, false).join(" ");
        assert_eq!(words("100.000"), "one hundred thousand");
        assert_eq!(words("3.14"), "three point one four");
        assert_eq!(words("1984"), "one thousand nine hundred eighty four");
    }

    #[test]
    fn four_digit_numbers_in_pairs() {
        let words = |t| number_token_words(t, true).join(" ");
        // As exp24 and exp25 heard Flash v2 and Turbo v2 read them.
        assert_eq!(words("1984"), "nineteen eighty four");
        assert_eq!(words("1900"), "nineteen hundred");
        assert_eq!(words("1500"), "fifteen hundred");
        assert_eq!(words("2024"), "twenty twenty four");
        assert_eq!(words("2005"), "two thousand five");
        assert_eq!(words("3000"), "three thousand");
        // By the same pattern.
        assert_eq!(words("1000"), "one thousand");
        assert_eq!(words("1066"), "ten sixty six");
        assert_eq!(words("1905"), "nineteen oh five");
        // Only bare four-digit numbers.
        for t in ["7", "150", "10000", "1,984", "1.000", "3.14", "0123"] {
            assert_eq!(words(t), number_token_words(t, false).join(" "), "{t}");
        }
    }

    fn toks(s: &str) -> Vec<String> {
        toks_with(s, &crate::model::FLASH_V2_5.reader)
    }

    fn toks_with(s: &str, params: &ReaderParams) -> Vec<String> {
        tokenize(s, params)
            .into_iter()
            .map(|t| match t {
                Token::Letters(w) => format!("L:{w}"),
                Token::Number { text, glued } => {
                    format!("N:{text}{}", if glued { "+" } else { "" })
                }
                Token::Plural => "P".into(),
                Token::Symbol(c) => format!("S:{c}"),
            })
            .collect()
    }

    #[test]
    fn tokenizes() {
        assert_eq!(
            toks("*100.000*apartment's @ x-y"),
            ["N:100.000", "L:apartment's", "S:@", "L:x", "L:y"]
        );
    }

    #[test]
    fn reading_keys_differ_only_where_the_reading_does() {
        // A capital inside a word, or after one letter, is read like a lowercase one.
        for (a, b) in [
            ("no riz", "No Riz"),
            ("the", "tHe"),
            ("no", "nO"),
            ("you're", "yOu're"),
        ] {
            assert_eq!(reading_key(a), reading_key(b), "{a} / {b}");
        }
        // At the end of a longer word it is its letter's name, and a run of them is a word.
        for (a, b) in [
            ("no riz", "no riZ"),
            ("checkpc", "checkPC"),
            ("riz", "ri z"),
        ] {
            assert_ne!(reading_key(a), reading_key(b), "{a} / {b}");
        }
    }

    #[test]
    fn capitals_and_glued_numbers() {
        assert_eq!(toks("checkhimPC"), ["L:checkhim", "L:pc"]);
        assert_eq!(toks("tHe PCs"), ["L:the", "L:pc", "P"]);
        assert_eq!(toks("CHECK"), ["L:check"]);
        assert_eq!(
            toks("yurE nexT nO aM"),
            ["L:yur", "L:e", "L:nex", "L:t", "L:no", "L:am"]
        );
        assert_eq!(toks("are2s"), ["L:are", "N:2", "P"]);
        assert_eq!(
            toks("3the 2sa no2"),
            ["N:3+", "L:the", "N:2+", "L:sa", "L:no", "N:2"]
        );
    }

    #[test]
    fn symbol_words_follow_the_profile() {
        let ml = &crate::model::MULTILINGUAL_V2.reader;
        assert_eq!(toks("joemama@aha"), ["L:joemama", "S:@", "L:aha"]);
        // Multilingual v2 never read `@` as "at" (exp11–exp13, 0 of 14 clips).
        assert_eq!(toks_with("joemama@aha", ml), ["L:joemama", "L:aha"]);
        assert_eq!(toks_with("you&me", ml), ["L:you", "S:&", "L:me"]);
        assert_eq!(ml.symbol_word('&'), Some("and"));
        assert_eq!(ml.symbol_word('@'), None);
    }
}
