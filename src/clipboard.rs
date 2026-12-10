//! Put text on the system clipboard without a dependency.
//!
//! Two routes, both tried: the platform's own command (`clip`, `pbcopy`, `wl-copy`,
//! `xclip`, `xsel`) and an OSC 52 escape, which many terminals (and ssh sessions) honour.

use base64::Engine;
use std::io::Write;
use std::process::{Command, Stdio};

/// Copy `text`. Returns whether a system command took it; the OSC 52 escape is sent either way
/// because a terminal that supports it gives no answer.
pub fn copy(text: &str) -> bool {
    let native = native_copy(text);
    let b64 = base64::engine::general_purpose::STANDARD.encode(text);
    let mut out = std::io::stdout();
    let _ = out.write_all(format!("\x1b]52;c;{b64}\x07").as_bytes()).and_then(|_| out.flush());
    native
}

fn native_copy(text: &str) -> bool {
    let candidates: &[(&str, &[&str])] = if cfg!(windows) {
        &[("clip", &[])]
    } else if cfg!(target_os = "macos") {
        &[("pbcopy", &[])]
    } else {
        &[("wl-copy", &[]), ("xclip", &["-selection", "clipboard"]), ("xsel", &["--clipboard", "--input"])]
    };
    candidates.iter().any(|(cmd, args)| pipe_to(cmd, args, text))
}

fn pipe_to(cmd: &str, args: &[&str], text: &str) -> bool {
    let Ok(mut child) = Command::new(cmd).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
        return false;
    };
    let wrote = child.stdin.take().is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
    child.wait().is_ok_and(|s| s.success()) && wrote
}
