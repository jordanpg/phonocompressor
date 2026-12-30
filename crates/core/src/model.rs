//! Everything that depends on which TTS model reads the output.
//!
//! The target side (phrase → phones), the phone distances and the search are the same for any
//! model, except that the phrase's numbers are said as the model reads them
//! ([`ReaderParams::four_digit_pairs`]). What differs is how the model reads each script, how
//! reliably it does so, how it splits run-together letters, and the scorer weights fitted to its
//! clips. A [`ModelProfile`] holds those. Each profile comes from harness runs on its own model,
//! so a new model needs an exp0-style probe and a community-message run before it gets a profile.
//!
//! Some reader behavior is still code, not profile data, because only Flash v2.5 has been
//! measured: the capital-letter rules and plurals in [`crate::reading`] and number grouping.
//! Models that read scripts natively (exp0: v3 and v4) also need reading model N, which doesn't
//! exist yet ([`ScriptReading::Native`] scripts are never searched).

use crate::Predict;
use crate::chunks::Script;
use crate::reading::ReaderParams;
use crate::score::Weights;

/// How a model reads a script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptReading {
    /// Reading model T: unidecode's Latin, read as English. The search can use it.
    Transliterated,
    /// Read in its own language (reading model N), which the reader doesn't model yet.
    Native,
    /// Not measured on this model.
    Unmeasured,
    /// The model's text normalization drops it, so it is never said (exp22: the combining
    /// Latin supplement on Flash/Turbo v2.5). The reader reads it as nothing.
    Dropped,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptProfile {
    pub reading: ScriptReading,
    /// Penalty per codepoint for how unpredictable the model's reading of this script has been
    /// in the harness. Scaled by [`Predict::risk_scale`].
    pub risk: f32,
    /// The search uses it unless told otherwise (`--all-scripts`). Only meaningful for
    /// [`ScriptReading::Transliterated`] scripts.
    pub default_on: bool,
}

pub struct ModelProfile {
    /// ElevenLabs model ids this profile covers. Harness clips from other models are ignored.
    pub model_ids: &'static [&'static str],
    pub scripts: fn(Script) -> ScriptProfile,
    /// When several codepoints transliterate to the same chunk, the search uses the one whose
    /// script comes first here (then lowercase forms). Unlisted scripts come last.
    pub script_preference: &'static [Script],
    pub reader: ReaderParams,
    /// Alignment weights for prediction and generation. `phono calibrate` measures truth with
    /// [`Weights::HAND`] whatever the model, so its numbers stay comparable.
    pub weights: Weights,
    pub predict: Predict,
    /// Predicted fidelity from which a guess counts as close enough: below it, the harness heard
    /// most guesses wrong, so a front end should say no result is good. Set from this model's
    /// clips with `phono calibrate`'s close-enough table, not by hand.
    pub close_enough: f32,
    /// The longest run of characters without a space that the model's text normalization leaves
    /// whole. It cuts a longer one with a space: after the last punctuation mark among this many
    /// characters, or else after this many, even inside a word. `None` if not known.
    pub max_run: Option<usize>,
}

impl ModelProfile {
    /// Whether a guess with this predicted fidelity is close enough ([`Self::close_enough`]).
    pub fn is_close_enough(&self, fidelity: f32) -> bool {
        fidelity >= self.close_enough
    }

    /// The main model id (the first of [`ModelProfile::model_ids`]), for messages.
    pub fn id(&self) -> &'static str {
        self.model_ids
            .first()
            .expect("every profile covers at least one model id")
    }

    pub fn script(&self, s: Script) -> ScriptProfile {
        (self.scripts)(s)
    }

    /// Script risk summed over a string's codepoints.
    pub fn risk(&self, text: &str) -> f32 {
        text.chars().map(|c| self.script(Script::of(c)).risk).sum()
    }

    /// Every script's risk, indexed by [`Script::index`].
    pub fn risks(&self) -> [f32; Script::COUNT] {
        Script::ALL.map(|s| self.script(s).risk)
    }

    /// Rank of a script among representatives for the same chunk (lower is preferred).
    pub fn preference(&self, s: Script) -> usize {
        self.script_preference
            .iter()
            .position(|&p| p == s)
            .unwrap_or(self.script_preference.len())
    }
}

/// Every calibrated profile.
pub static PROFILES: &[&ModelProfile] = &[&FLASH_V2_5, &FLASH_V2, &MULTILINGUAL_V2];

