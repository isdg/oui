//! Exiting once the terminal hangs up. crossterm 0.29 reads a hung-up tty
//! in an endless loop inside `event::poll`, so the event loop never gets
//! to see the hangup: a thread watches for it instead.

use std::io;

/// Watches the terminal crossterm reads keys from, stdin or else
/// `/dev/tty`, and exits oui as SIGHUP would once it hangs up.
#[cfg(unix)]
pub fn watch() -> io::Result<()> {
    use std::fs::File;
    use std::io::IsTerminal;
    use std::os::fd::{AsFd, OwnedFd};
    use std::time::Duration;
    use std::{process, thread};

    const EVERY: Duration = Duration::from_millis(250);
    /// What a shell reports for a process SIGHUP killed: 128 + SIGHUP.
    const HANGUP: i32 = 129;

    let stdin = io::stdin();
    let tty: OwnedFd = match stdin.is_terminal() {
        true => stdin.as_fd().try_clone_to_owned()?,
        false => File::open("/dev/tty")?.into(),
    };
    thread::Builder::new().name("hangup".into()).spawn(move || loop {
        thread::sleep(EVERY);
        if hung_up(&tty) {
            process::exit(HANGUP);
        }
    })?;
    Ok(())
}

#[cfg(not(unix))]
pub fn watch() -> io::Result<()> {
    Ok(())
}

/// Whether `tty` is gone: its master closed, or the tty revoked.
#[cfg(unix)]
fn hung_up(tty: &std::os::fd::OwnedFd) -> bool {
    use rustix::event::{poll, PollFd, PollFlags, Timespec};

    let mut fds = [PollFd::new(tty, PollFlags::IN)];
    let now = Timespec { tv_sec: 0, tv_nsec: 0 };
    let gone = PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL;
    poll(&mut fds, Some(&now)).is_ok() && fds[0].revents().intersects(gone)
}
