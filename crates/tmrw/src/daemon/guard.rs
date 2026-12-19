//! The guardian of a background session's terminal: a small process per worker that holds the
//! master side of its pty, so that the worker outlives the daemon (a restart, `stop
//! --keep-workers`, a crash) and a new daemon adopts it again.
//!
//! The daemon starts `tmrw __pty-guard <socket> <cols> <rows> <cwd> <program>`; the arguments of
//! the program go in `<id>.args`, named by [`ARGS_FILE_VAR`], never on a command line: a
//! `pkill -f <word>` of an agent would kill every session whose ticket holds the word. The
//! guardian listens on the Unix socket first, then starts the program on a new terminal. Each
//! daemon that connects gets one header line, `{"pid":…,"replay":…}`, with the master descriptor
//! attached (`SCM_RIGHTS`), then the output the guardian kept while no daemon was there. When the
//! program ends, the guardian writes `{"exit":…}` to the daemon connected, and to `<id>.exit` for
//! one that comes later, then goes. While no daemon is connected, it reads the terminal itself,
//! so the program never blocks on its output.
//!
//! The guardian is the subreaper of the program's tree: what the program starts and leaves behind
//! (a dev server in the background, a daemonized command) is adopted by the guardian, not by
//! `systemd --user`, and killed when the program ends, however it ends.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, IoSlice, IoSliceMut, Read, Write};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use nix::sys::signal::{Signal, kill};
use nix::sys::socket::{ControlMessage, ControlMessageOwned, MsgFlags, recvmsg, sendmsg};
use nix::sys::wait::{WaitPidFlag, WaitStatus, waitpid};
use nix::unistd::Pid;
use serde_json::{Value, json};

use super::pty;

/// The first argument that makes the binary a guardian.
pub const GUARD_ARG: &str = "__pty-guard";

/// The variable that names the file of the arguments of a worker, which the worker reads once
/// and removes, so that the programs it starts in turn keep their own.
pub const ARGS_FILE_VAR: &str = "TMRW_ARGS_FILE";

/// The arguments of this process, the program first: those of [`ARGS_FILE_VAR`] when the
/// guardian handed them, else the command line.
pub fn args_os() -> Vec<OsString> {
    static HANDED: OnceLock<Option<Vec<String>>> = OnceLock::new();
    let handed = HANDED.get_or_init(|| {
        let path = std::env::var_os(ARGS_FILE_VAR)?;
        let text = std::fs::read_to_string(&path).ok()?;
        let _ = std::fs::remove_file(&path);
        serde_json::from_str(&text).ok()
    });
    let mut line = std::env::args_os();
    match handed {
        Some(args) => line
            .next()
            .into_iter()
            .chain(args.iter().map(OsString::from))
            .collect(),
        None => line.collect(),
    }
}

/// [`args_os`] after the program, as text.
pub fn args() -> Vec<String> {
    args_os()
        .into_iter()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

/// What the guardian keeps of the output while no daemon reads it.
const KEPT: usize = 256 * 1024;

/// How long the daemon waits for a new guardian to listen.
const LISTENING: Duration = Duration::from_secs(5);

/// How often the guardian reaps the processes of the program's tree it adopted and that ended.
const REAPING: Duration = Duration::from_secs(10);

/// Runs the guardian when the binary was started as one; before any runtime or thread.
pub fn run_if_requested() -> Option<u8> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != GUARD_ARG {
        return None;
    }
    let mut args = args.map(|arg| arg.to_string_lossy().into_owned());
    let (Some(socket), Some(cols), Some(rows), Some(cwd), Some(program)) = (
        args.next(),
        args.next(),
        args.next(),
        args.next(),
        args.next(),
    ) else {
        return Some(2);
    };
    let size = (cols.parse().unwrap_or(120), rows.parse().unwrap_or(40));
    let rest: Vec<String> = args.collect();
    let guardian = Guardian {
        socket: PathBuf::from(socket),
    };
    Some(
        match guardian.run(Path::new(&program), &rest, Path::new(&cwd), size) {
            Ok(()) => 0,
            Err(_) => 1,
        },
    )
}