/// The profile used when none is named: the model the community writes for.
pub static DEFAULT: &ModelProfile = &FLASH_V2_5;

/// The profile covering an ElevenLabs model id.
pub fn for_model(id: &str) -> Option<&'static ModelProfile> {
    PROFILES.iter().copied().find(|p| p.model_ids.contains(&id))
}

/// The profile covering a model id, or an error that names the calibrated models.
pub fn profile(id: &str) -> Result<&'static ModelProfile, String> {
    for_model(id).ok_or_else(|| {
        format!(
            "no calibrated profile for model `{id}`; calibrated models: {}",
            known_model_ids().join(", ")
        )
    })
}

/// Model ids with a profile, for error messages.
pub fn known_model_ids() -> Vec<&'static str> {
    PROFILES
        .iter()
        .flat_map(|p| p.model_ids.iter().copied())
        .collect()
}

/// `eleven_flash_v2_5`, calibrated on exp0–exp8. exp0 found `eleven_turbo_v2_5` reads the same
/// way, and ElevenLabs calls the two functionally equivalent.
pub static FLASH_V2_5: ModelProfile = ModelProfile {
    model_ids: &["eleven_flash_v2_5", "eleven_turbo_v2_5"],
    scripts: flash_v2_5_scripts,
    script_preference: SCRIPT_PREFERENCE,
    reader: FLASH_READER,
    weights: FLASH_WEIGHTS,
    predict: FLASH_PREDICT,
    close_enough: FLASH_CLOSE_ENOUGH,
    // Every text on record with a longer run (14, most from exp23, on Flash and Turbo, v2 and
    // v2.5) was cut by this rule, counting letters and punctuation after transliteration; no
    // clip has a longer run left. `.` and `*` are the only marks seen to take the cut, and no
    // text was long enough for a second one: the rest is assumed.
    max_run: Some(31),
};

