//! The few macOS calls `std` does not offer, declared by hand.
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::io;
use std::mem::{size_of, zeroed};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

#[repr(C)]
#[derive(Clone, Copy)]
struct Kevent { ident: usize, filter: i16, flags: u16, fflags: u32, data: isize, udata: *mut c_void }
#[repr(C)]
struct Timespec { sec: i64, nsec: i64 }
#[repr(C)]
struct IoVec { base: *mut c_void, len: usize }
#[repr(C)]
struct MsgHdr {
    name: *mut c_void, namelen: c_uint, iov: *mut IoVec, iovlen: c_int,
    control: *mut c_void, controllen: c_uint, flags: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CmsgHdr { len: c_uint, level: c_int, kind: c_int }
#[repr(C)]
struct PollFd { fd: c_int, events: i16, revents: i16 }
#[repr(C)]
struct RLimit { cur: u64, max: u64 }

unsafe extern "C" {
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn kqueue() -> c_int;
    /// 1: a pid. 4: that has ended. 0x20: and stays to be waited for.
    fn waitid(idtype: c_int, id: c_uint, info: *mut c_void, options: c_int) -> c_int;
    fn kevent(kq: c_int, ch: *const Kevent, nch: c_int, ev: *mut Kevent, nev: c_int, t: *const Timespec) -> c_int;
    fn sendmsg(s: c_int, m: *const MsgHdr, flags: c_int) -> isize;
    fn recvmsg(s: c_int, m: *mut MsgHdr, flags: c_int) -> isize;
    fn poll(p: *mut PollFd, n: c_uint, ms: c_int) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn read(fd: c_int, p: *mut c_void, n: usize) -> isize;
    fn write(fd: c_int, p: *const c_void, n: usize) -> isize;
    fn pipe(fds: *mut c_int) -> c_int;
    fn dup2(a: c_int, b: c_int) -> c_int;
    fn getpeereid(s: c_int, uid: *mut c_uint, gid: *mut c_uint) -> c_int;
    fn getsockopt(s: c_int, level: c_int, name: c_int, val: *mut c_void, len: *mut c_uint) -> c_int;
    fn geteuid() -> c_uint;
    fn confstr(name: c_int, buf: *mut c_char, len: usize) -> usize;
    fn setsid() -> c_int;
    fn umask(mask: u16) -> u16;
    fn signal(sig: c_int, handler: usize) -> usize;
    fn raise(sig: c_int) -> c_int;
    #[link_name = "kill"]
    fn c_kill(pid: c_int, sig: c_int) -> c_int;
    #[link_name = "alarm"]
    fn c_alarm(secs: c_uint) -> c_uint;
    fn setitimer(which: c_int, new: *const [i64; 4], old: *mut c_void) -> c_int;
    #[link_name = "fchdir"]
    fn c_fchdir(fd: c_int) -> c_int;
    fn getrlimit(what: c_int, r: *mut RLimit) -> c_int;
    fn setrlimit(what: c_int, r: *const RLimit) -> c_int;
    fn pthread_atfork(pre: *const c_void, parent: *const c_void, child: Option<extern "C" fn()>) -> c_int;
    static _mh_execute_header: u8;
}

const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const F_GETPATH: c_int = 50;
const O_NONBLOCK: c_int = 4;
const SOL_SOCKET: c_int = 0xffff;
const SCM_RIGHTS: c_int = 1;
pub const SIGHUP: i32 = 1;
pub const SIGINT: i32 = 2;
pub const SIGKILL: i32 = 9;
pub const SIGQUIT: i32 = 3;
pub const SIGALRM: i32 = 14;
pub const SIGTERM: i32 = 15;
pub const SIGCHLD: i32 = 20;
pub const SIGXFSZ: i32 = 25;
const SIG_DFL: usize = 0;
const SIG_IGN: usize = 1;

fn check(r: c_int) -> io::Result<c_int> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
}