/// Where the guardian of a worker listens, and where it leaves the end of the program.
#[derive(Debug, Clone)]
pub struct Guardian {
    socket: PathBuf,
}

/// A worker the daemon took over from its guardian.
pub struct Adopted {
    pub master: OwnedFd,
    pub pid: u32,
    /// What the program wrote while no daemon read it.
    pub replay: Vec<u8>,
    /// The connection the end of the program comes on.
    pub link: UnixStream,
}

impl Guardian {
    /// The guardian of the worker `id`, whose files live in `dir`.
    pub fn of(dir: &Path, id: &str) -> Self {
        Self {
            socket: dir.join(format!("{id}.sock")),
        }
    }

    fn exit_file(&self) -> PathBuf {
        self.socket.with_extension("exit")
    }

    fn args_file(&self) -> PathBuf {
        self.socket.with_extension("args")
    }

    /// Starts the guardian of `program`, in a process group of its own so that what stops the
    /// daemon does not reach it, and takes the worker over. The guardian process is returned to
    /// be waited for.
    ///
    /// # Errors
    /// The guardian cannot start, or does not listen in time.
    pub fn start(
        &self,
        program: &Path,
        args: &[String],
        cwd: &Path,
        env: &[(String, String)],
        (cols, rows): (u16, u16),
    ) -> io::Result<(Adopted, tokio::process::Child)> {
        if let Some(dir) = self.socket.parent() {
            use std::os::unix::fs::PermissionsExt;
            std::fs::create_dir_all(dir)?;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_file(self.exit_file());
        std::fs::write(self.args_file(), json!(args).to_string())?;
        let mut command = std::process::Command::new(program);
        command
            .arg(GUARD_ARG)
            .arg(&self.socket)
            .arg(cols.to_string())
            .arg(rows.to_string())
            .arg(cwd)
            .arg(program)
            .current_dir(cwd)
            .env_clear()
            .envs(env.iter().map(|(name, value)| (name, value)))
            .env(ARGS_FILE_VAR, self.args_file())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let mut process = tokio::process::Command::from(command).spawn()?;
        let deadline = Instant::now() + LISTENING;
        loop {
            match self.adopt() {
                Ok(adopted) => return Ok((adopted, process)),
                // The program ended before a daemon took it, and its guardian with it: its end
                // tells why, where the socket that is gone would only say « No such file ».
                Err(error) if matches!(process.try_wait(), Ok(Some(_))) => {
                    return Err(self.ended_at_start().unwrap_or(error));
                }
                Err(error) if Instant::now() >= deadline => {
                    let _ = process.start_kill();
                    return Err(error);
                }
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    /// Takes the worker over from a guardian that runs.
    ///
    /// # Errors
    /// No guardian listens, or the exchange failed.
    pub fn adopt(&self) -> io::Result<Adopted> {
        let link = UnixStream::connect(&self.socket)?;
        link.set_read_timeout(Some(LISTENING))?;
        let mut header = [0u8; 256];
        let mut space = nix::cmsg_space!([std::os::fd::RawFd; 1]);
        let (read, master) = {
            let mut slices = [IoSliceMut::new(&mut header)];
            let message = recvmsg::<()>(
                link.as_raw_fd(),
                &mut slices,
                Some(&mut space),
                MsgFlags::MSG_CMSG_CLOEXEC,
            )
            .map_err(io::Error::from)?;
            let master = message
                .cmsgs()
                .map_err(io::Error::from)?
                .find_map(|cmsg| match cmsg {
                    ControlMessageOwned::ScmRights(fds) => fds.first().copied(),
                    _ => None,
                });
            (message.bytes, master)
        };
        let master = master.ok_or_else(|| io::Error::other("the guardian sent no terminal"))?;
        let master = pty::received(master);
        let line = header[..read]
            .split(|byte| *byte == b'\n')
            .next()
            .unwrap_or_default();
        let header: Value = serde_json::from_slice(line).map_err(io::Error::other)?;
        let pid = header["pid"]
            .as_u64()
            .and_then(|pid| u32::try_from(pid).ok());
        let pid = pid.ok_or_else(|| io::Error::other("the guardian sent no pid"))?;
        let kept = header["replay"]
            .as_u64()
            .and_then(|len| usize::try_from(len).ok());
        let mut replay = vec![0u8; kept.unwrap_or(0).min(KEPT)];
        (&link).read_exact(&mut replay)?;
        link.set_read_timeout(None)?;
        Ok(Adopted {
            master,
            pid,
            replay,
            link,
        })
    }

    /// Why a program ended before any daemon took it over: its end and the last lines it wrote.
    fn ended_at_start(&self) -> Option<io::Error> {
        let text = self.end_line()?;
        let output = text
            .lines()
            .find_map(|line| serde_json::from_str::<Value>(line).ok())
            .and_then(|end| end["output"].as_str().map(str::to_owned))
            .unwrap_or_default();
        let mut message = format!("the session ended as it started ({})", exit_cause(&text));
        if !output.is_empty() {
            message.push_str(":\n");
            message.push_str(&output);
        }
        Some(io::Error::other(message))
    }

    /// Whether the program of a guardian that is gone succeeded, when it left its end.
    pub fn ended(&self) -> Option<bool> {
        Some(exit_success(&self.end_line()?))
    }

    /// The end line the guardian left in its file.
    pub fn end_line(&self) -> Option<String> {
        std::fs::read_to_string(self.exit_file()).ok()
    }

    /// Whether the program of a guardian that is gone was killed by a signal: the service that
    /// stopped took it down, it did not fail on its own.
    pub fn killed(&self) -> bool {
        std::fs::read_to_string(self.exit_file()).is_ok_and(|text| exit_killed(&text))
    }

    /// Removes what the guardian left.
    pub fn clean(&self) {
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_file(self.exit_file());
        let _ = std::fs::remove_file(self.args_file());
    }

    fn run(&self, program: &Path, args: &[String], cwd: &Path, size: (u16, u16)) -> io::Result<()> {
        let _ = std::fs::remove_file(&self.socket);
        let listener = UnixListener::bind(&self.socket)?;
        listener.set_nonblocking(true)?;
        let env: Vec<(String, String)> = std::env::vars().collect();
        // The orphans of the program come to the guardian, which stops them with it.
        let _ = nix::sys::prctl::set_child_subreaper(true);
        let (master, mut child) = pty::spawn_blocking(program, args, cwd, &env, size)?;
        let pid = child.id();
        let mut daemon: Option<UnixStream> = None;
        let mut kept: VecDeque<u8> = VecDeque::new();
        let mut hung_up = false;
        let mut buf = vec![0u8; 8192];
        let mut reaped = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                use std::os::unix::process::ExitStatusExt;
                // Before the end is told: the next step must find the ports and the memory free.
                stop_tree();
                let mut end =
                    json!({ "exit": status.code().unwrap_or(-1), "signal": status.signal() });
                // No daemon ever read it: what the program said goes with its end.
                if daemon.is_none() && !hung_up {
                    drain(&master, &mut kept);
                }
                if daemon.is_none() && !kept.is_empty() {
                    end["output"] = json!(plain_tail(kept.make_contiguous()));
                }
                let end = format!("{end}\n");
                let _ = std::fs::write(self.exit_file(), &end);
                if let Some(daemon) = &mut daemon {
                    let _ = daemon.write_all(end.as_bytes());
                }
                let _ = std::fs::remove_file(&self.socket);
                return Ok(());
            }
            let (accept, gone, output) = {
                let mut fds = vec![PollFd::new(listener.as_fd(), PollFlags::POLLIN)];
                if let Some(daemon) = &daemon {
                    fds.push(PollFd::new(daemon.as_fd(), PollFlags::POLLIN));
                }
                let reads = daemon.is_none() && !hung_up;
                if reads {
                    fds.push(PollFd::new(master.as_fd(), PollFlags::POLLIN));
                }
                let _ = poll(&mut fds, PollTimeout::from(250u16));
                let ready = |fd: &PollFd| fd.revents().is_some_and(|events| !events.is_empty());
                (
                    ready(&fds[0]),
                    daemon.is_some() && ready(&fds[1]),
                    reads && fds.last().is_some_and(ready),
                )
            };
            if gone {
                let mut byte = [0u8; 1];
                let still = daemon
                    .as_mut()
                    .is_some_and(|daemon| matches!(daemon.read(&mut byte), Ok(read) if read > 0));
                if !still {
                    daemon = None;
                }
            }
            if output {
                match nix::unistd::read(&master, &mut buf) {
                    Ok(0) | Err(nix::errno::Errno::EIO) => hung_up = true,
                    Ok(read) => {
                        kept.extend(&buf[..read]);
                        let over = kept.len().saturating_sub(KEPT);
                        kept.drain(..over);
                    }
                    Err(_) => {}
                }
            }
            if reaped.elapsed() >= REAPING {
                reap_adopted(pid);
                reaped = Instant::now();
            }
            if accept && let Ok((stream, _)) = listener.accept() {
                stream.set_nonblocking(false)?;
                let replay: Vec<u8> = kept.drain(..).collect();
                if hand_over(&stream, &master, pid, &replay).is_ok() {
                    daemon = Some(stream);
                }
            }
        }
    }
}

/// Reads what the terminal still holds of a program that ended, into what the guardian kept.
fn drain(master: &impl AsFd, kept: &mut VecDeque<u8>) {
    let mut buf = [0u8; 8192];
    loop {
        let mut fds = [PollFd::new(master.as_fd(), PollFlags::POLLIN)];
        if !matches!(poll(&mut fds, PollTimeout::ZERO), Ok(ready) if ready > 0) {
            return;
        }
        match nix::unistd::read(master.as_fd(), &mut buf) {
            Ok(read) if read > 0 => {
                kept.extend(&buf[..read]);
                let over = kept.len().saturating_sub(KEPT);
                kept.drain(..over);
            }
            _ => return,
        }
    }
}

/// The last lines of what a program wrote on its terminal, without the escape sequences.
fn plain_tail(raw: &[u8]) -> String {
    const BYTES: usize = 4096;
    const LINES: usize = 12;
    let text = String::from_utf8_lossy(&raw[raw.len().saturating_sub(BYTES)..]);
    let mut plain = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                while chars.next().is_some_and(|c| !c.is_ascii_alphabetic()) {}
            }
        } else if c == '\n' || !c.is_control() {
            plain.push(c);
        }
    }
    let lines: Vec<&str> = plain
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect();
    lines[lines.len().saturating_sub(LINES)..].join("\n")
}

