//! The few Linux calls `std` does not offer, declared by hand.
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_long, c_uint, c_void};
use std::io;
use std::mem::{size_of, zeroed};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

#[repr(C)]
struct IoVec { base: *mut c_void, len: usize }
#[repr(C)]
struct MsgHdr {
    name: *mut c_void, namelen: c_uint, iov: *mut IoVec, iovlen: usize,
    control: *mut c_void, controllen: usize, flags: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CmsgHdr { len: usize, level: c_int, kind: c_int }
#[repr(C)]
struct PollFd { fd: c_int, events: i16, revents: i16 }
#[repr(C)]
struct RLimit { cur: u64, max: u64 }
#[repr(C)]
struct UCred { pid: i32, uid: u32, gid: u32 }
#[repr(C)]
#[derive(Clone, Copy)]
struct SigSet { bits: [u64; 16] }
#[cfg_attr(target_arch = "x86_64", repr(C, packed))]
#[cfg_attr(not(target_arch = "x86_64"), repr(C))]
#[derive(Clone, Copy)]
struct EpollEvent { events: u32, data: u64 }

#[repr(C)]
struct Elf64Phdr {
    p_type: u32, p_flags: u32, p_offset: u64, p_vaddr: u64,
    p_paddr: u64, p_filesz: u64, p_memsz: u64, p_align: u64,
}
#[repr(C)]
struct DlPhdrInfo {
    dlpi_addr: usize,
    dlpi_name: *const c_char,
    dlpi_phdr: *const Elf64Phdr,
    dlpi_phnum: u16,
}

unsafe extern "C" {
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn epoll_create1(flags: c_int) -> c_int;
    fn epoll_ctl(epfd: c_int, op: c_int, fd: c_int, event: *mut EpollEvent) -> c_int;
    fn epoll_wait(epfd: c_int, events: *mut EpollEvent, maxevents: c_int, timeout: c_int) -> c_int;
    fn signalfd(fd: c_int, mask: *const SigSet, flags: c_int) -> c_int;
    fn sigprocmask(how: c_int, set: *const SigSet, old: *mut SigSet) -> c_int;
    fn waitid(idtype: c_uint, id: c_uint, infop: *mut c_void, options: c_int) -> c_int;
    fn syscall(num: c_long, ...) -> c_long;
    fn sendmsg(s: c_int, m: *const MsgHdr, flags: c_int) -> isize;
    fn recvmsg(s: c_int, m: *mut MsgHdr, flags: c_int) -> isize;
    fn poll(p: *mut PollFd, n: c_uint, ms: c_int) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn read(fd: c_int, p: *mut c_void, n: usize) -> isize;
    fn write(fd: c_int, p: *const c_void, n: usize) -> isize;
    fn pipe(fds: *mut c_int) -> c_int;
    fn dup2(a: c_int, b: c_int) -> c_int;
    fn getsockopt(s: c_int, level: c_int, name: c_int, val: *mut c_void, len: *mut c_uint) -> c_int;
    fn geteuid() -> c_uint;
    fn setsid() -> c_int;
    fn umask(mask: c_uint) -> c_uint;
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
    fn dl_iterate_phdr(cb: extern "C" fn(*mut DlPhdrInfo, usize, *mut c_void) -> c_int, data: *mut c_void) -> c_int;
}

const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const O_NONBLOCK: c_int = 0x800;
const SOL_SOCKET: c_int = 1;
const SCM_RIGHTS: c_int = 1;
const SO_PEERCRED: c_int = 17;
const RLIMIT_NOFILE: c_int = 7;
const EPOLL_CLOEXEC: c_int = 0x80000;
const EPOLL_CTL_ADD: c_int = 1;
const EPOLL_CTL_DEL: c_int = 2;
const EPOLL_CTL_MOD: c_int = 3;
const EPOLLIN: u32 = 0x001;
const EPOLLOUT: u32 = 0x004;
const EPOLLERR: u32 = 0x008;
const EPOLLHUP: u32 = 0x010;
const SFD_NONBLOCK: c_int = 0x800;
const SFD_CLOEXEC: c_int = 0x80000;
const SIG_BLOCK: c_int = 0;
const ESRCH: i32 = 3;
const EINTR: i32 = 4;
const ECHILD: i32 = 10;
const P_PID: c_uint = 1;
const WNOHANG: c_int = 1;
const WEXITED: c_int = 4;
const WNOWAIT: c_int = 0x0100_0000;
const SYS_PIDFD_OPEN: c_long = 434;
const SYS_CLOSE_RANGE: c_long = 436;

pub const SIGHUP: i32 = 1;
pub const SIGINT: i32 = 2;
pub const SIGQUIT: i32 = 3;
pub const SIGKILL: i32 = 9;
pub const SIGALRM: i32 = 14;
pub const SIGTERM: i32 = 15;
pub const SIGCHLD: i32 = 17;
pub const SIGXFSZ: i32 = 25;
const SIG_DFL: usize = 0;
const SIG_IGN: usize = 1;

fn check(r: c_int) -> io::Result<c_int> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
}

