//! The calls to Windows that running programs and tests needs.
use tovi_link::fd::{OwnedFd, RawFd};
use std::cell::RefCell;
use std::ffi::c_void;
use std::io::{self, ErrorKind, Write};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

type Handle = *mut c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreatePipe(read: *mut Handle, write: *mut Handle, sec: *const c_void, size: u32) -> i32;
    fn PeekNamedPipe(h: Handle, buf: *mut u8, len: u32, read: *mut u32, there: *mut u32, left: *mut u32) -> i32;
    fn ReadFile(h: Handle, buf: *mut u8, len: u32, read: *mut u32, overlapped: *mut c_void) -> i32;
    fn WaitForMultipleObjects(n: u32, all: *const Handle, every: i32, ms: u32) -> u32;
    fn SetConsoleCtrlHandler(f: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
}

/// As much as `Running::drain` takes at once, so that nothing is left behind when a test has ended.
const PIPE: u32 = 1 << 20;
const BROKEN_PIPE: i32 = 109;

pub fn new_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let (mut r, mut w) = (null_mut(), null_mut());
    // SAFETY: both places can be written, and what the call gives belongs to us alone.
    unsafe {
        if CreatePipe(&mut r, &mut w, null(), PIPE) == 0 { return Err(io::Error::last_os_error()) }
        Ok((OwnedFd(OwnedHandle::from_raw_handle(r)), OwnedFd(OwnedHandle::from_raw_handle(w))))
    }
}
/// How many bytes can be read from a pipe at once.
fn waiting(fd: RawFd) -> io::Result<u32> {
    let mut n = 0;
    // SAFETY: a handle that is no pipe, or closed, gives an error.
    if unsafe { PeekNamedPipe(fd as isize as Handle, null_mut(), 0, null_mut(), &mut n, null_mut()) } == 0 { return Err(io::Error::last_os_error()) }
    Ok(n)
}
/// Never waits: `WouldBlock` if there is nothing.
pub fn read_fd(fd: RawFd, buf: &mut [u8]) -> io::Result<usize> {
    let there = match waiting(fd) {
        Ok(0) => return Err(ErrorKind::WouldBlock.into()),
        Ok(n) => n,
        Err(e) if e.raw_os_error() == Some(BROKEN_PIPE) => return Ok(0),
        Err(e) => return Err(e),
    };
    let mut n = 0;
    // SAFETY: the buffer has room for what is asked for.
    if unsafe { ReadFile(fd as isize as Handle, buf.as_mut_ptr(), there.min(buf.len() as u32), &mut n, null_mut()) } == 0 { return Err(io::Error::last_os_error()) }
    Ok(n as usize)
}
/// To our own stdout (1) or stderr (2). The library knows how a console wants its text.
pub fn write_fd(fd: RawFd, buf: &[u8]) -> io::Result<usize> {
    if fd == 2 { return io::stderr().write(buf) }
    let mut out = io::stdout().lock();
    let n = out.write(buf)?;
    out.flush()?;
    Ok(n)
}
pub fn set_nonblocking(_: &OwnedFd) {}
/// See `tovi_link::took`.
pub fn limit_children(_: u64) {}
pub fn kill(pid: i32) { tovi_link::kill(pid) }
pub fn add_kid(_: i32) {}
pub fn remove_kid(_: i32) {}

/// When somebody presses Ctrl+C.
static PROGRAM_DECIDES: AtomicBool = AtomicBool::new(false);
unsafe extern "system" fn pressed(kind: u32) -> i32 {
    // The program gets the key too. We go on to give back how it ended.
    if kind < 2 && PROGRAM_DECIDES.load(Relaxed) { return 1 }
    tovi_link::clean();
    0
}
pub fn kill_kids_on_signal() {
    // SAFETY: the function stays for good.
    unsafe { SetConsoleCtrlHandler(Some(pressed), 1) };
}
pub fn leave_keys_to_program() { PROGRAM_DECIDES.store(true, Relaxed) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event { Readable(RawFd), Exited(i32) }

/// Pipes cannot be waited for together with processes, so they are looked at again and again.
#[derive(Default)]
pub struct Queue { pipes: RefCell<Vec<RawFd>>, kids: RefCell<Vec<i32>> }
impl Queue {
    pub fn new() -> io::Result<Queue> { Ok(Queue::default()) }
    pub fn watch_read(&self, fd: RawFd) -> io::Result<()> {
        let mut all = self.pipes.borrow_mut();
        if !all.contains(&fd) { all.push(fd); }
        Ok(())
    }
    /// Before `fd` is closed. The next thing that Windows opens can have the same number, and looking at that could wait: for the
    /// next command, if it is the pipe of the background process.
    pub fn forget(&self, fd: RawFd) { self.pipes.borrow_mut().retain(|&p| p != fd) }
    pub fn watch_exit(&self, pid: i32) -> bool { self.kids.borrow_mut().push(pid); true }
    pub fn wait(&self, limit: Option<Duration>) -> Vec<Event> {
        let end = limit.and_then(|d| Instant::now().checked_add(d));
        loop {
            let mut events = vec![];
            self.pipes.borrow_mut().retain(|&fd| match waiting(fd) {
                Ok(n) => { if n > 0 { events.push(Event::Readable(fd)); } true }
                Err(_) => { events.push(Event::Readable(fd)); false }
            });
            let left = end.map_or(Duration::MAX, |e| e.saturating_duration_since(Instant::now()));
            let ms = if events.is_empty() { left.as_micros().div_ceil(1000).min(5) as u32 } else { 0 };
            let mut kids = self.kids.borrow_mut();
            // Never more than there are tests at a time, and those are at most 32.
            let handles: Vec<Handle> = kids.iter().take(64).filter_map(|&p| tovi_link::process(p)).map(|h| h as Handle).collect();
            if handles.is_empty() {
                std::thread::sleep(Duration::from_millis(ms as u64));
            } else {
                // SAFETY: these handles are open until `tovi_link::wait`, which only our caller calls.
                unsafe {
                    WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, ms);
                    kids.retain(|&p| {
                        let ended = tovi_link::process(p).is_none_or(|h| WaitForMultipleObjects(1, &(h as Handle), 0, 0) == 0);
                        if ended { events.push(Event::Exited(p)); }
                        !ended
                    });
                }
            }
            if !events.is_empty() || left.is_zero() { return events }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tovi_link::fd::AsRawFd;

    #[test]
    fn pipes() {
        let q = Queue::new().unwrap();
        let (r, w) = new_pipe().unwrap();
        q.watch_read(r.as_raw_fd()).unwrap();
        assert!(q.wait(Some(Duration::from_millis(20))).is_empty());
        let mut b = [0; 8];
        assert_eq!(read_fd(r.as_raw_fd(), &mut b).unwrap_err().kind(), ErrorKind::WouldBlock);
        let mut file = std::fs::File::from(w.0);
        file.write_all(b"abc").unwrap();
        assert_eq!(q.wait(None), [Event::Readable(r.as_raw_fd())]);
        assert_eq!((read_fd(r.as_raw_fd(), &mut b).unwrap(), &b[..3]), (3, &b"abc"[..]));
        q.forget(r.as_raw_fd());
        assert!(q.wait(Some(Duration::ZERO)).is_empty());
        q.watch_read(r.as_raw_fd()).unwrap();
        drop(file);
        assert_eq!(q.wait(None), [Event::Readable(r.as_raw_fd())]);
        assert_eq!(read_fd(r.as_raw_fd(), &mut b).unwrap(), 0);
        assert!(q.wait(Some(Duration::ZERO)).is_empty());
    }
}