/// The processes whose parent is this one, with the letter of their state.
fn children() -> Vec<(i32, char)> {
    let me = std::process::id().to_string();
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
            let mut fields = stat.get(stat.rfind(')')? + 2..)?.split(' ');
            let state = fields.next()?.chars().next()?;
            (fields.next()? == me).then_some((pid, state))
        })
        .collect()
}

/// Reaps the processes the guardian adopted from the program's tree and that ended since; never
/// the program, whose end the guardian waits for.
fn reap_adopted(program: u32) {
    for (pid, state) in children() {
        if state == 'Z' && u32::try_from(pid).ok() != Some(program) {
            let _ = waitpid(Pid::from_raw(pid), Some(WaitPidFlag::WNOHANG));
        }
    }
}

/// Kills every process left of the program's tree: as a subreaper, the guardian is the parent of
/// each one whose own parent went, so its children are killed until none is left.
fn stop_tree() {
    for _ in 0..100 {
        let children = children();
        if children.is_empty() {
            return;
        }
        for (pid, _) in children {
            let _ = kill(Pid::from_raw(pid), Signal::SIGKILL);
        }
        std::thread::sleep(Duration::from_millis(20));
        while let Ok(status) = waitpid(None, Some(WaitPidFlag::WNOHANG)) {
            if status == WaitStatus::StillAlive {
                break;
            }
        }
    }
}