/// Representative order shared by the calibrated profiles: when several codepoints
/// transliterate to the same chunk, the search uses the first script here.
const SCRIPT_PREFERENCE: &[Script] = &[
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

const FLASH_READER: ReaderParams = ReaderParams {
    split_short_word: 0.5,
    split_g2p_letter: 0.3,
    split_lone_letter: 0.7,
    // The TTS read "varymoldifrog" as "very moldy frog" (exp1), "thisisepicswang" as "this
    // is Sepik swang" (exp2) and "biepbiepamtruck" as "beep beep'em truck" (exp5). 0.3–1.0
    // all help offline; 1.0 also keeps `gigamaxdong` from splitting as gig|amax|dong.
    split_onset: 1.0,
    // exp2–exp5 heard the digit in 5 of 10 clips with a number glued to letters (`3the`,
    // `2eut`). Plural `2s` was read both times.
    glued_number_drop: 1.0,
    // exp24–exp26: "1984", "1900", "2024" and "i have 1500 cats" are read in pairs ("nineteen
    // eighty four", "fifteen hundred"), "2005" and "3000" in full: one text each, 4 of 4 clips on
    // Flash and Turbo v2 and 4 of 4 on v2.5.
    four_digit_pairs: true,
    // exp9: `&` → "and". `@` between words → "at" in 11 of 14 harness clips (clips-all9);
    // at the end of a text it was silent.
    symbol_words: crate::chunks::SYMBOL_WORDS,
    // #4: wider n-bests (6, 10), stress variants merged and temperatures 1.5–5 calibrate
    // better on exp1–exp18 (pearson 0.610 → up to 0.645) but rank within phrases no better
    // (refit with the substitution scales and `risk_scale` held: 72.5–74.2% held out vs 74.5%),
    // and on the hand-picked 34 they swap answers heard exactly for worse or untested ones
    // (entry 295's answer, heard right, for one heard wrong). So the G2P's 3 best, as ranked.
    g2p: crate::reading::G2pConfidence::V2,
};

// v6: deletion and insertion costs fitted by `phono fit` on 408 harness clips (exp1–exp6),
// ranking pairs of answers to the same phrase (λ 0.01, substitution scales held at their
// hand-set values). Losing a sound costs more than v1–v5 assumed, most of all an unstressed
// full vowel (0.45 → 0.94), a singleton consonant (0.7 → 1.23) and an onset (0.9 → 1.22).
// Held-out phrases: within-phrase ranking 80.0% → 83.1% (Whisper-only truth: 74.9% →
// 78.8%). Letting the substitution scales move too scored ~86%, mostly by making vowel
// swaps cheap (3.0 → 1.3); the search avoided vowel swaps so far, so the clips can't say
// whether it would exploit them, and that fit is not used.
const FLASH_WEIGHTS: Weights = Weights {
    del_primary: 1.0,
    del_secondary: 0.84,
    del_unstressed: 0.94,
    del_schwa: 0.37,
    del_onset: 1.22,
    del_cluster: 0.5,
    del_consonant: 1.23,
    ins_stressed: 0.62,
    ins_unstressed: 0.26,
    ins_consonant: 0.75,
    sub_scale: 2.0,
    vowel_sub_scale: 3.0,
    stress_mismatch: 0.18,
    class_mismatch: 0.57,
};

// Fitted with the weights above. The spelling weight was 0.4 in v4 (fit on exp1–exp3).
const FLASH_PREDICT: Predict = Predict {
    nbest: true,
    risk_scale: 1.3,
    spelling: 0.52,
};

// #10: `phono calibrate --heard-well 0.8` on exp1–exp16 (1758 clips, 699 distinct answers, clips
// averaged per answer). Answers predicted at ≥ 0.90 were heard well (Whisper similarity ≥ 0.8)
// in 88% of cases (416 answers), those below in 38% (283). 0.90 is the cut that best separates
// the two (Youden's J 0.55; 0.88 and 0.92 give 0.53 and 0.51). It is also the best cut for
// heard-well levels 0.7 and on exp15–exp16 alone (no weights were fitted on those).
// Being above it is not a promise: 12% of those answers were still misheard.
const FLASH_CLOSE_ENOUGH: f32 = 0.90;

/// `eleven_flash_v2` and `eleven_turbo_v2`, the English-only models, calibrated on exp23–exp25
/// (1230 clips with a target, 288 answers to 106 phrases). What is not set here is Flash v2.5's,
/// because the clips gave no reason to move it. The two models share a profile: they were given
/// the same normalized text for every text, and in exp24 and exp25 they said the 74
/// library phrases' messages alike (truth correlates at 0.93, means 0.002 apart).
pub static FLASH_V2: ModelProfile = ModelProfile {
    model_ids: &["eleven_flash_v2", "eleven_turbo_v2"],
    scripts: flash_v2_scripts,
    script_preference: SCRIPT_PREFERENCE,
    reader: ReaderParams {
        // exp23: a digit glued to letters was read in 12 of 12 clips: `3the` "three the" ×6 (the
        // normalization writes it out) and a digit inside a run, `8i2`, ×6. Flash v2.5 drops
        // about half.
        glued_number_drop: 0.0,
        // `@` inside a run of other scripts, which is how the search uses it, was never "at": 0
        // of 20 clips in 5 texts (`chuxdung@joMama` "Dunga Joe Mama"; v2.5 says "dung at Joe
        // Mama"). Only between plain letters does the normalization write it out (`look@me` "look
        // at me", exp23), as it does `+` ("plus", 6 of 6). `&` was "and" in runs too (exp24,
        // exp25). `%` is Flash v2.5's.
        symbol_words: &[('&', "and"), ('+', "plus"), ('%', "percent")],
        // Split costs: moving each one down and up left `calibrate` within 135–139 of 181
        // within-phrase pairs (137 here). The best, `split_g2p_letter` 0.2, orders 183 of 230
        // on Flash v2.5's exp1–exp9 clips against 192 of 227 at 0.3, so it stays. Capitals: v2
        // has only been heard on `PC` ("PC", 4 of 4 clips).
        ..FLASH_READER
    },
    // Flash v2.5's weights. `phono fit --model eleven_flash_v2 --prior profile --fix
    // sub_scale,vowel_sub_scale,risk_scale --group phrase` on exp23–exp25: held-out
    // within-phrase ranking 74.6–75.3% (5 folds × 4) against 75.1% for these, so no gain.
    weights: FLASH_WEIGHTS,
    predict: FLASH_PREDICT,
    // The clips would allow 0.88–0.94 (Youden's J 0.31–0.35, 0.32 at 0.90; 288 answers), too
    // flat to move it. 70% of the answers above 0.90 were heard well, 38% below.
    close_enough: FLASH_CLOSE_ENOUGH,
    // The texts behind Flash v2.5's limit were cut the same way on both v2 models (exp23).
    max_run: FLASH_V2_5.max_run,
};

/// `eleven_multilingual_v2`, probed in exp11 and calibrated on exp11–exp13 (338 clips). It reads
/// most scripts by transliteration like Flash v2.5, but less clearly (mean truth 0.70 vs 0.78
/// on the same 160 texts).
pub static MULTILINGUAL_V2: ModelProfile = ModelProfile {
    model_ids: &["eleven_multilingual_v2"],
    scripts: multilingual_v2_scripts,
    // exp11 found no transliterated script that reads worse than its neighbours in Flash's
    // order, so the order is the same.
    script_preference: SCRIPT_PREFERENCE,
    reader: ReaderParams {
        // exp11–exp13: a digit glued to letters was read in 11 of 12 clips (`3the` "three the"
        // ×2, `3ᕞ ጔ` "three the gwee"), the 12th unclear. Flash dropped it in about half.
        glued_number_drop: 0.1,
        // Not measured: no clip has a four-digit number on its own.
        four_digit_pairs: false,
        // `@` was never read "at": 0 of 14 clips across 7 texts, against most mid-phrase clips
        // on Flash (11 of 14 between words: `chuxdung@joMama` "dung at Joe Mama" there,
        // "Dunga Joe Mama" here).
        // `&` → "and" in 5 of 6 clips and `%` → "percent" ×2, as on Flash. `+` was read once
        // in 2 clips (`you+me` /j p s m e/, "You, me"): too few to move it.
        symbol_words: &[('&', "and"), ('+', "plus"), ('%', "percent")],
        // Split costs: moving each one down and up (e.g. onset 0.5, 1.5) left `calibrate`
        // within 158–162 of 210 within-phrase pairs, so they stay Flash's.
        ..FLASH_READER
    },
    // Flash's weights. `phono fit --model eleven_multilingual_v2 --prior profile --fix
    // sub_scale,vowel_sub_scale` on the 338 clips: held-out within-phrase ranking 78.8–80.8%
    // (5 folds by phrase × 4, λ 0–0.03) against 79.5% for these weights (measured on the
    // same clips the risks above were set from). Fitted weights lowered the pooled correlation
    // (0.574 → 0.536) and made losing an onset cost 2.9 (here 1.22), so they are not used.
    weights: FLASH_WEIGHTS,
    predict: FLASH_PREDICT,
    close_enough: MULTILINGUAL_V2_CLOSE_ENOUGH,
    // Its longest run so far is 30 characters, one short of Flash's limit.
    max_run: None,
};

// #10: `phono --model eleven_multilingual_v2 calibrate` on exp11–exp14 (406 clips, 173
// answers): 72% heard well at ≥ 0.88 (79 answers), 15% below (94). 0.88 is the best cut for
// heard-well levels 0.7, 0.8 and 0.9 (J 0.59 at 0.8). The model is heard worse than Flash
// overall (41% of answers heard well, against 68%), and its sample is a quarter of Flash's.
const MULTILINGUAL_V2_CLOSE_ENOUGH: f32 = 0.88;

/// Multilingual v2's scripts, from exp11–exp13:
/// - Read natively: Cyrillic (`Привет` in Russian), Devanagari (`कमल` "Kamal", not unidecode's
///   `kml`) and kana (`フリ`, `ふり` "Free"). Kana is the change from Flash, which searches it.
/// - Combining Latin letters haven't been measured on this model (Flash only: #98).
/// - Everything else is read by transliteration, with the same defaults as Flash.
/// - Risks are Flash's except four. Least squares of Flash-profile over-prediction (predicted −
///   truth) on per-script codepoint counts, Multilingual v2's clips against Flash's own:
///   - `҈`: +0.29 per codepoint vs +0.06. Risk 0.18 × `risk_scale` 1.3 covers the difference.
///     exp11 heard it as "Hander a thousand" and exp12's worst messages contain it.
///   - Canadian syllabics, Ethiopic, conjoining jamo: −0.04, −0.08, −0.09 vs +0.03, +0.03,
///     −0.01 (20 or so codepoints each), so their risks come down (0.05 → 0.02, 0.05 → 0,
///     0.03 → 0). These are this model's own values: Flash's syllabics risk later fell to 0.01
///     (#50), and this one stays at 0.02. `phono fit` pointed the same way: without this it cut `risk_scale` to 0.14,
///     because answers in these scripts beat the risk's prediction within phrases (8 pairs).
///     All three stay off by default, so this changes scoring, not the default search.
///   - Every other script's excess was within the ±0.03 that Flash's in-sample check shows.
fn multilingual_v2_scripts(s: Script) -> ScriptProfile {
    use Script::*;
    use ScriptReading::*;
    match s {
        Hiragana | Katakana => ScriptProfile {
            reading: Native,
            risk: 0.1,
            default_on: false,
        },
        CyrillicNumber => ScriptProfile {
            risk: 0.18,
            ..flash_v2_5_scripts(s)
        },
        Ucas => ScriptProfile {
            risk: 0.02,
            ..flash_v2_5_scripts(s)
        },
        // Off by default: heard on this model only in exp11–exp13's messages.
        Ethiopic | HangulJamo => ScriptProfile {
            risk: 0.0,
            default_on: false,
            ..flash_v2_5_scripts(s)
        },
        CombiningLatin | CombiningLatinSupplement => ScriptProfile {
            reading: Unmeasured,
            risk: 0.1,
            default_on: false,
        },
        _ => flash_v2_5_scripts(s),
    }
}

/// Flash v2's scripts, from exp0 and exp23–exp25: Flash v2.5's, except Devanagari and Cyrillic,
/// which the normalization transliterates and v2.5 keeps in their own script. Both get the 0.01
/// of v2.5's other scripts that read well:
/// - Devanagari was heard as intended in every probe (`शिp` "ship", `ञ` "ny", `ट` "tt": 14 of 14
///   clips). `calibrate --fit-risks` puts it below 0 (−0.079), but at 0 the search swaps it for
///   plain letters that score the same, and loses two better answers.
/// - Cyrillic is nearly all `ѯ` "ks": 12 of 12 probe clips, and answers with it are heard level
///   with the same ones spelled `ks`. The fit's +0.066 comes from the phrases that use it, not
///   the letter: a risk of 0.03 or 0.05 orders 2–3 fewer pairs right. It includes `҂` "*1000*",
///   heard as "thousand" in 8 of 8 clips inside library answers but 6 of 12 next to "cats".
///
/// Refitting every script's risk from these clips doesn't rank held-out phrases better (74.9%
/// against 75.1%), so the others stay. `҈` "*100.000*" fits at +0.172, but its 90% interval starts
/// at 0 (22 clips), and a risk of 0.05 to 0.15 orders no more pairs right. CJK characters were
/// heard worse than their 0.03 says (+0.056, 0.028 to 0.102), but v2.5's clips of the same texts
/// say so too (+0.088).
fn flash_v2_scripts(s: Script) -> ScriptProfile {
    match s {
        Script::Devanagari | Script::Cyrillic => ScriptProfile {
            reading: ScriptReading::Transliterated,
            risk: 0.01,
            default_on: true,
        },
        _ => flash_v2_5_scripts(s),
    }
}

/// Flash v2.5's scripts, from exp0–exp4 (risks for kana and syllabics revised on exp1–exp16):
/// - Latin, Hangul and Yi behaved; CJK, kana, syllabics, Ethiopic and conjoining jamo produced
///   most misreadings (the risk values).
/// - Kana and syllabics read better than those risks said (#50). `phono calibrate --fit-risks`
///   on exp1–exp16's 1764 clips puts Katakana and Hiragana at 0 per codepoint (0.03 before) and
///   syllabics at 0.01 (0.05). Set from each cross-validation fold's training clips, these three
///   raise held-out within-phrase ranking from 76.4% to 77.2% with the weights below.
/// - Ethiopic and Canadian syllabics were misread often (mean outcome 0.59 and 0.69 across clips
///   vs 0.76–0.80 for Hangul, Latin, Yi), and Runic came out
///   silent or as "Yeah." (exp0 `ᚠ`), so they are off by default.
/// - Devanagari (exp0: `क` → "ka") and Cyrillic are read natively, except the Cyrillic number
///   signs (`҈` → "*100.000*").
/// - Combining Latin letters (exp22, #105): ElevenLabs' text normalization turns each letter of
///   the main block (U+0363–036F) into its plain letter, on a letter or on a space, on both
///   models (104 of 104 clips), and `calibrate --fit-risks` puts their risk at +0.014 (90%
///   interval 0 to 0.023), so 0.01 stays. They only join the character before them, which saves
///   a grapheme and never a codepoint, so only grapheme counting uses them. The normalization
///   drops every letter of the supplement (U+1DD3–1DF4, 0 of 136 clips said), so it is
///   [`ScriptReading::Dropped`].
/// - Conjoining jamo (exp22): a decomposed syllable gives the same audio as the precomposed
///   one, and the fit puts their risk at −0.020 (−0.036 to −0.004), so 0. On by default since
///   exp26 (#157): with them on, long phrases in 6 graphemes are heard 0.20–0.23 better on all
///   four Flash and Turbo models, and the 74 library phrases the same (−0.001 to +0.005).
fn flash_v2_5_scripts(s: Script) -> ScriptProfile {
    use Script::*;
    use ScriptReading::*;
    let (reading, risk) = match s {
        Latin | Hangul | Yi | CjkCompat | CyrillicNumber | Hiragana | Katakana => {
            (Transliterated, 0.0)
        }
        HangulCompatJamo | Cherokee | Ucas => (Transliterated, 0.01),
        CombiningLatin => (Transliterated, 0.01),
        CombiningLatinSupplement => (Dropped, 0.0),
        HangulJamo => (Transliterated, 0.0),
        CjkUnified => (Transliterated, 0.03),
        Runic | Armenian => (Transliterated, 0.04),
        Ethiopic => (Transliterated, 0.05),
        Devanagari | Cyrillic => (Native, 0.1),
        Other => (Unmeasured, 0.1),
    };
    let default_on = reading == Transliterated && !matches!(s, Ethiopic | Ucas | Runic);
    ScriptProfile {
        reading,
        risk,
        default_on,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_profiles_by_model_id() {
        assert!(std::ptr::eq(
            for_model("eleven_flash_v2_5").unwrap(),
            &FLASH_V2_5
        ));
        assert!(std::ptr::eq(
            for_model("eleven_turbo_v2_5").unwrap(),
            &FLASH_V2_5
        ));
        assert!(
            for_model("eleven_v4").is_none(),
            "v4 reads Hangul natively: not calibrated"
        );
        assert!(std::ptr::eq(
            profile("eleven_turbo_v2_5").unwrap(),
            &FLASH_V2_5
        ));
        let err = profile("eleven_v4").err().unwrap();
        assert!(
            err.contains("`eleven_v4`") && err.contains("eleven_flash_v2_5"),
            "{err}"
        );
    }

    #[test]
    fn finds_multilingual_v2() {
        let p = for_model("eleven_multilingual_v2").unwrap();
        assert!(std::ptr::eq(p, &MULTILINGUAL_V2));
        assert_eq!(p.id(), "eleven_multilingual_v2");
        assert!(
            std::ptr::eq(DEFAULT, &FLASH_V2_5),
            "Flash stays the default"
        );
        let ids = known_model_ids();
        assert!(ids.contains(&"eleven_flash_v2_5") && ids.contains(&"eleven_multilingual_v2"));
    }

    #[test]
    fn flash_v2_and_turbo_v2_share_a_profile() {
        let p = for_model("eleven_flash_v2").unwrap();
        assert_eq!(p.id(), "eleven_flash_v2");
        assert!(std::ptr::eq(for_model("eleven_turbo_v2").unwrap(), p));
        assert!(!std::ptr::eq(p, &FLASH_V2_5));
        assert!(profile("eleven_flash_v3").is_err());
    }

    #[test]
    fn flash_v2_scripts() {
        let p = for_model("eleven_flash_v2").unwrap();
        // exp0, exp23: transliterated here, native on v2.5.
        for s in [Script::Devanagari, Script::Cyrillic] {
            assert_eq!(p.script(s).reading, ScriptReading::Transliterated, "{s:?}");
            assert!(p.script(s).default_on, "{s:?}");
            assert!(p.script(s).risk < FLASH_V2_5.script(s).risk, "{s:?}");
        }
        assert_eq!(
            p.script(Script::CombiningLatinSupplement).reading,
            ScriptReading::Dropped
        );
        // Everything else is as on v2.5.
        for s in Script::ALL {
            if !matches!(s, Script::Devanagari | Script::Cyrillic) {
                assert_eq!(p.script(s), FLASH_V2_5.script(s), "{s:?}");
            }
        }
    }

    #[test]
    fn flash_v2_reads_every_digit() {
        // exp23: a digit before letters was read in 12 of 12 clips.
        let p = for_model("eleven_flash_v2").unwrap();
        assert_eq!(p.reader.glued_number_drop, 0.0);
        // exp24–exp26: "1984" is "nineteen eighty four". Not measured on Multilingual v2.
        assert!(p.reader.four_digit_pairs);
        assert!(FLASH_V2_5.reader.four_digit_pairs);
        assert!(!MULTILINGUAL_V2.reader.four_digit_pairs);
        // exp24, exp25: `@` inside a run is never "at" (0 of 20 clips), unlike on v2.5.
        assert_eq!(p.reader.symbol_word('@'), None);
        assert_eq!(FLASH_V2_5.reader.symbol_word('@'), Some("at"));
        for c in ['&', '+', '%'] {
            assert!(p.reader.symbol_word(c).is_some(), "{c}");
        }
        // It splits long runs as v2.5 does.
        assert_eq!(p.max_run, FLASH_V2_5.max_run);
    }

    #[test]
    fn multilingual_v2_scripts() {
        let p = &MULTILINGUAL_V2;
        // exp11: kana, Cyrillic and Devanagari are read natively.
        for s in [
            Script::Katakana,
            Script::Hiragana,
            Script::Cyrillic,
            Script::Devanagari,
        ] {
            assert_eq!(p.script(s).reading, ScriptReading::Native, "{s:?}");
            assert!(!p.script(s).default_on, "{s:?}");
        }
        for s in [
            Script::Latin,
            Script::Hangul,
            Script::Yi,
            Script::CjkCompat,
            Script::CjkUnified,
            Script::CyrillicNumber,
        ] {
            assert_eq!(p.script(s).reading, ScriptReading::Transliterated, "{s:?}");
            assert!(p.script(s).default_on, "{s:?}");
        }
        for s in [
            Script::Runic,
            Script::HangulJamo,
            Script::Ucas,
            Script::Ethiopic,
        ] {
            assert!(!p.script(s).default_on, "{s:?}");
        }
        // `҈` is read unreliably on this model (exp11–exp13), unlike on Flash.
        assert!(
            p.script(Script::CyrillicNumber).risk > FLASH_V2_5.script(Script::CyrillicNumber).risk
        );
        assert!(p.preference(Script::Hangul) < p.preference(Script::Yi));
        // Ethiopic reads better here than Flash's risk says; conjoining jamo have no risk on
        // either (exp22 on Flash). Syllabics keep this model's own risk (exp11–exp13),
        // whatever Flash's is.
        assert!(p.script(Script::Ethiopic).risk < FLASH_V2_5.script(Script::Ethiopic).risk);
        assert_eq!(p.script(Script::HangulJamo).risk, 0.0);
        assert_eq!(FLASH_V2_5.script(Script::HangulJamo).risk, 0.0);
        assert_eq!(p.script(Script::Ucas).risk, 0.02);
    }

    #[test]
    fn reader_symbols_are_known_symbols() {
        for p in PROFILES {
            for &(c, w) in p.reader.symbol_words {
                assert_eq!(crate::chunks::symbol_word(c), Some(w), "{}: {c}", p.id());
            }
        }
    }

    #[test]
    fn multilingual_v2_reads_glued_numbers() {
        // exp11–exp13: a digit glued to letters was read in 11 of 12 clips, the 12th unclear
        // (Flash: about half).
        assert!(MULTILINGUAL_V2.reader.glued_number_drop < 0.2);
        assert_eq!(FLASH_V2_5.reader.glued_number_drop, 1.0);
    }

    #[test]
    fn flash_scripts() {
        let p = &FLASH_V2_5;
        assert_eq!(p.script(Script::Devanagari).reading, ScriptReading::Native);
        assert!(p.script(Script::Hangul).default_on);
        assert!(!p.script(Script::Runic).default_on);
        assert!(p.preference(Script::Hangul) < p.preference(Script::Yi));
        assert!((p.risk("ᐊ가") - 0.01).abs() < 1e-6);
        // #50: kana and syllabics read about as well as Latin once picked by hand.
        assert_eq!(p.script(Script::Katakana).risk, 0.0);
        assert_eq!(p.script(Script::Hiragana).risk, 0.0);
        assert!(p.script(Script::Hiragana).default_on);
        assert!(
            !p.script(Script::Ucas).default_on,
            "syllabics stay off by default"
        );
        // exp26: on, long phrases are heard far better and short ones the same, on v2 too.
        assert!(p.script(Script::HangulJamo).default_on);
        assert!(FLASH_V2.script(Script::HangulJamo).default_on);
    }
}