// SAFETY: these calls take only scalar arguments. Signal dispositions below are the Darwin constants.
pub fn euid() -> u32 { unsafe { geteuid() } }
pub fn kill(pid: i32) { if pid > 0 { unsafe { c_kill(pid, SIGKILL); } } }
/// Kill this process with SIGALRM after `secs`; 0 cancels.
pub fn alarm(secs: u32) { unsafe { c_alarm(secs); } }
/// The same in microseconds.
pub fn alarm_micros(n: u64) {
    // SAFETY: two times of seconds and microseconds, which are read: how often again, and when.
    unsafe { setitimer(0, &[0, 0, (n / 1_000_000) as i64, (n % 1_000_000) as i64], null_mut()); }
}
pub fn fchdir(fd: RawFd) -> io::Result<()> { check(unsafe { c_fchdir(fd) }).map(drop) }
pub fn new_session() { unsafe { setsid(); } }
/// Called while the client is single-threaded, before any files are created.
pub fn current_umask() -> u16 {
    // SAFETY: umask takes only permission bits. Restore before any other work.
    unsafe {
        let old = umask(0o777);
        umask(old);
        old
    }
}
pub fn ignore_signal(sig: i32) { unsafe { signal(sig, SIG_IGN); } }
pub fn default_signal(sig: i32) { unsafe { signal(sig, SIG_DFL); } }

// ------------------------------------------------------ descriptors

pub fn set_nonblocking(fd: &OwnedFd) {
    let fd = fd.as_raw_fd();
    // SAFETY: both operations take integer flags, and the borrowed descriptor remains open.
    unsafe { fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK); }
}
/// # Safety
/// Transfer a valid, newly acquired descriptor with no other owner.
unsafe fn own(fd: RawFd) -> OwnedFd {
    // SAFETY: the caller transfers the sole responsibility for closing fd.
    unsafe { OwnedFd::from_raw_fd(fd) }
}

/// Microseconds after which a program forked from now on ends with SIGALRM, 0 for never. So the
/// limit is the same if we are busy just then, or were killed.
pub fn limit_children(micros: u64) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: the callback has static lifetime and uses only an atomic load and setitimer(2) after fork.
    ONCE.call_once(|| unsafe { pthread_atfork(null(), null(), Some(in_child)); });
    CHILD_ALARM.store(micros, Relaxed);
}
static CHILD_ALARM: AtomicU64 = AtomicU64::new(0);
extern "C" fn in_child() { alarm_micros(CHILD_ALARM.load(Relaxed)); }

/// Wait until `pid` has ended, and leave it to be waited for.
pub fn wait_for_end(pid: i32) -> bool {
    let mut info = [0u64; 16];
    loop {
        // SAFETY: `info` has room for the 128 bytes or less of a siginfo_t.
        if unsafe { waitid(1, pid as c_uint, info.as_mut_ptr().cast(), 4 | 0x20) } == 0 { return true }
        if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted { return false }
    }
}

