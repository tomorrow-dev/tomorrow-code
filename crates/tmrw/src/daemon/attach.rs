//! `tmrw attach`: the terminal of a background session on the person's own. The daemon replays
//! the screen so far and the connection then carries bytes both ways, untouched. Ctrl+Z
//! detaches and leaves the session running; so does the end of the client's input, never passed
//! on to the session as a key.

use std::io::Write;

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::jobs::short;
use super::pty::{RawMode, terminal_size};
use super::sessions::TargetArgs;
use super::{CallError, DaemonPaths};

/// Ctrl+Z, the key that detaches.
const DETACH: u8 = 0x1a;
/// The end of file of a terminal in raw mode: what `script` and other relays write when their own
/// input ends. Passed on, it would answer the session's screen (Ctrl+D quits the trust screen).
const EOF: u8 = 0x04;

/// What of `typed` goes to the session, and whether the client detaches after it: everything up
/// to Ctrl+Z or the end of file, which stay with the client.
fn forwarded(typed: &[u8]) -> (&[u8], bool) {
    match typed.iter().position(|byte| matches!(*byte, DETACH | EOF)) {
        Some(end) => (&typed[..end], true),
        None => (typed, false),
    }
}

/// Opens the frame that tells the daemon the new size of the terminal: `ESC ] 7502 ; cols x rows BEL`.
pub(super) const RESIZE_PREFIX: &[u8] = b"\x1b]7502;";

/// Attaches to a session; returns the exit code.
pub async fn run(
    paths: &DaemonPaths,
    args: TargetArgs,
    out: &mut impl Write,
    err: &mut impl Write,
) -> i32 {
    if !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        let _ = writeln!(err, "Error: attach needs a terminal.");
        return 1;
    }
    let mut client = match paths.connect().await {
        Ok(client) => client,
        Err(CallError::NotRunning) => {
            let _ = writeln!(err, "No daemon running, so no background session.");
            return 1;
        }
        Err(error) => {
            let _ = writeln!(err, "{error}");
            return 1;
        }
    };
    let (cols, rows) = terminal_size().unwrap_or((120, 40));
    let params = json!({ "target": args.target, "cols": cols, "rows": rows });
    let answer = match client.call(super::protocol::JOB_ATTACH, params).await {
        Ok(answer) => answer,
        Err(error) => {
            let _ = writeln!(err, "{error}");
            return 1;
        }
    };
    let card = &answer["card"];
    let id = card["id"].as_str().unwrap_or_default().to_owned();
    if std::env::var("TMRW_JOB_ID").is_ok_and(|own| own == id) {
        let _ = writeln!(
            err,
            "Error: a session cannot be opened from its own commands."
        );
        return 1;
    }
    if card["state"] == "starting" {
        let _ = writeln!(
            err,
            "Session is starting, showing its transcript until then"
        );
    }
    let _ = writeln!(
        err,
        "Attached to {} ({}){}. Ctrl+Z or Ctrl+D to detach.",
        short(&id),
        card["name"].as_str().unwrap_or_default(),
        paths
            .host()
            .map_or_else(String::new, |host| format!(" on {host}"))
    );
    let (mut read, mut write) = client.into_stream();
    let raw = RawMode::enter();
    let mut stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut winch =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::window_change()).ok();
    let (mut typed, mut shown) = (vec![0u8; 1024], vec![0u8; 8192]);
    let detached = loop {
        tokio::select! {
            output = read.read(&mut shown) => match output {
                Ok(0) | Err(_) => break false,
                Ok(count) => {
                    if stdout.write_all(&shown[..count]).await.is_err() || stdout.flush().await.is_err() {
                        break false;
                    }
                }
            },
            Some(()) = async {
                match winch.as_mut() {
                    Some(signal) => signal.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                let (cols, rows) = terminal_size().unwrap_or((120, 40));
                let frame = format!("\x1b]7502;{cols}x{rows}\x07");
                if write.write_all(frame.as_bytes()).await.is_err() {
                    break false;
                }
            },
            input = stdin.read(&mut typed) => match input {
                Ok(0) | Err(_) => break true,
                Ok(count) => {
                    let (keep, detach) = forwarded(&typed[..count]);
                    if !keep.is_empty() && write.write_all(keep).await.is_err() {
                        break false;
                    }
                    if detach {
                        break true;
                    }
                }
            },
        }
    };
    drop(raw);
    let short = short(&id);
    let _ = if detached {
        writeln!(
            out,
            "\nDetached. The session keeps running: tmrw attach {short}"
        )
    } else {
        writeln!(
            out,
            "\nSession {short} has exited. `tmrw respawn {short}` restarts it (the conversation is saved)."
        )
    };
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_the_input_detaches_and_never_reaches_the_session() {
        assert_eq!(forwarded(b"yes\r"), (&b"yes\r"[..], false));
        // `script` with its input closed writes the terminal's end of file.
        assert_eq!(forwarded(&[EOF]), (&b""[..], true));
        assert_eq!(forwarded(b"ab\x04\x1b"), (&b"ab"[..], true));
        assert_eq!(forwarded(b"\x1a"), (&b""[..], true));
    }
}
