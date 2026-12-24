//! Child processes: environment, error output, redaction.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;

const TAIL_LINES: usize = 12;
const MAX_LINE_CHARS: usize = 400;

/// Prepares ffmpeg or ffprobe. The environment of the server holds secrets, so only the variables
/// needed to start the program are handed on. The process dies with its handle.
pub fn command(program: &Path, args: &[OsString]) -> Command {
    let mut command = Command::new(program);
    command
        .args(args)
        .env_clear()
        .envs(
            ["PATH", "LD_LIBRARY_PATH", "SSL_CERT_FILE", "SSL_CERT_DIR"]
                .iter()
                .filter_map(|name| std::env::var_os(name).map(|value| (*name, value))),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

/// Reads the error output to its end and returns the last lines, without URLs.
pub async fn tail(stderr: impl AsyncRead + Unpin) -> String {
    let mut lines = VecDeque::with_capacity(TAIL_LINES);
    let mut reader = BufReader::new(stderr);
    let mut raw = Vec::new();
    while matches!(reader.read_until(b'\n', &mut raw).await, Ok(n) if n > 0) {
        let line = redact(String::from_utf8_lossy(&raw).trim());
        raw.clear();
        if line.is_empty() {
            continue;
        }
        if lines.len() == TAIL_LINES {
            lines.pop_front();
        }
        lines.push_back(line.chars().take(MAX_LINE_CHARS).collect::<String>());
    }
    Vec::from(lines).join(" | ")
}

/// Stream URLs carry the credentials of debrid accounts.
pub fn redact(line: &str) -> String {
    line.split(' ')
        .map(|word| if word.contains("://") { "[url]" } else { word })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_removed() {
        assert_eq!(
            redact("Error opening input file https://u:p@host/a?token=1: 403 (http://x/y)"),
            "Error opening input file [url] 403 [url]"
        );
    }

    #[tokio::test]
    async fn keeps_only_the_last_lines() {
        let text = (0..50)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let tail = tail(text.as_bytes()).await;
        assert!(tail.starts_with("line 38 | ") && tail.ends_with("line 49"));
    }
}