pub fn read_fd(fd: RawFd, buf: &mut [u8]) -> io::Result<usize> {
    // SAFETY: buf is exclusively writable for the supplied length during the call.
    let n = unsafe { read(fd, buf.as_mut_ptr().cast(), buf.len()) };
    if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n as usize) }
}
pub fn write_fd(fd: RawFd, buf: &[u8]) -> io::Result<usize> {
    // SAFETY: write only reads the live slice and does not retain it.
    let n = unsafe { write(fd, buf.as_ptr().cast(), buf.len()) };
    if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n as usize) }
}
/// (read end, write end)
pub fn new_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut p = [0; 2];
    // SAFETY: pipe writes two integers. Only success transfers two distinct new descriptors.
    check(unsafe { pipe(p.as_mut_ptr()) })?;
    Ok(unsafe { (own(p[0]), own(p[1])) })
}
/// Wait until `fd` is readable or closed. False on timeout.
pub fn wait_readable(fd: RawFd, limit: Duration) -> bool {
    let mut p = PollFd { fd, events: 1, revents: 0 };
    // SAFETY: p is one writable pollfd and no pointer escapes.
    unsafe { poll(&mut p, 1, limit.as_millis() as c_int) > 0 }
}
// SAFETY: the caller reserves the destination descriptor for redirection.
pub fn redirect(from: RawFd, to: RawFd) { unsafe { dup2(from, to); } }
/// Close everything inherited except stdin, stdout and stderr.
pub fn close_inherited() {
    let open: Vec<RawFd> = std::fs::read_dir("/dev/fd").into_iter().flatten().flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
    // SAFETY: startup only, before creating owners of inherited descriptors.
    for fd in open { if fd > 2 { unsafe { close(fd); } } }
}
pub fn raise_fd_limit() {
    // SAFETY: r has the Darwin rlimit layout and is read only on success.
    unsafe {
        let mut r = RLimit { cur: 0, max: 0 };
        if getrlimit(8, &mut r) == 0 && r.cur < 4096 {
            r.cur = r.max.min(4096);
            setrlimit(8, &r);
        }
    }
}
pub fn fd_path(fd: RawFd) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut b = [0u8; 1025];
    // SAFETY: F_GETPATH writes at most MAXPATHLEN (1024) bytes.
    if unsafe { fcntl(fd, F_GETPATH, b.as_mut_ptr()) } < 0 { return None; }
    let n = b.iter().position(|&c| c == 0)?;
    Some(Path::new(std::ffi::OsStr::from_bytes(&b[..n])).to_path_buf())
}

// ------------------------------------------------------ sockets

/// True when the other end of the socket belongs to this user.
pub fn peer_is_us(s: RawFd) -> bool {
    let (mut u, mut g) = (0, 0);
    // SAFETY: both outputs point to writable Darwin uid_t and gid_t values.
    unsafe { getpeereid(s, &mut u, &mut g) == 0 && u == geteuid() }
}
pub fn peer_pid(s: RawFd) -> Option<i32> {
    let (mut pid, mut len) = (0i32, 4);
    // SAFETY: len is the size of the writable pid_t output.
    let ok = unsafe { getsockopt(s, 0, 2, (&raw mut pid).cast(), &mut len) } == 0;
    (ok && pid > 0).then_some(pid)
}

const MAX_FDS: usize = 8;
#[repr(C, align(8))]
struct Control { hdr: CmsgHdr, fds: [RawFd; MAX_FDS] }