/// Sends the header with the terminal attached, then what was kept.
fn hand_over(stream: &UnixStream, master: &OwnedFd, pid: u32, replay: &[u8]) -> io::Result<()> {
    let header = format!("{}\n", json!({ "pid": pid, "replay": replay.len() }));
    let fds = [master.as_raw_fd()];
    sendmsg::<()>(
        stream.as_raw_fd(),
        &[IoSlice::new(header.as_bytes())],
        &[ControlMessage::ScmRights(&fds)],
        MsgFlags::empty(),
        None,
    )
    .map_err(io::Error::from)?;
    let mut stream = stream;
    stream.write_all(replay)
}

/// Whether the end line `{"exit":…}` says a signal ended the program: it has no exit code, or
/// the code of a program that ends itself on SIGTERM, SIGINT or SIGHUP (tmrw exits 143).
pub fn exit_killed(text: &str) -> bool {
    text.lines()
        .find_map(|line| serde_json::from_str::<Value>(line).ok())
        .is_some_and(|end| {
            matches!(end["signal"].as_i64(), Some(1 | 2 | 9 | 15))
                || matches!(end["exit"].as_i64(), Some(-1 | 129 | 130 | 143))
        })
}

/// What the end line `{"exit":…,"signal":…}` says of a failure: the exit code, or the signal
/// that killed the program.
pub fn exit_cause(text: &str) -> String {
    let end = text
        .lines()
        .find_map(|line| serde_json::from_str::<Value>(line).ok());
    match end {
        Some(end) => match (end["signal"].as_i64(), end["exit"].as_i64()) {
            (Some(signal), _) => format!("killed by signal {signal}"),
            (None, Some(-1)) => "killed by a signal".to_owned(),
            (None, Some(code)) => format!("exit code {code}"),
            (None, None) => "no exit code".to_owned(),
        },
        None => "its guardian went without telling its end".to_owned(),
    }
}

