//! oui exits once its terminal hangs up, though no SIGHUP reaches it.
#![cfg(unix)]

use std::ffi::CString;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::process::{self, Child, Command, ExitStatus, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::{open, Mode, OFlags};
use rustix::io::{fcntl_setfd, FdFlags};
use rustix::pty::{grantpt, openpt, ptsname, unlockpt, OpenptFlags};
use rustix::termios::{tcsetwinsize, Winsize};

const PATIENCE: Duration = Duration::from_secs(5);
/// Time on its screen that puts oui in its event loop: frames redraw every
/// 100 ms, so its output never goes quiet.
const SETTLE: Duration = Duration::from_millis(300);
const ALT_SCREEN: &[u8] = b"\x1b[?1049h";

/// A child spawned before another test's master is close-on-exec holds it
/// open, and that test's terminal then never hangs up.
static SERIAL: Mutex<()> = Mutex::new(());

#[test]
fn a_typing_test_exits_once_its_terminal_closes() {
    assert_exits("typing-closed", &[], |_| ());
}

#[test]
fn results_exit_once_their_terminal_closes() {
    assert_exits("results", &["results"], |_| {});
}

#[test]
fn a_reading_exits_once_its_terminal_closes() {
    assert_exits("read-closed", &["read"], |_| ());
}

#[cfg(any(
    target_os = "macos",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly",
))]
mod revoked {
    use std::ffi::{c_char, c_int};
    use std::io;

    use super::{assert_exits, Oui};

    extern "C" {
        fn revoke(path: *const c_char) -> c_int;
    }

    /// What closing a tmux pane does once its shell, the session leader,
    /// exits.
    fn revoke_tty(oui: &Oui) {
        let revoked = unsafe { revoke(oui.tty.as_ptr()) };
        assert_eq!(revoked, 0, "{}", io::Error::last_os_error());
    }

    #[test]
    fn a_typing_test_exits_once_its_terminal_is_revoked() {
        assert_exits("typing-revoked", &[], revoke_tty);
    }

    #[test]
    fn results_exit_once_their_terminal_is_revoked() {
        assert_exits("results-revoked", &["results"], revoke_tty);
    }

    #[test]
    fn a_reading_exits_once_its_terminal_is_revoked() {
        assert_exits("read-revoked", &["read"], revoke_tty);
    }
}

/// Runs oui with `args` until it idles, hangs its terminal up with
/// `hang_up` and then by closing the master, and expects it to exit.
fn assert_exits(name: &str, args: &[&str], hang_up: fn(&Oui)) {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let mut oui = Oui::spawn(name, args);
    oui.settle();
    hang_up(&oui);
    oui.master = None;
    let status = oui.wait();
    assert!(status.is_some_and(|s| !s.success()), "{status:?}");
}

/// A recorded test, for `oui results` to list.
const RECORD: &str = r#"{"v":1,"at":"2026-12-22T10:00:00+01:00",
"source":"english","mode":"words","layout":"qwerty","completed":true,
"elapsed_ms":100,"wpm":120.0,"raw_wpm":120.0,"accuracy":1.0,
"words":["ab"],"typed":["ab"],
"keys":[[0,"a","a",null,false],[100,"b","b","a",true]]}"#;

/// oui on a pty of its own; killed when dropped, so no failing test leaves
/// it spinning.
struct Oui {
    child: Child,
    master: Option<OwnedFd>,
    tty: CString,
    _home: TempDir,
}

impl Oui {
    fn spawn(name: &str, args: &[&str]) -> Self {
        let home = TempDir::new(name);
        fs::create_dir_all(home.0.join(".oui")).unwrap();
        fs::write(home.0.join(".oui/history.jsonl"), RECORD.replace('\n', ""))
            .unwrap();
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        fcntl_setfd(&master, FdFlags::CLOEXEC).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let tty = ptsname(&master, Vec::new()).unwrap();
        let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
        let slave = open(tty.as_c_str(), flags, Mode::empty()).unwrap();
        let size =
            Winsize { ws_row: 24, ws_col: 80, ws_xpixel: 0, ws_ypixel: 0 };
        tcsetwinsize(&slave, size).unwrap();
        let stdio = || Stdio::from(slave.try_clone().unwrap());
        let child = Command::new(env!("CARGO_BIN_EXE_oui"))
            .args(args)
            .env("HOME", &home.0)
            .env("OUI_HOME", home.0.join(".oui"))
            .env("TERM", "xterm-256color")
            .env_remove("OUI_THEME")
            .stdin(stdio())
            .stdout(stdio())
            .stderr(stdio())
            .spawn()
            .unwrap();
        Oui { child, master: Some(master), tty, _home: home }
    }

    /// Reads what oui draws, which it waits on, until it has been on its
    /// screen for `SETTLE`.
    fn settle(&mut self) {
        let master = self.master.as_ref().unwrap();
        let tick = Timespec { tv_sec: 0, tv_nsec: 10_000_000 };
        let (start, mut seen, mut buf) = (Instant::now(), vec![], [0; 4096]);
        let mut drawn: Option<Instant> = None;
        loop {
            if drawn.is_none() && contains(&seen, ALT_SCREEN) {
                drawn = Some(Instant::now());
            }
            if drawn.is_some_and(|at| at.elapsed() >= SETTLE) {
                return;
            }
            let out = || String::from_utf8_lossy(&seen).into_owned();
            assert!(start.elapsed() < PATIENCE, "never drew: {:?}", out());
            let mut fds = [PollFd::new(master, PollFlags::IN)];
            if poll(&mut fds, Some(&tick)).unwrap() == 0 {
                continue;
            }
            match rustix::io::read(master, &mut buf) {
                Ok(n) if n > 0 => seen.extend_from_slice(&buf[..n]),
                _ => panic!("{:?}: {:?}", self.child.try_wait(), out()),
            }
        }
    }

    fn wait(&mut self) -> Option<ExitStatus> {
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status);
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for Oui {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = env::temp_dir()
            .join(format!("oui-hangup-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
