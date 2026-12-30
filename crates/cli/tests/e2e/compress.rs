//! `phono compress`: the JSON shape, the budget, ranking and close-enough flags, scripts, and
//! the text output agreeing with `--json`.

use crate::common::{Guess, compress, phono};
use phono_core::chunks::Script;
use phono_core::count::{CountMode, count};
use phono_core::model::{ModelProfile, profile};
use phono_core::phone::parse_pron;
use phono_core::search::SearchConfig;
use std::collections::HashSet;

/// Checks what every result list must satisfy, whatever the weights: at most `top` results,
/// lengths that match the text, within a budget of `max` in `unit` and the 500-codepoint cap,
/// ranked by score less the search's length cost, one string per reading, the close-enough
/// flag matching the profile's cut, readable phones, and only scripts `allowed` accepts.
#[track_caller]
fn check(
    guesses: &[Guess],
    model: &ModelProfile,
    top: usize,
    (max, unit): (usize, CountMode),
    allowed: impl Fn(Script) -> bool,
) {
    assert!(!guesses.is_empty(), "no results");
    assert!(guesses.len() <= top, "{} results, top {top}", guesses.len());
    let mut readings = HashSet::new();
    for g in guesses {
        // Strings that transliterate alike read alike, unless a capital is said as a letter; the
        // search keeps only the first.
        assert!(
            readings.insert((g.latin.to_lowercase(), g.phones.clone())),
            "{g:?}: a second string reading {:?}",
            g.latin
        );
        assert_eq!(g.codepoints, g.text.chars().count(), "{g:?}");
        assert_eq!(g.graphemes, count(&g.text, CountMode::Graphemes), "{g:?}");
        let size = match unit {
            CountMode::Graphemes => g.graphemes,
            CountMode::Codepoints => g.codepoints,
        };
        assert!(
            size <= max,
            "{g:?}: over the budget of {max} {}",
            unit.name()
        );
        assert!(g.codepoints <= 500, "{g:?}: over the codepoint cap");
        assert!((0.0..=1.0).contains(&g.score), "{g:?}");
        assert_eq!(g.close_enough, model.is_close_enough(g.score), "{g:?}");
        assert!(!g.latin.is_empty(), "{g:?}");
        for word in g.phones.split(" | ") {
            assert!(
                parse_pron(word).is_some_and(|p| !p.is_empty()),
                "{g:?}: bad phones {word:?}"
            );
        }
        for c in g.text.chars() {
            assert!(
                allowed(Script::of(c)),
                "{g:?}: {c:?} is {:?}",
                Script::of(c)
            );
        }
    }
    let cfg = SearchConfig {
        count: unit,
        ..SearchConfig::default()
    };
    let rank = |g: &Guess| g.score - cfg.length_cost(g.graphemes, g.codepoints);
    for w in guesses.windows(2) {
        assert!(
            rank(&w[0]) >= rank(&w[1]),
            "not ranked: {:?} then {:?}",
            w[0],
            w[1]
        );
    }
}

