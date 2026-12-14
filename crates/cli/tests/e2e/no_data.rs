//! Argument handling that needs no data file: these run under plain `cargo test`.

use crate::common::{empty_cwd, out_dir, phono_env, phono_raw, without_scratch_dir};
use phono_core::data::FORMAT_VERSION;

const COMMANDS: [&str; 6] = [
    "phones",
    "read",
    "spell",
    "score",
    "compress",
    "completions",
];
/// Commands for measuring the scorer, left out of the top-level command list.
const RESEARCH: [&str; 3] = ["calibrate", "fit", "eval"];

#[test]
fn help_lists_the_commands_and_hides_the_research_ones() {
    for flag in ["-h", "--help"] {
        let run = phono_raw(&[flag]).ok();
        for cmd in COMMANDS {
            run.has_line(&format!("  {cmd} …"));
        }
        for cmd in RESEARCH {
            assert!(
                run.line(&format!("  {cmd} ")).is_none(),
                "{cmd} is listed:\n{}",
                run.stdout
            );
        }
        run.has_line("Examples:");
    }
    // Hidden, not removed: each still runs and has its own help.
    for cmd in RESEARCH {
        phono_raw(&[cmd, "--help"]).ok();
    }
    phono_raw(&["--help"])
        .ok()
        .has_line("Research commands, not listed above: …");
}

/// The CLI ships on its own, so its help names nothing from this repo's tooling. The data paths
/// it prints are left out: they contain the checkout's path.
#[test]
fn help_names_no_repo_tooling() {
    let mut pages = vec![vec!["--help"]];
    pages.extend(COMMANDS.iter().chain(&RESEARCH).map(|c| vec![*c, "--help"]));
    for args in pages {
        let run = phono_raw(&args).ok();
        let text = without_scratch_dir(&run.stdout);
        for word in ["mise", "//tools", "exp0", "v1–v5", "v6"] {
            assert!(
                !text.contains(word),
                "phono {args:?} mentions {word:?}:\n{}",
                run.stdout
            );
        }
    }
}

#[test]
fn version_names_the_data_format() {
    let want = format!(
        "phono {} (data format {FORMAT_VERSION})",
        env!("CARGO_PKG_VERSION")
    );
    phono_raw(&["--version"]).ok().has_line(&want);
}

#[test]
fn conflicting_flags_are_rejected_before_loading() {
    // clap exits 2 on a usage error, before the data file is read (there is none here).
    for args in [
        &["compress", "bad dream", "--json", "--want", "x"][..],
        &["--scripts", "latin", "--all-scripts", "phones", "x"],
        &["fit", "clips.tsv", "--refit-risks", "--free-risks", "yi"],
        &["calibrate", "clips.tsv", "--word-dump", "w.tsv"],
    ] {
        phono_raw(args).fails(2, &["error:"]);
    }
}

#[test]
fn an_unknown_model_is_rejected_before_loading_with_the_calibrated_ones() {
    phono_raw(&["--model", "eleven_v3", "phones", "x"]).fails(
        2,
        &[
            "invalid value 'eleven_v3' for '--model <ID>'",
            "eleven_flash_v2_5",
            "eleven_multilingual_v2",
        ],
    );
}

#[test]
fn completions_cover_the_listed_commands_but_not_the_research_ones() {
    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let run = phono_raw(&["completions", shell]).ok();
        // Whole words, flags without their dashes (fish writes `-l data`): a description may
        // contain "fit" or "eval" inside another word.
        let words: std::collections::HashSet<&str> = run
            .stdout
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
            .map(|w| w.trim_start_matches('-'))
            .collect();
        for word in COMMANDS.iter().chain(&["data", "model", "no-progress"]) {
            assert!(words.contains(word), "{shell}: no {word}");
        }
        for cmd in RESEARCH {
            assert!(!words.contains(cmd), "{shell}: lists {cmd}");
        }
    }
    // The shells that complete values offer the calibrated models.
    for shell in ["bash", "zsh", "fish"] {
        let run = phono_raw(&["completions", shell]).ok();
        assert!(run.stdout.contains("eleven_multilingual_v2"), "{shell}");
    }
    phono_raw(&["completions", "tcsh"]).fails(2, &["invalid value 'tcsh'"]);
}

#[test]
fn a_missing_data_file_says_where_to_get_it() {
    let missing = out_dir("missing_data").join("phono.bin");
    let missing = missing.display().to_string();
    let release = format!("phono-data/v{FORMAT_VERSION}.x.y release");
    let run = phono_raw(&["--data", &missing, "phones", "x"]).fails(1, &[&missing, &release]);
    // A plain message, not `main`'s Debug-quoted `Error: "…"`.
    assert!(run.stderr.starts_with("error: "), "{}", run.stderr);
    assert!(
        !without_scratch_dir(&run.stderr).contains("mise"),
        "{}",
        run.stderr
    );
}

#[test]
fn without_a_data_file_it_lists_where_it_looked() {
    let user_data = empty_cwd().join("data-home/phono/phono.bin");
    let release = format!("phono-data/v{FORMAT_VERSION}.x.y release");
    let needles = [
        "error: no data file (phono.bin) found",
        "data/generated/phono.bin",
        &release,
        "PHONO_DATA",
    ];
    let run = phono_raw(&["phones", "x"]).fails(1, &needles);
    if cfg!(target_os = "linux") {
        // `phono_env` points XDG_DATA_HOME at `data-home`.
        assert!(
            run.stderr.contains(&user_data.display().to_string()),
            "{}",
            run.stderr
        );
    }
    // An empty PHONO_DATA counts as unset.
    phono_env(&["phones", "x"], &[("PHONO_DATA", "".as_ref())]).fails(1, &needles);
}

#[test]
fn phono_data_names_the_data_file_and_data_overrides_it() {
    let missing = out_dir("phono_data").join("from-env.bin");
    phono_env(&["phones", "x"], &[("PHONO_DATA", &missing)])
        .fails(1, &[&missing.display().to_string()]);
    let flag = out_dir("phono_data_flag").join("from-flag.bin");
    let flag = flag.display().to_string();
    phono_env(
        &["--data", &flag, "phones", "x"],
        &[("PHONO_DATA", &missing)],
    )
    .fails(1, &[&flag]);
}

#[test]
fn progress_and_verbose_flags_are_accepted() {
    // Past argument parsing (exit 1 for the missing data, not clap's 2), anywhere in the line.
    for args in [
        &["--no-progress", "phones", "x"][..],
        &["phones", "x", "--no-progress", "-v"],
        &["compress", "x", "--verbose"],
    ] {
        phono_raw(args).fails(1, &["no data file"]);
    }
}
