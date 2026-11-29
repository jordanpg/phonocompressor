//! Progress bars and spinners on stderr for the slower commands.
//!
//! They draw only when stderr is a terminal (and `TERM` isn't `dumb`): `indicatif` hides them
//! otherwise, so pipes, logs and tests see nothing. `--no-progress` hides them everywhere. Each
//! clears itself when finished or dropped, including on an error, so only the output stays.
//! Print through [`ProgressBar::suspend`] while one is running, so lines and bar don't mix.

use indicatif::{ProgressBar, ProgressFinish, ProgressStyle};
use std::time::Duration;

/// Whether bars may draw (`--no-progress` turns them off).
#[derive(Clone, Copy)]
pub struct Progress {
    pub enabled: bool,
}

impl Progress {
    /// A bar over `len` steps with the count, elapsed time and ETA: `what` names a step.
    pub fn bar(self, len: usize, what: &str) -> ProgressBar {
        let bar = self.new_bar(Some(len));
        bar.set_style(
            ProgressStyle::with_template(&format!(
                "{{bar:30}} {{pos}}/{{len}} {what} · {{elapsed}} elapsed, ETA {{eta}} {{msg}}"
            ))
            .expect("valid template")
            .progress_chars("█▌ "),
        );
        bar
    }

    /// A spinner with `msg` and the elapsed time, for work with no known length.
    pub fn spinner(self, msg: &str) -> ProgressBar {
        let bar = self.new_bar(None);
        bar.set_style(
            ProgressStyle::with_template("{spinner} {msg} {elapsed}").expect("valid template"),
        );
        bar.set_message(msg.to_owned());
        bar.enable_steady_tick(Duration::from_millis(100));
        bar
    }

    fn new_bar(self, len: Option<usize>) -> ProgressBar {
        let bar = match (self.enabled, len) {
            (false, _) => ProgressBar::hidden(),
            (true, Some(n)) => ProgressBar::new(n as u64),
            (true, None) => ProgressBar::new_spinner(),
        };
        bar.with_finish(ProgressFinish::AndClear)
    }
}