/// Send `data`, attaching `fds` to its first byte.
pub fn send_with_fds(s: RawFd, data: &[u8], fds: &[RawFd]) -> io::Result<()> {
    assert!(fds.len() <= MAX_FDS && !data.is_empty());
    let len = size_of::<CmsgHdr>() + 4 * fds.len();
    let mut c = Control { hdr: CmsgHdr { len: len as u32, level: SOL_SOCKET, kind: SCM_RIGHTS }, fds: [-1; MAX_FDS] };
    c.fds[..fds.len()].copy_from_slice(fds);
    let mut iov = IoVec { base: data.as_ptr() as *mut c_void, len: data.len() };
    let m = MsgHdr {
        name: null_mut(), namelen: 0, iov: &mut iov, iovlen: 1,
        control: (&raw mut c).cast(), controllen: len as u32, flags: 0,
    };
    let mut sent = loop {
        // SAFETY: the bounded control buffer, iovec and payload live through this synchronous send.
        let n = unsafe { sendmsg(s, &m, 0) };
        if n >= 0 { break n as usize; }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted { return Err(e); }
    };
    while sent < data.len() {
        match write_fd(s, &data[sent..]) {
            Ok(n) => sent += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Receive bytes and any attached descriptors. Ok(0) is end of file.
pub fn recv_with_fds(s: RawFd, buf: &mut [u8], fds: &mut Vec<OwnedFd>) -> io::Result<usize> {
    // SAFETY: Control contains only integer fields, for which zero is valid.
    let mut c: Control = unsafe { zeroed() };
    let mut iov = IoVec { base: buf.as_mut_ptr().cast(), len: buf.len() };
    let mut m = MsgHdr {
        name: null_mut(), namelen: 0, iov: &mut iov, iovlen: 1,
        control: (&raw mut c).cast(), controllen: size_of::<Control>() as u32, flags: 0,
    };
    // SAFETY: the message points to live, writable buffers of the lengths provided.
    let n = unsafe { recvmsg(s, &mut m, 0) };
    if n < 0 { return Err(io::Error::last_os_error()); }
    let head = size_of::<CmsgHdr>();
    if m.controllen as usize >= head && c.hdr.level == SOL_SOCKET && c.hdr.kind == SCM_RIGHTS {
        let count = ((c.hdr.len as usize).min(size_of::<Control>()).saturating_sub(head)) / 4;
        // SAFETY: each SCM_RIGHTS entry is a fresh descriptor installed by the
        // kernel for us. Consume each once, never the unused control padding.
        fds.extend(c.fds[..count].iter().map(|&f| unsafe { own(f) }));
    }
    Ok(n as usize)
}

// ------------------------------------------------------ events

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event { Readable(RawFd), Writable(RawFd), Exited(i32), Signal(i32) }

const EVFILT_READ: i16 = -1;
const EVFILT_WRITE: i16 = -2;
const EVFILT_PROC: i16 = -5;
const EVFILT_SIGNAL: i16 = -6;
const EV_ADD: u16 = 1;
const EV_ONESHOT: u16 = 0x10;
const NOTE_EXIT: u32 = 0x8000_0000;

pub struct Queue(OwnedFd);
impl Queue {
    pub fn new() -> io::Result<Queue> {
        // SAFETY: a successful kqueue creates a new descriptor owned only by this queue.
        unsafe { Ok(Queue(own(check(kqueue())?))) }
    }
    fn add(&self, ident: usize, filter: i16, flags: u16, fflags: u32) -> io::Result<()> {
        let k = Kevent { ident, filter, flags, fflags, data: 0, udata: null_mut() };
        // SAFETY: one live change, no event output and no timeout.
        check(unsafe { kevent(self.0.as_raw_fd(), &k, 1, null_mut(), 0, null()) }).map(drop)
    }
    /// Reported again for as long as data or end of file is pending.
    pub fn watch_read(&self, fd: RawFd) -> io::Result<()> { self.add(fd as usize, EVFILT_READ, EV_ADD, 0) }
    /// Reported once.
    pub fn watch_write(&self, fd: RawFd) -> io::Result<()> { self.add(fd as usize, EVFILT_WRITE, EV_ADD | EV_ONESHOT, 0) }
    /// Before `fd` is closed. The system does this by itself.
    pub fn forget(&self, _: RawFd) {}
    /// False when the process has already ended, so no event will come.
    pub fn watch_exit(&self, pid: i32) -> bool { self.add(pid as usize, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT).is_ok() }
    pub fn watch_signal(&self, sig: i32) {
        ignore_signal(sig);
        let _ = self.add(sig as usize, EVFILT_SIGNAL, EV_ADD, 0);
    }
    pub fn wait(&self, limit: Option<Duration>) -> Vec<Event> {
        let mut out = [Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: null_mut() }; 64];
        let t = limit.map(|d| Timespec { sec: d.as_secs().min(1 << 30) as i64, nsec: d.subsec_nanos() as i64 });
        let t = t.as_ref().map_or(null(), |t| t as *const Timespec);
        // SAFETY: out holds 64 events and the optional timeout lives through the call.
        let n = unsafe { kevent(self.0.as_raw_fd(), null(), 0, out.as_mut_ptr(), 64, t) };
        out[..n.max(0) as usize].iter().filter_map(|k| Some(match k.filter {
            EVFILT_READ => Event::Readable(k.ident as RawFd),
            EVFILT_WRITE => Event::Writable(k.ident as RawFd),
            EVFILT_PROC => Event::Exited(k.ident as i32),
            EVFILT_SIGNAL => Event::Signal(k.ident as i32),
            _ => return None,
        })).collect()
    }
}

// ------------------------------------------------------ killing children with us

static KIDS: [AtomicI32; 64] = [const { AtomicI32::new(0) }; 64];

extern "C" fn die_with_kids(sig: c_int) {
    for k in &KIDS { kill(k.load(Relaxed)); }
    // SAFETY: restore the default disposition and re-raise using async-signal-safe calls.
    unsafe { signal(sig, SIG_DFL); raise(sig); }
}
/// When a signal ends this process, end the programs it started too.
pub fn kill_kids_on_signal() {
    // SIGALRM is what a time limit set with alarm(2) before exec sends.
    for s in [SIGHUP, SIGINT, SIGQUIT, SIGALRM, SIGTERM] {
        // SAFETY: the handler is a permanent C function of the required signature.
        unsafe {
            // Keep "ignored" as chosen by the caller, as with nohup.
            let f: extern "C" fn(c_int) = die_with_kids;
            if signal(s, f as usize) == SIG_IGN { signal(s, SIG_IGN); }
        }
    }
}
pub fn add_kid(pid: i32) {
    if let Some(k) = KIDS.iter().find(|k| k.load(Relaxed) == 0) { k.store(pid, Relaxed); }
}
pub fn remove_kid(pid: i32) {
    if let Some(k) = KIDS.iter().find(|k| k.load(Relaxed) == pid) { k.store(0, Relaxed); }
}

// ------------------------------------------------------ identity

/// Per-user private temporary directory, whatever TMPDIR says.
pub fn user_temp_dir() -> Option<PathBuf> {
    let mut b = [0u8; 1024];
    // SAFETY: b is writable for the length passed. The returned size is checked below.
    let n = unsafe { confstr(65537, b.as_mut_ptr().cast(), b.len()) };
    if n <= 1 || n > b.len() { return None; }
    Some(PathBuf::from(std::str::from_utf8(&b[..n - 1]).ok()?))
}

/// The linker's fingerprint of the code now running, read from memory, so it
/// stays right even if the file on disk has been replaced since.
pub fn build_uuid() -> [u8; 16] {
    // SAFETY: dyld has mapped and validated our own Mach-O header and load commands.
    // Their sizes include each command header and the UUID payload of LC_UUID.
    unsafe {
        let base = &raw const _mh_execute_header;
        let word = |off: usize| base.add(off).cast::<u32>().read_unaligned();
        let mut off = 32;
        for _ in 0..word(16) {
            if word(off) == 0x1b { return base.add(off + 8).cast::<[u8; 16]>().read_unaligned(); }
            off += word(off + 4) as usize;
        }
    }
    [0; 16]
}

#[test]
fn transferred_pipe_has_one_independent_owner() {
    use std::os::unix::net::UnixStream;
    for _ in 0..3 {
        let (a, b) = UnixStream::pair().unwrap();
        let (read, write) = new_pipe().unwrap();
        send_with_fds(a.as_raw_fd(), b"!", &[write.as_raw_fd()]).unwrap();
        drop(write);
        let mut received = vec![];
        assert_eq!(recv_with_fds(b.as_raw_fd(), &mut [0], &mut received).unwrap(), 1);
        assert_eq!(received.len(), 1);
        assert_eq!(write_fd(received[0].as_raw_fd(), b"x").unwrap(), 1);
        drop(received);
        let mut buf = [0];
        assert_eq!(read_fd(read.as_raw_fd(), &mut buf).unwrap(), 1);
        assert_eq!(buf, *b"x");
        assert!(wait_readable(read.as_raw_fd(), Duration::from_secs(1)));
        assert_eq!(read_fd(read.as_raw_fd(), &mut buf).unwrap(), 0);
        assert!(recv_with_fds(-1, &mut buf, &mut vec![]).is_err());
    }
}