pub fn euid() -> u32 { unsafe { geteuid() } }
pub fn kill(pid: i32) { if pid > 0 { unsafe { c_kill(pid, SIGKILL); } } }
pub fn alarm(secs: u32) { unsafe { c_alarm(secs); } }
/// See `sys.rs`.
pub fn alarm_micros(n: u64) {
    // SAFETY: two times of seconds and microseconds, which are read: how often again, and when.
    unsafe { setitimer(0, &[0, 0, (n / 1_000_000) as i64, (n % 1_000_000) as i64], null_mut()); }
}
pub fn fchdir(fd: RawFd) -> io::Result<()> { check(unsafe { c_fchdir(fd) }).map(drop) }
pub fn new_session() { unsafe { setsid(); } }
/// Called while the client is single-threaded, before any files are created.
pub fn current_umask() -> u16 {
    unsafe {
        let old = umask(0o777);
        umask(old);
        old as u16
    }
}
pub fn ignore_signal(sig: i32) { unsafe { signal(sig, SIG_IGN); } }
pub fn default_signal(sig: i32) { unsafe { signal(sig, SIG_DFL); } }

// ------------------------------------------------------ descriptors

pub fn set_nonblocking(fd: &OwnedFd) {
    let fd = fd.as_raw_fd();
    unsafe { fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK); }
}
unsafe fn own(fd: RawFd) -> OwnedFd {
    unsafe { OwnedFd::from_raw_fd(fd) }
}

pub fn limit_children(micros: u64) {
    static ONCE: std::sync::Once = std::sync::Once::new();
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
        if unsafe { waitid(P_PID, pid as c_uint, info.as_mut_ptr().cast(), WEXITED | WNOWAIT) } == 0 { return true }
        if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted { return false }
    }
}

pub fn read_fd(fd: RawFd, buf: &mut [u8]) -> io::Result<usize> {
    let n = unsafe { read(fd, buf.as_mut_ptr().cast(), buf.len()) };
    if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n as usize) }
}
pub fn write_fd(fd: RawFd, buf: &[u8]) -> io::Result<usize> {
    let n = unsafe { write(fd, buf.as_ptr().cast(), buf.len()) };
    if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n as usize) }
}
pub fn new_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut p = [0; 2];
    check(unsafe { pipe(p.as_mut_ptr()) })?;
    Ok(unsafe { (own(p[0]), own(p[1])) })
}
pub fn wait_readable(fd: RawFd, limit: Duration) -> bool {
    let mut p = PollFd { fd, events: 1, revents: 0 };
    unsafe { poll(&mut p, 1, limit.as_millis() as c_int) > 0 }
}
pub fn redirect(from: RawFd, to: RawFd) { unsafe { dup2(from, to); } }
/// Close everything inherited except stdin, stdout and stderr, working even without `/proc`.
pub fn close_inherited() {
    if unsafe { syscall(SYS_CLOSE_RANGE, 3 as c_uint, u32::MAX as c_uint, 0 as c_uint) } == 0 {
        return;
    }
    if let Ok(entries) = std::fs::read_dir("/proc/self/fd") {
        let open: Vec<RawFd> = entries.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
        for fd in open { if fd > 2 { unsafe { close(fd); } } }
        return;
    }
    for fd in 3..4096 { unsafe { close(fd); } }
}
pub fn raise_fd_limit() {
    unsafe {
        let mut r = RLimit { cur: 0, max: 0 };
        if getrlimit(RLIMIT_NOFILE, &mut r) == 0 && r.cur < 4096 {
            r.cur = r.max.min(4096);
            setrlimit(RLIMIT_NOFILE, &r);
        }
    }
}
/// Best-effort path lookup; gracefully returns `None` if `/proc` is absent.
pub fn fd_path(fd: RawFd) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/self/fd/{fd}")).ok()
}