/// Whether the end line `{"exit":…}` says the program succeeded.
pub fn exit_success(text: &str) -> bool {
    text.lines()
        .find_map(|line| serde_json::from_str::<Value>(line).ok())
        .is_some_and(|end| end["exit"] == 0)
}

/// Waits for the end line the guardian tells on `link`, else the one it left in the file; empty
/// when it went without a word (killed), which is a failure.
pub async fn wait_end(link: UnixStream, guardian: Guardian) -> String {
    use tokio::io::AsyncBufReadExt;
    let mut line = String::new();
    if link.set_nonblocking(true).is_ok()
        && let Ok(link) = tokio::net::UnixStream::from_std(link)
    {
        let _ = tokio::io::BufReader::new(link).read_line(&mut line).await;
    }
    if line.trim().is_empty() {
        return guardian.end_line().unwrap_or_default();
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_program_said_before_it_died_is_kept_plain() {
        let raw = b"\x1b[1m\x1b[31merror:\x1b[0m the argument '--resume' cannot be used with '--continue'\r\n\r\nUsage: tmrw\r\n";
        assert_eq!(
            plain_tail(raw),
            "error: the argument '--resume' cannot be used with '--continue'\nUsage: tmrw"
        );
    }

    #[test]
    fn an_end_without_exit_code_was_a_signal() {
        assert!(exit_killed("{\"exit\":-1}\n"));
        assert!(exit_killed("{\"exit\":143,\"signal\":null}\n"));
        assert!(exit_killed("{\"exit\":null,\"signal\":15}\n"));
        assert!(!exit_killed("{\"exit\":1}\n"));
        assert!(!exit_killed("{\"exit\":0}\n"));
        assert!(exit_success("{\"exit\":0}\n"));
    }

    #[test]
    fn a_failure_tells_its_signal_or_its_code() {
        assert_eq!(
            exit_cause("{\"exit\":-1,\"signal\":15}\n"),
            "killed by signal 15"
        );
        assert_eq!(exit_cause("{\"exit\":2,\"signal\":null}\n"), "exit code 2");
    }
}