/// `check` at the defaults (top 10, 6 graphemes, the profile's default scripts).
#[track_caller]
fn check_defaults(phrase: &str, model_id: &str) -> Vec<Guess> {
    let model = profile(model_id).unwrap();
    let guesses = compress(phrase, &["--model", model_id]);
    check(&guesses, model, 10, (6, CountMode::Graphemes), |s| {
        model.script(s).default_on
    });
    guesses
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn flash_defaults() {
    for phrase in [
        "bad dream",
        "hundred thousand apartments",
        "zorblax is here",
    ] {
        check_defaults(phrase, "eleven_flash_v2_5");
    }
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn multilingual_defaults() {
    for phrase in ["you and me at home", "good morning everyone"] {
        check_defaults(phrase, "eleven_multilingual_v2");
    }
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn flash_v2_defaults() {
    for model in ["eleven_flash_v2", "eleven_turbo_v2"] {
        check_defaults("bad dream", model);
    }
    check_defaults("shipping is free", "eleven_flash_v2");
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn a_symbol_the_model_skips_is_still_in_the_phrase() {
    // Flash v2 doesn't say `@` inside a run, so the search spells "at".
    for g in check_defaults("me @ you", "eleven_flash_v2") {
        assert!(!g.latin.contains('@'), "{g:?}");
    }
    let best = |phrase| check_defaults(phrase, "eleven_flash_v2").remove(0).text;
    assert_eq!(best("me @ you"), best("me at you"));
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn budget_and_top_options() {
    let flash = profile("eleven_flash_v2_5").unwrap();
    let default_on = |s: Script| flash.script(s).default_on;
    let graphemes = (4, CountMode::Graphemes);
    check(
        &compress("bad dream", &["--max", "4"]),
        flash,
        10,
        graphemes,
        default_on,
    );
    let codepoints = compress("bad dream", &["--max", "4", "--count", "codepoints"]);
    check(
        &codepoints,
        flash,
        10,
        (4, CountMode::Codepoints),
        default_on,
    );
    let wide = compress("zorblax is here", &["--max", "8", "--top", "25"]);
    check(&wide, flash, 25, (8, CountMode::Graphemes), default_on);
    assert!(wide.len() > 10, "--top 25 gave {} results", wide.len());
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn count_and_codepoint_cap_options() {
    let cfg = SearchConfig {
        count: CountMode::Graphemes,
        ..SearchConfig::default()
    };
    let rank = |g: &Guess| g.score - cfg.length_cost(g.graphemes, g.codepoints);
    for phrase in ["where is the skip button", "let it ride 17 black"] {
        let graphemes = compress(phrase, &["--count", "graphemes"]);
        assert!(!graphemes.is_empty(), "{phrase}");
        for g in &graphemes {
            assert_eq!(g.graphemes, count(&g.text, CountMode::Graphemes), "{g:?}");
            assert_eq!(g.codepoints, g.text.chars().count(), "{g:?}");
            assert!(g.graphemes <= 6, "{g:?}: over the budget of 6 graphemes");
        }
        for w in graphemes.windows(2) {
            assert!(rank(&w[0]) >= rank(&w[1]), "not ranked: {w:?}");
        }
    }
    // Graphemes are the default.
    for phrase in ["where is the skip button", "bad dream"] {
        let json = |extra: &[&str]| {
            let mut args = vec!["compress", phrase, "--json"];
            args.extend_from_slice(extra);
            phono(&args).ok().stdout
        };
        assert_eq!(json(&[]), json(&["--count", "graphemes"]), "{phrase}");
    }
    let graphemes = compress("where is the skip button", &["--count", "graphemes"]);
    // The cap holds when it is tighter than the budget.
    let capped = compress("bad dream", &["--max", "8", "--max-codepoints", "5"]);
    assert!(!capped.is_empty());
    assert!(capped.iter().all(|g| g.codepoints <= 5), "{capped:?}");
    // The text output shows graphemes, then codepoints.
    let run = phono(&[
        "compress",
        "where is the skip button",
        "--count",
        "graphemes",
    ])
    .ok();
    let g = &graphemes[0];
    run.has_line(&format!(
        " 1. {:.3}  {}g {}cp  {}…",
        g.score, g.graphemes, g.codepoints, g.text
    ));
}

/// Any string within N codepoints is within N graphemes, so counting graphemes finds what
/// counting codepoints does (`҈㌀s`, which a looser search alone lost), and more: the spelled
/// tiler writes letters as marks (`wͪͤͬͤ…` for "where").
#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn graphemes_find_what_codepoints_find() {
    let phrase = "where is the skip button";
    let graphemes = compress(phrase, &["--count", "graphemes"]);
    let codepoints = compress(phrase, &["--count", "codepoints"]);
    assert!(
        graphemes[0].score > codepoints[0].score + 0.1,
        "{phrase}: {:?} vs {:?}",
        graphemes[0],
        codepoints[0]
    );
    for phrase in ["hundred thousand apartments", "bad dream"] {
        let codepoints = compress(phrase, &["--count", "codepoints"]);
        let graphemes = compress(phrase, &["--count", "graphemes"]);
        assert!(
            graphemes[0].score >= codepoints[0].score - 0.01,
            "{phrase}: {:?} vs {:?}",
            graphemes[0],
            codepoints[0]
        );
    }
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn scripts_option_limits_the_characters() {
    let flash = profile("eleven_flash_v2_5").unwrap();
    let only = [Script::Hangul, Script::Yi];
    let guesses = compress("bad dream", &["--scripts", "hangul,yi"]);
    let six = (6, CountMode::Graphemes);
    check(&guesses, flash, 10, six, |s| only.contains(&s));
    // --all-scripts may use scripts the profile leaves off, and still keeps the other rules.
    let all = compress("bad dream", &["--all-scripts"]);
    check(&all, flash, 10, six, |_| true);
}

/// Quality floors: phrases the engine has answered well since v5. If a deliberate change drops
/// one, look at why before lowering the floor.
#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn familiar_phrases_get_a_close_enough_answer() {
    for phrase in [
        "bad dream",
        "good morning",
        "free kilo",
        "hundred thousand apartments",
    ] {
        let guesses = compress(phrase, &[]);
        assert!(
            guesses[0].close_enough,
            "{phrase}: best is {:?}",
            guesses[0]
        );
    }
}

/// `노 리ᇫ` "no riZ" is a grapheme shorter than `노 리z` but says the letter's name: it must not
/// stand in for it (exp26).
#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn a_capital_that_is_heard_is_another_answer() {
    let top = &compress("no rizz", &[])[0];
    assert_eq!(
        (top.text.as_str(), top.latin.as_str()),
        ("노 리z", "no riz")
    );
    assert!(top.score > 0.99, "{top:?}");
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn text_output_lists_the_json_results() {
    // Counting graphemes, each line shows graphemes, then codepoints; counting codepoints,
    // codepoints only.
    for extra in [&[][..], &["--count", "codepoints"]] {
        let guesses = compress("bad dream", extra);
        let mut args = vec!["compress", "bad dream"];
        args.extend_from_slice(extra);
        let run = phono(&args).ok();
        run.has_line("target: B AE1 D | D R IY1 M");
        let ranked: Vec<&str> = run
            .lines()
            .into_iter()
            .filter(|l| l.as_bytes().get(2) == Some(&b'.'))
            .collect();
        assert_eq!(ranked.len(), guesses.len(), "{}", run.stdout);
        for (i, (line, g)) in ranked.iter().zip(&guesses).enumerate() {
            let size = if extra.is_empty() {
                format!("{}g {}cp", g.graphemes, g.codepoints)
            } else {
                format!("{}cp", g.codepoints)
            };
            let start = format!("{:2}. {:.3}  {size}  {}", i + 1, g.score, g.text);
            assert!(line.starts_with(&start), "{line:?} vs {start:?}");
        }
        assert!(
            run.line("No string of").is_none(),
            "unexpected note:\n{}",
            run.stdout
        );
    }
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn a_tight_budget_says_nothing_scores_well() {
    let cut = profile("eleven_flash_v2_5").unwrap().close_enough;
    for unit in ["graphemes", "codepoints"] {
        let extra = ["--max", "2", "--count", unit];
        let guesses = compress("good morning everyone", &extra);
        assert!(guesses.iter().all(|g| !g.close_enough), "{guesses:?}");
        let mut args = vec!["compress", "good morning everyone"];
        args.extend_from_slice(&extra);
        phono(&args).ok().has_line(&format!(
            "No string of 2 {unit} or fewer scores well (close enough on eleven_flash_v2_5 \
             is {cut:.2} or more). Try a higher budget or a shorter phrase."
        ));
    }
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn want_reports_where_a_string_was_generated() {
    let best = compress("bad dream", &[]).remove(0);
    phono(&["compress", "bad dream", "--want", &best.text])
        .ok()
        .has_line(&format!("want {}: generated at rank …", best.text));
    phono(&["compress", "bad dream", "--want", "zzzz"])
        .ok()
        .has_line("want zzzz: not generated …");
}

#[test]
#[ignore = "needs phono.bin: mise run //crates/cli:e2e"]
fn the_search_is_deterministic() {
    let args = ["compress", "zorblax is here", "--json"];
    assert_eq!(phono(&args).ok().stdout, phono(&args).ok().stdout);
}