// ------------------------------------------------------ sockets

fn peer_cred(s: RawFd) -> Option<UCred> {
    let mut c = UCred { pid: 0, uid: 0, gid: 0 };
    let mut len = size_of::<UCred>() as c_uint;
    let ok = unsafe { getsockopt(s, SOL_SOCKET, SO_PEERCRED, (&raw mut c).cast(), &mut len) } == 0;
    ok.then_some(c)
}
pub fn peer_is_us(s: RawFd) -> bool {
    peer_cred(s).is_some_and(|c| c.uid == euid())
}
pub fn peer_pid(s: RawFd) -> Option<i32> {
    peer_cred(s).filter(|c| c.pid > 0).map(|c| c.pid)
}

const MAX_FDS: usize = 8;
#[repr(C, align(8))]
struct Control { hdr: CmsgHdr, fds: [RawFd; MAX_FDS] }

pub fn send_with_fds(s: RawFd, data: &[u8], fds: &[RawFd]) -> io::Result<()> {
    assert!(fds.len() <= MAX_FDS && !data.is_empty());
    let len = size_of::<CmsgHdr>() + 4 * fds.len();
    let mut c = Control { hdr: CmsgHdr { len, level: SOL_SOCKET, kind: SCM_RIGHTS }, fds: [-1; MAX_FDS] };
    c.fds[..fds.len()].copy_from_slice(fds);
    let mut iov = IoVec { base: data.as_ptr() as *mut c_void, len: data.len() };
    let m = MsgHdr {
        name: null_mut(), namelen: 0, iov: &mut iov, iovlen: 1,
        control: (&raw mut c).cast(), controllen: len, flags: 0,
    };
    let mut sent = loop {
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

pub fn recv_with_fds(s: RawFd, buf: &mut [u8], fds: &mut Vec<OwnedFd>) -> io::Result<usize> {
    let mut c: Control = unsafe { zeroed() };
    let mut iov = IoVec { base: buf.as_mut_ptr().cast(), len: buf.len() };
    let mut m = MsgHdr {
        name: null_mut(), namelen: 0, iov: &mut iov, iovlen: 1,
        control: (&raw mut c).cast(), controllen: size_of::<Control>(), flags: 0,
    };
    let n = unsafe { recvmsg(s, &mut m, 0) };
    if n < 0 { return Err(io::Error::last_os_error()); }
    let head = size_of::<CmsgHdr>();
    if m.controllen >= head && c.hdr.level == SOL_SOCKET && c.hdr.kind == SCM_RIGHTS {
        let count = (c.hdr.len.min(size_of::<Control>()).saturating_sub(head)) / 4;
        fds.extend(c.fds[..count].iter().map(|&f| unsafe { own(f) }));
    }
    Ok(n as usize)
}

// ------------------------------------------------------ events (epoll + pidfd + signalfd)

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event { Readable(RawFd), Writable(RawFd), Exited(i32), Signal(i32) }

const KIND_FD: u64 = 1;
const KIND_PID: u64 = 2;
const KIND_SIG: u64 = 3;
const WANT_READ: u8 = 1;
const WANT_WRITE: u8 = 2;

struct QueueState {
    /// Bitmask of WANT_READ | WANT_WRITE for each watched fd.
    fds: HashMap<RawFd, u8>,
    /// Active pidfds owned by this queue.
    pidfds: HashMap<i32, OwnedFd>,
    /// Child pids watched via `SIGCHLD` + `waitid(WNOWAIT)` when `pidfd_open` is unavailable.
    fallback_pids: Vec<i32>,
    sigfd: Option<OwnedFd>,
    /// Signals requested by the caller via `watch_signal`.
    user_sigmask: SigSet,
    /// All signals routed to `sigfd` (`user_sigmask` plus `SIGCHLD` when fallback is active).
    sigmask: SigSet,
}

/// Non-blocking, non-reaping check whether child `pid` has already exited.
fn pid_has_exited(pid: i32) -> bool {
    loop {
        let mut info = [0u8; 128];
        let rc = unsafe { waitid(P_PID, pid as c_uint, info.as_mut_ptr().cast(), WEXITED | WNOHANG | WNOWAIT) };
        if rc == 0 {
            // `siginfo_t::si_signo` is at offset 0 on all architectures; nonzero means exited.
            return u32::from_ne_bytes([info[0], info[1], info[2], info[3]]) != 0;
        }
        match io::Error::last_os_error().raw_os_error() {
            Some(EINTR) => continue,
            Some(ECHILD) => return true,
            _ => return false,
        }
    }
}

pub struct Queue {
    ep: OwnedFd,
    st: RefCell<QueueState>,
}

impl Queue {
    pub fn new() -> io::Result<Queue> {
        let ep = unsafe { own(check(epoll_create1(EPOLL_CLOEXEC))?) };
        Ok(Queue {
            ep,
            st: RefCell::new(QueueState {
                fds: HashMap::new(),
                pidfds: HashMap::new(),
                fallback_pids: Vec::new(),
                sigfd: None,
                user_sigmask: SigSet { bits: [0; 16] },
                sigmask: SigSet { bits: [0; 16] },
            }),
        })
    }

    fn set_fd(&self, fd: RawFd, bit: u8) -> io::Result<()> {
        let mut st = self.st.borrow_mut();
        let prev = st.fds.get(&fd).copied().unwrap_or(0);
        let next = prev | bit;
        let events = (if next & WANT_READ != 0 { EPOLLIN } else { 0 })
            | (if next & WANT_WRITE != 0 { EPOLLOUT } else { 0 });
        let mut ev = EpollEvent { events, data: (KIND_FD << 32) | (fd as u32 as u64) };
        let op = if prev == 0 { EPOLL_CTL_ADD } else { EPOLL_CTL_MOD };
        let rc = unsafe { epoll_ctl(self.ep.as_raw_fd(), op, fd, &mut ev) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            // If an fd was closed and reused with the same number, retry ADD/MOD cleanly.
            let retry = if op == EPOLL_CTL_MOD && err.raw_os_error() == Some(2) {
                EPOLL_CTL_ADD
            } else if op == EPOLL_CTL_ADD && err.raw_os_error() == Some(17) {
                EPOLL_CTL_MOD
            } else {
                return Err(err);
            };
            check(unsafe { epoll_ctl(self.ep.as_raw_fd(), retry, fd, &mut ev) })?;
        }
        st.fds.insert(fd, next);
        Ok(())
    }

    pub fn watch_read(&self, fd: RawFd) -> io::Result<()> { self.set_fd(fd, WANT_READ) }
    pub fn watch_write(&self, fd: RawFd) -> io::Result<()> { self.set_fd(fd, WANT_WRITE) }

    fn ensure_sig(&self, st: &mut QueueState, sig: i32) {
        if !(1..=64).contains(&sig) { return; }
        let bit = 1u64 << (sig - 1);
        if st.sigmask.bits[0] & bit != 0 && st.sigfd.is_some() { return; }
        st.sigmask.bits[0] |= bit;
        let mask = st.sigmask;
        unsafe { sigprocmask(SIG_BLOCK, &mask, null_mut()); }
        match &st.sigfd {
            Some(fd) => {
                unsafe { signalfd(fd.as_raw_fd(), &mask, SFD_NONBLOCK | SFD_CLOEXEC); }
            }
            None => {
                let sfd = unsafe { signalfd(-1, &mask, SFD_NONBLOCK | SFD_CLOEXEC) };
                if sfd >= 0 {
                    let owned = unsafe { own(sfd) };
                    let mut ev = EpollEvent { events: EPOLLIN, data: KIND_SIG << 32 };
                    if unsafe { epoll_ctl(self.ep.as_raw_fd(), EPOLL_CTL_ADD, owned.as_raw_fd(), &mut ev) } == 0 {
                        st.sigfd = Some(owned);
                    }
                }
            }
        }
    }

    fn watch_exit_fallback(&self, pid: i32) -> bool {
        let mut st = self.st.borrow_mut();
        // Arm SIGCHLD before probing `waitid` so an exit cannot slip between the two.
        self.ensure_sig(&mut st, SIGCHLD);
        if pid_has_exited(pid) { return false; }
        if !st.fallback_pids.contains(&pid) {
            st.fallback_pids.push(pid);
        }
        true
    }

    /// Before `fd` is closed. The system does this by itself.
    pub fn forget(&self, _: RawFd) {}
    pub fn watch_exit(&self, pid: i32) -> bool {
        let pfd = unsafe { syscall(SYS_PIDFD_OPEN, pid as c_int, 0 as c_uint) } as c_int;
        if pfd >= 0 {
            let owned = unsafe { own(pfd) };
            let mut ev = EpollEvent { events: EPOLLIN, data: (KIND_PID << 32) | (pid as u32 as u64) };
            if unsafe { epoll_ctl(self.ep.as_raw_fd(), EPOLL_CTL_ADD, owned.as_raw_fd(), &mut ev) } == 0 {
                self.st.borrow_mut().pidfds.insert(pid, owned);
                return true;
            }
        } else if io::Error::last_os_error().raw_os_error() == Some(ESRCH) {
            return false;
        }
        self.watch_exit_fallback(pid)
    }

    pub fn watch_signal(&self, sig: i32) {
        if !(1..=64).contains(&sig) { return; }
        let mut st = self.st.borrow_mut();
        st.user_sigmask.bits[0] |= 1u64 << (sig - 1);
        self.ensure_sig(&mut st, sig);
    }

    pub fn wait(&self, limit: Option<Duration>) -> Vec<Event> {
        let mut out = [EpollEvent { events: 0, data: 0 }; 64];
        let cap_ms = {
            let st = self.st.borrow();
            if !st.fallback_pids.is_empty() && st.sigfd.is_none() { Some(10) } else { None }
        };
        let mut ms = limit.map_or(-1, |d| d.as_millis().min(i32::MAX as u128) as c_int);
        if let Some(cap) = cap_ms {
            ms = if ms < 0 { cap } else { ms.min(cap) };
        }
        let n = unsafe { epoll_wait(self.ep.as_raw_fd(), out.as_mut_ptr(), 64, ms) };
        let mut res = Vec::new();
        let mut st = self.st.borrow_mut();
        for ev in &out[..n.max(0) as usize] {
            let events = ev.events;
            let data = ev.data;
            let kind = data >> 32;
            let id = data as u32 as i32;
            match kind {
                KIND_FD => {
                    let fd = id as RawFd;
                    let mask = st.fds.get(&fd).copied().unwrap_or(0);
                    if mask & WANT_READ != 0 && events & (EPOLLIN | EPOLLHUP | EPOLLERR) != 0 {
                        res.push(Event::Readable(fd));
                    }
                    if mask & WANT_WRITE != 0 && events & (EPOLLOUT | EPOLLERR) != 0 {
                        // Oneshot write semantics matching kqueue EV_ONESHOT.
                        let next = mask & !WANT_WRITE;
                        if next == 0 {
                            let _ = unsafe { epoll_ctl(self.ep.as_raw_fd(), EPOLL_CTL_DEL, fd, null_mut()) };
                            st.fds.remove(&fd);
                        } else {
                            let mut mod_ev = EpollEvent { events: EPOLLIN, data };
                            if unsafe { epoll_ctl(self.ep.as_raw_fd(), EPOLL_CTL_MOD, fd, &mut mod_ev) } < 0 {
                                st.fds.remove(&fd);
                            } else {
                                st.fds.insert(fd, next);
                            }
                        }
                        res.push(Event::Writable(fd));
                    }
                }
                KIND_PID => {
                    if let Some(pfd) = st.pidfds.remove(&id) {
                        let _ = unsafe { epoll_ctl(self.ep.as_raw_fd(), EPOLL_CTL_DEL, pfd.as_raw_fd(), null_mut()) };
                    }
                    res.push(Event::Exited(id));
                }
                KIND_SIG => {
                    if let Some(sfd) = &st.sigfd {
                        let mut info = [0u8; 128]; // struct signalfd_siginfo; ssi_signo is at offset 0
                        while unsafe { read(sfd.as_raw_fd(), info.as_mut_ptr().cast(), info.len()) } == 128 {
                            let signo = u32::from_ne_bytes([info[0], info[1], info[2], info[3]]) as i32;
                            if (1..=64).contains(&signo) && st.user_sigmask.bits[0] & (1u64 << (signo - 1)) != 0 {
                                res.push(Event::Signal(signo));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if !st.fallback_pids.is_empty() {
            let mut i = 0;
            while i < st.fallback_pids.len() {
                let pid = st.fallback_pids[i];
                if pid_has_exited(pid) {
                    st.fallback_pids.swap_remove(i);
                    res.push(Event::Exited(pid));
                } else {
                    i += 1;
                }
            }
        }
        res
    }
}

// ------------------------------------------------------ killing children with us

static KIDS: [AtomicI32; 64] = [const { AtomicI32::new(0) }; 64];

extern "C" fn die_with_kids(sig: c_int) {
    for k in &KIDS { kill(k.load(Relaxed)); }
    unsafe { signal(sig, SIG_DFL); raise(sig); }
}
pub fn kill_kids_on_signal() {
    for s in [SIGHUP, SIGINT, SIGQUIT, SIGALRM, SIGTERM] {
        unsafe {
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

pub fn user_temp_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let m = std::fs::symlink_metadata(&dir).ok()?;
    use std::os::unix::fs::MetadataExt;
    if m.is_dir() && m.uid() == euid() && m.mode() & 0o077 == 0 { Some(dir) } else { None }
}

/// Read the ELF `NT_GNU_BUILD_ID` note from our own mapped program headers, working even
/// when `/proc` is absent or the binary on disk was replaced.
pub fn build_uuid() -> [u8; 16] {
    let mut out = [0u8; 16];
    extern "C" fn visit(info: *mut DlPhdrInfo, _size: usize, data: *mut c_void) -> c_int {
        unsafe {
            let info = &*info;
            // Empty name means the main executable.
            if !info.dlpi_name.is_null() && *info.dlpi_name != 0 { return 0; }
            let phdrs = std::slice::from_raw_parts(info.dlpi_phdr, info.dlpi_phnum as usize);
            for ph in phdrs {
                if ph.p_type != 4 { continue; } // PT_NOTE
                let base = (info.dlpi_addr + ph.p_vaddr as usize) as *const u8;
                let len = ph.p_memsz as usize;
                let mut off = 0usize;
                while off + 12 <= len {
                    let namesz = base.add(off).cast::<u32>().read_unaligned() as usize;
                    let descsz = base.add(off + 4).cast::<u32>().read_unaligned() as usize;
                    let ntype = base.add(off + 8).cast::<u32>().read_unaligned();
                    let name_off = off + 12;
                    let desc_off = name_off + namesz.next_multiple_of(4);
                    let next_off = desc_off + descsz.next_multiple_of(4);
                    if next_off > len { break; }
                    if ntype == 3 && namesz == 4 && std::slice::from_raw_parts(base.add(name_off), 4) == b"GNU\0" {
                        let desc = std::slice::from_raw_parts(base.add(desc_off), descsz);
                        let out = &mut *(data as *mut [u8; 16]);
                        for (i, &b) in desc.iter().enumerate() { out[i % 16] ^= b; }
                        return 1;
                    }
                    off = next_off;
                }
            }
            1
        }
    }
    unsafe { dl_iterate_phdr(visit, (&raw mut out).cast()); }
    out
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

#[test]
fn sigchld_fallback_drains_large_pipe_without_blocking() {
    use std::process::{Command, Stdio};
    let q = Queue::new().unwrap();
    // Spawn a child that writes 128 KB (> Linux 64 KB pipe buffer) so blocking in waitpid would deadlock.
    let mut child = Command::new("sh")
        .args(["-c", "dd if=/dev/zero bs=1024 count=128 2>/dev/null"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id() as i32;
    let stdout = child.stdout.take().unwrap();
    let out_fd: OwnedFd = stdout.into();
    set_nonblocking(&out_fd);
    q.watch_read(out_fd.as_raw_fd()).unwrap();
    assert!(q.watch_exit_fallback(pid), "running child must not be reported as already exited");
    let mut total = 0usize;
    let mut exited = false;
    let mut buf = [0u8; 8192];
    while !exited {
        for ev in q.wait(Some(Duration::from_secs(10))) {
            match ev {
                Event::Readable(fd) if fd == out_fd.as_raw_fd() => loop {
                    match read_fd(fd, &mut buf) {
                        Ok(0) => break,
                        Ok(n) => total += n,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                        Err(e) => panic!("read: {e}"),
                    }
                },
                Event::Exited(p) if p == pid => exited = true,
                _ => {}
            }
        }
    }
    loop {
        match read_fd(out_fd.as_raw_fd(), &mut buf) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) => panic!("read: {e}"),
        }
    }
    let status = child.wait().unwrap();
    assert!(status.success());
    assert_eq!(total, 128 * 1024);
}
