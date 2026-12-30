//! Runs a program straight from memory in a forked child.
use crate::layout::Layout;
use pon_ir::{HEAP_SIZE, Import, Platform, Program};
use std::ffi::{c_char, c_int, c_uint, c_void, CString};
use std::io::{Error, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::net::UnixStream;
use std::mem::size_of;
use std::os::fd::RawFd;
use std::os::unix::ffi::OsStrExt;
use std::ptr::null_mut;
use std::sync::OnceLock;

const PAGE: usize = Platform::host().page_size();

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
#[repr(C, align(8))]
struct Control4 { hdr: CmsgHdr, fds: [c_int; 4] }

#[repr(C)]
#[derive(Clone, Copy)]
struct LaunchMsg { writable: usize, start: usize, got: usize, lines: usize, total: usize, links: usize, process: usize }

#[repr(C)]
struct RLimit { cur: u64, max: u64 }

unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, offset: i64) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn sys_icache_invalidate(start: *mut c_void, len: usize);
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn fork() -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn kill(pid: c_int, signal: c_int) -> c_int;
    fn exit(code: c_int) -> !;
    fn _exit(code: c_int) -> !;
    fn fflush(file: *mut c_void) -> c_int;
    fn signal(sig: c_int, handler: usize) -> usize;
    fn sigprocmask(how: c_int, set: *const u32, old: *mut u32) -> c_int;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn dup2(from: c_int, to: c_int) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn fchdir(fd: c_int) -> c_int;
    fn getpid() -> c_int;
    fn getdtablesize() -> c_int;
    fn proc_pidinfo(pid: c_int, flavor: c_int, arg: u64, buf: *mut c_void, size: c_int) -> c_int;
    fn socketpair(domain: c_int, kind: c_int, proto: c_int, sv: *mut c_int) -> c_int;
    fn sendmsg(s: c_int, m: *const MsgHdr, flags: c_int) -> isize;
    fn recvmsg(s: c_int, m: *mut MsgHdr, flags: c_int) -> isize;
    fn unlink(path: *const c_char) -> c_int;
    fn ftruncate(fd: c_int, length: i64) -> c_int;
    fn posix_spawn(
        pid: *mut c_int, path: *const c_char, file_actions: *const *mut c_void,
        attrp: *const *mut c_void, argv: *const *mut c_char, envp: *const *mut c_char,
    ) -> c_int;
    fn posix_spawn_file_actions_init(fa: *mut *mut c_void) -> c_int;
    fn posix_spawn_file_actions_destroy(fa: *mut *mut c_void) -> c_int;
    fn posix_spawn_file_actions_adddup2(fa: *mut *mut c_void, fd: c_int, newfd: c_int) -> c_int;
    fn posix_spawn_file_actions_addfchdir_np(fa: *mut *mut c_void, fd: c_int) -> c_int;
    fn posix_spawn_file_actions_addinherit_np(fa: *mut *mut c_void, fd: c_int) -> c_int;
    fn posix_spawnattr_init(attr: *mut *mut c_void) -> c_int;
    fn posix_spawnattr_destroy(attr: *mut *mut c_void) -> c_int;
    fn posix_spawnattr_setflags(attr: *mut *mut c_void, flags: i16) -> c_int;
    fn posix_spawnattr_setsigdefault(attr: *mut *mut c_void, sigdefault: *const u32) -> c_int;
    fn posix_spawnattr_setsigmask(attr: *mut *mut c_void, sigmask: *const u32) -> c_int;
    fn _NSGetArgv() -> *mut *mut *mut c_char;
    fn _NSGetEnviron() -> *mut *mut *mut c_char;
    fn umask(mask: u16) -> u16;
    fn setrlimit(what: c_int, r: *const RLimit) -> c_int;
    fn getrlimit(what: c_int, r: *mut RLimit) -> c_int;
}

const PROT_READ: c_int = 1;
const PROT_WRITE: c_int = 2;
const PROT_EXEC: c_int = 4;
const MAP_SHARED: c_int = 0x1;
const MAP_PRIVATE_ANON: c_int = 0x1002;
const AF_UNIX: c_int = 1;
const SOCK_STREAM: c_int = 1;
const SOL_SOCKET: c_int = 0xffff;
const SCM_RIGHTS: c_int = 1;
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
const F_GETFD: c_int = 1;
const F_SETFD: c_int = 2;
const FD_CLOEXEC: c_int = 1;
const FORCE_CLIENT: u16 = 1 << 15;
const F_DUPFD_CLOEXEC: c_int = 67;
const O_RDWR_CREAT_EXCL_CLOEXEC: c_int = 2 | 512 | 2048 | 16777216;
const O_SEARCH_CLOEXEC: c_int = 0x4000_0000 | 0x0010_0000 | 0x0100_0000;
const POSIX_SPAWN_SETSIGDEF: i16 = 0x0004;
const POSIX_SPAWN_SETSIGMASK: i16 = 0x0008;
const POSIX_SPAWN_CLOEXEC_DEFAULT: i16 = 0x4000;
const SIG_SETMASK: c_int = 3;
const EINTR: i32 = 4;
const RLIMIT_FSIZE: c_int = 1;
/// Capacity of the shared code transfer buffer used by pre-spawned standby runners.
const STANDBY_CAP: usize = 8 * 1024 * 1024;

/// A program laid out in this process's memory, ready to run any number of times.
///
/// Dropping it frees the memory. Children already spawned have their own copy
/// and are not affected.
pub struct Image {
    base: *mut c_void,
    len: usize,
    start: usize,
    process: Vec<u8>,
    fresh: Option<Vec<u8>>,
}

// SAFETY: the memory is private to the Image and never written after `load`.
unsafe impl Send for Image {}
unsafe impl Sync for Image {}

pub struct Stdio {
    pub stdin: RawFd,
    pub stdout: RawFd,
    pub stderr: RawFd,
}
/// The descriptor of the child at which `Image::spawn_reporting` puts one more file.
pub const REPORT_FD: RawFd = 3;
/// Copies of what the child needs have at least this number, so that no `dup2` to one of the
/// above overwrites a descriptor that is still needed.
const FREE_FD: c_int = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit {
    Code(i32),
    Signal(i32),
}

fn os_error(what: &str) -> String {
    format!("{what}: {}", Error::last_os_error())
}

fn dir_at(path: &std::path::Path) -> Result<Fd, String> {
    let name = CString::new(path.as_os_str().as_bytes()).map_err(|_| "directory name contains a NUL byte")?;
    // SAFETY: a plain system call; `Fd` owns the new descriptor.
    Fd::new(unsafe { open(name.as_ptr(), O_SEARCH_CLOEXEC) }).ok_or_else(|| os_error(&format!("cannot enter directory {}", path.display())))
}
fn dir_of(fd: RawFd) -> Result<Fd, String> {
    // SAFETY: F_DUPFD_CLOEXEC returns a fresh descriptor on success, transferred to Fd.
    Fd::new(unsafe { fcntl(fd, F_DUPFD_CLOEXEC, FREE_FD) }).ok_or_else(|| os_error(&format!("cannot use descriptor {fd} as cwd")))
}

/// Addresses of all imports, in the order of `Import::ALL`.
fn imports() -> Result<[u64; Import::ALL.len()], String> {
    static CACHE: OnceLock<Result<[u64; Import::ALL.len()], String>> = OnceLock::new();
    let find = || {
        let mut out = [0; Import::ALL.len()];
        for (slot, i) in out.iter_mut().zip(Import::ALL) {
            let sym = i.symbol_for(Platform::host());
            if sym.is_empty() { continue; }
            // dlsym wants the C name, without Mach-O's leading underscore.
            let raw = if Platform::host().os() == pon_ir::Os::MacOs { &sym[1..] } else { sym };
            let name = CString::new(raw).unwrap();
            // SAFETY: `name` is a C string.
            *slot = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) } as u64;
            if *slot == 0 {
                return Err(format!("libSystem has no {sym}"));
            }
        }
        Ok(out)
    };
    CACHE.get_or_init(find).clone()
}

impl Image {
    /// Needs a process that may make written memory executable. Every ordinary
    /// process may, but one signed with the hardened runtime may not, unless it
    /// has the entitlement com.apple.security.cs.allow-unsigned-executable-memory.
    pub fn load(p: &Program) -> Result<Image, String> {
        let l = Layout::new_for(p, 0, Platform::host())?;
        let imports = imports()?;
        let mut image = Self::map(l.start, l.got, l.writable, l.total, l.heap, l.links(), |buf| {
            l.emit(buf)?;
            for (slot, i) in buf[l.got..l.tables()].chunks_exact_mut(8).zip(&l.imports) {
                slot.copy_from_slice(&imports[i.index()].to_le_bytes());
            }
            Ok(())
        })?;
        if l.imports.contains(&Import::C(pon_ir::CFn::Getaddrinfo)) {
            image.fresh = Some(Self::pack(p)?);
        }
        Ok(image)
    }

    /// As for standby, send offsets, then fix them up after mapping. The client
    /// resolves its own imports, so no daemon addresses cross the socket.
    pub fn pack(p: &Program) -> Result<Vec<u8>, String> {
        let l = Layout::new_for(p, 0, Platform::host())?;
        let mut buf = vec![0; l.total];
        l.emit(&mut buf)?;
        for (slot, i) in buf[l.got..l.tables()].chunks_exact_mut(8).zip(&l.imports) {
            slot.copy_from_slice(&i.index().to_le_bytes());
        }
        for at in l.links() { buf.extend(at.to_le_bytes()); }
        for n in [l.start, l.got, l.tables(), l.writable, l.total, l.heap] { buf.extend(n.to_le_bytes()); }
        Ok(buf)
    }

    pub fn unpack(data: &[u8]) -> Result<Image, String> { Self::unpack_for(data, true) }

    fn unpack_for(data: &[u8], launching: bool) -> Result<Image, String> {
        let bad = "invalid program image";
        let (bytes, trailer) = data.split_last_chunk::<48>().ok_or(bad)?;
        let [start, got, tables, writable, total, heap] = std::array::from_fn(|i| {
            usize::from_le_bytes(trailer[i*8..][..8].try_into().unwrap())
        });
        if start >= got || got > tables || tables > writable || writable > total || writable % PAGE != 0 || total > bytes.len()
            || got % PAGE != 0 || total % PAGE != 0 || tables % 8 != 0 || bytes.len() % 4 != 0
            || ![0, PAGE, HEAP_SIZE, HEAP_SIZE + PAGE].contains(&heap) { return Err(bad.into()); }
        let imports = imports()?;
        let links = bytes[total..].chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let mut resolver = false;
        let mut image = Self::map(start, got, writable, total, heap, links, |buf| {
            buf[..total].copy_from_slice(&bytes[..total]);
            for slot in buf[got..tables].chunks_exact_mut(8) {
                let index = usize::from_le_bytes((&*slot).try_into().unwrap());
                resolver |= index == Import::C(pon_ir::CFn::Getaddrinfo).index();
                slot.copy_from_slice(&imports.get(index).ok_or(bad)?.to_le_bytes());
            }
            Ok(())
        })?;
        if launching && resolver { image.fresh = Some(data.to_vec()); }
        Ok(image)
    }

    fn map(start: usize, got: usize, writable: usize, total: usize, heap: usize, links: impl IntoIterator<Item=u32>,
           emit: impl FnOnce(&mut [u8]) -> Result<(), String>) -> Result<Image, String> {
        let len = total.checked_add(heap).ok_or("program too large")?;
        // SAFETY: a fresh mapping; the result is checked.
        let base = unsafe { mmap(std::ptr::null_mut(), len, PROT_READ | PROT_WRITE, MAP_PRIVATE_ANON, -1, 0) };
        if base as isize == -1 {
            return Err(os_error("mmap"));
        }
        let image = Image { base, len, start, process: vec![], fresh: None }; // from here on, Drop unmaps
        // SAFETY: the mapping is writable, zeroed, `len` bytes long, and ours alone.
        let buf = unsafe { std::slice::from_raw_parts_mut(base as *mut u8, len) };
        emit(buf)?;
        for at in links {
            let word = buf.get_mut(at as usize..at as usize + 8).ok_or("invalid image relocation")?;
            let offset = u64::from_le_bytes((&*word).try_into().unwrap());
            word.copy_from_slice(&((base as u64).wrapping_add(offset)).to_le_bytes());
        }
        // SAFETY: both ranges are whole pages of the mapping; `buf` is not used again.
        unsafe {
            if mprotect(base, got, PROT_READ | PROT_EXEC) != 0
                || mprotect(base.byte_add(got), writable - got, PROT_READ) != 0
            {
                return Err(os_error("cannot make memory executable"));
            }
            sys_icache_invalidate(base, got);
        }
        Ok(image)
    }

    pub fn set_process(&mut self, data: &[u8]) { self.process = data.to_vec(); }

    /// Fork, connect stdio, change to `cwd`, run the program's Start routine
    /// and exit with its result through libc `exit`. Returns the child's pid.
    /// Call only while no other thread is running.
    ///
    /// Every successful call must be followed by one `wait`, or the child stays
    /// a zombie. The child keeps no other open files, handles every signal in
    /// the default way, and runs on the calling thread's stack.
    pub fn spawn(&self, io: Stdio, cwd: &std::path::Path) -> Result<i32, String> { self.spawn_with_dir(io, None, &dir_at(cwd)?, false) }

    /// Like `spawn`, but preserves caller-inherited descriptors (those without `FD_CLOEXEC`),
    /// matching `execve`. Used for direct and client-side `pon run`.
    pub fn spawn_local(&self, io: Stdio, cwd: &std::path::Path) -> Result<i32, String> { self.spawn_with_dir(io, None, &dir_at(cwd)?, true) }

    /// Like `spawn`, using an already-open directory descriptor.
    pub fn spawn_at(&self, io: Stdio, cwd_fd: RawFd) -> Result<i32, String> { self.spawn_with_dir(io, None, &dir_of(cwd_fd)?, false) }

    /// Like both, in the current directory without `cwd_fd`. The child also has `report`, as `REPORT_FD`.
    pub fn spawn_reporting(&self, io: Stdio, report: RawFd, cwd_fd: Option<RawFd>, limit: u64) -> Result<i32, String> {
        let dir = cwd_fd.map_or_else(|| dir_at(".".as_ref()), dir_of)?;
        self.spawn_with_dir(io, Some((report, limit)), &dir, false)
    }

    fn spawn_with_dir(&self, io: Stdio, report: Option<(RawFd, u64)>, dir: &Fd, keep_inherited: bool) -> Result<i32, String> {
        // Everything that can fail is done before the fork, where it can be reported.
        let copy = |fd: RawFd, name: &str| {
            // SAFETY: each successful duplication has its own owner, even for shared stdio.
            Fd::new(unsafe { fcntl(fd, F_DUPFD_CLOEXEC, FREE_FD) })
                .ok_or_else(|| os_error(&format!("cannot use descriptor {fd} as {name}")))
        };
        let mut fds = vec![copy(io.stdin, "stdin")?, copy(io.stdout, "stdout")?, copy(io.stderr, "stderr")?];
        if let Some((fd, _)) = report { fds.push(copy(fd, "report")?) }

        // Darwin's resolver can initialize Objective-C classes. A program that
        // uses it needs a fresh process even after the compiler's workers end.
        if let Some(data) = &self.fresh {
            return self.spawn_fresh(data, &fds, dir, keep_inherited, report.map_or(0, |(_, micros)| micros));
        }

        // SAFETY: with no other thread running, the child is a full copy of
        // this process and may use all of libc. `start` is inside the
        // executable mapping and has the C ABI.
        unsafe {
            // Or the child would print this process's pending C output again.
            fflush(std::ptr::null_mut());
            // Keep signals away until the child has dropped our handlers.
            let mut old_mask = 0u32;
            sigprocmask(SIG_SETMASK, &u32::MAX, &mut old_mask);
            let pid = fork();
            if pid == 0 {
                self.run_child(dir, &fds, keep_inherited);
            }
            let result = if pid < 0 { Err(os_error("fork")) } else { Ok(pid) };
            sigprocmask(SIG_SETMASK, &old_mask, std::ptr::null_mut());
            result
        }
    }

    fn spawn_fresh(&self, data: &[u8], fds: &[Fd], dir: &Fd, keep: bool, micros: u64) -> Result<i32, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe = CString::new(exe.as_os_str().as_bytes()).map_err(|_| "invalid executable name")?;
        let (mut tx, rx) = UnixStream::pair().map_err(|e| e.to_string())?;
        // Reserve an unused descriptor above stdio and the test report pipe.
        // SAFETY: fcntl duplicates an open descriptor and Fd owns the copy.
        let channel = Fd::new(unsafe { fcntl(rx.as_raw_fd(), F_DUPFD_CLOEXEC, FREE_FD) })
            .ok_or_else(|| os_error("cannot duplicate runner socket"))?;
        let arg = CString::new(channel.0.to_string()).unwrap();
        // posix_spawn does not run the pthread_atfork callback that arms the test timeout.
        let micros = CString::new(micros.to_string()).unwrap();
        let argv = [exe.as_ptr().cast_mut(), c"__image".as_ptr().cast_mut(), arg.as_ptr().cast_mut(), micros.as_ptr().cast_mut(), null_mut()];
        let (mut fa, mut attr, mut pid) = (null_mut(), null_mut(), 0);
        // SAFETY: spawn borrows the descriptors, environment and terminated
        // strings until it returns. Destroy only initialized spawn objects.
        let rc = unsafe {
            let mut rc = posix_spawn_file_actions_init(&mut fa);
            if rc == 0 {
                rc = posix_spawn_file_actions_addfchdir_np(&mut fa, dir.0);
                if rc == 0 { rc = posix_spawn_file_actions_adddup2(&mut fa, rx.as_raw_fd(), channel.0); }
                for (to, fd) in fds.iter().enumerate() {
                    if rc == 0 { rc = posix_spawn_file_actions_adddup2(&mut fa, fd.0, to as c_int); }
                }
                if rc == 0 {
                    rc = posix_spawnattr_init(&mut attr);
                    if rc == 0 {
                        let flags = if keep { 0 } else { POSIX_SPAWN_CLOEXEC_DEFAULT };
                        rc = posix_spawnattr_setflags(&mut attr, flags | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK);
                        if rc == 0 { rc = posix_spawnattr_setsigdefault(&mut attr, &!0u32); }
                        if rc == 0 { rc = posix_spawnattr_setsigmask(&mut attr, &0); }
                        if rc == 0 { rc = posix_spawn(&mut pid, exe.as_ptr(), &fa, &attr, argv.as_ptr(), *_NSGetEnviron()); }
                        posix_spawnattr_destroy(&mut attr);
                    }
                }
                posix_spawn_file_actions_destroy(&mut fa);
            }
            rc
        };
        if rc != 0 { return Err(format!("posix_spawn: {}", Error::from_raw_os_error(rc))); }
        drop(channel);
        drop(rx);
        let send = tx.write_all(&data.len().to_le_bytes()).and_then(|_| tx.write_all(data)).and_then(|_| tx.write_all(&self.process));
        drop(tx);
        if let Err(e) = send {
            let _ = wait(pid);
            return Err(e.to_string());
        }
        Ok(pid)
    }

    /// Entry point for a fresh Darwin runner. The private socket carries the
    /// same relocatable image used by the daemon's client-side launch path.
    pub fn run_fresh(fd: RawFd) -> ! {
        // SAFETY: the launcher reserves this descriptor for the runner.
        if fd < FREE_FD || unsafe { fcntl(fd, F_GETFD, 0) } < 0 { std::process::exit(126); }
        let mut channel = unsafe { UnixStream::from_raw_fd(fd) };
        let mut payload = Vec::new();
        if channel.read_to_end(&mut payload).is_err() { std::process::exit(126); }
        drop(channel);
        let Some((size, bytes)) = payload.split_first_chunk::<8>() else { std::process::exit(126) };
        let Some((packed, process)) = bytes.split_at_checked(usize::from_le_bytes(*size)) else { std::process::exit(126) };
        let Ok(image) = Self::unpack_for(packed, false) else { std::process::exit(126) };
        // SAFETY: the mapped program has the same entry ABI as run_child.
        unsafe {
            for sig in 1..32 { signal(sig, 0); }
            install_process(process);
            let start: extern "C" fn() -> c_int = std::mem::transmute(image.base.byte_add(image.start));
            exit(start())
        }
    }

    unsafe fn run_child(&self, dir: &Fd, fds: &[Fd], keep_inherited: bool) -> ! {
        // SAFETY: see `spawn`.
        unsafe {
            for sig in 1..32 {
                signal(sig, 0); // SIG_DFL; refused for SIGKILL and SIGSTOP, harmlessly
            }
            let mut ok = fchdir(dir.0) == 0;
            for (to, from) in fds.iter().enumerate() {
                ok &= dup2(from.0, to as c_int) >= 0;
            }
            if !ok {
                _exit(126);
            }
            if keep_inherited {
                close_cloexec_from(fds.len() as c_int);
            } else {
                close_from(fds.len() as c_int);
            }
            sigprocmask(SIG_SETMASK, &0, std::ptr::null_mut());
            let start: extern "C" fn() -> c_int = std::mem::transmute(self.base.byte_add(self.start));
            install_process(&self.process);
            exit(start())
        }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: `base` and `len` are what mmap returned.
        unsafe { munmap(self.base, self.len) };
    }
}

/// Reusable unlinked shared file mapping used to transfer linked code to a
/// `posix_spawn`-ed standby process without `fork` or COW faults on the daemon heap.
pub struct StandbyPool {
    exe: CString,
    shm_fd: c_int,
    base: *mut c_void,
    cap: usize,
    written: usize,
}
// SAFETY: the mapping and descriptor are process-wide. Moving their sole owner
// transfers access to both. Writing requires &mut and the launcher waits for the
// previous reader to finish before reusing this mapping (see Standby::launch).
unsafe impl Send for StandbyPool {}

impl StandbyPool {
    pub fn new(exe: &std::path::Path, tmp_dir: &std::path::Path) -> Result<StandbyPool, String> {
        let mut lim = RLimit { cur: 0, max: 0 };
        // SAFETY: lim is a writable Darwin rlimit and is inspected only on success.
        if unsafe { getrlimit(RLIMIT_FSIZE, &mut lim) } == 0 && lim.cur < STANDBY_CAP as u64 {
            return Err("file size limit too small for standby pool".into());
        }
        let _ = imports()?;
        let exe = CString::new(exe.as_os_str().as_bytes()).map_err(|_| "exe contains NUL")?;
        // SAFETY: getpid takes no arguments. The path below is a live, terminated CString.
        let pid = unsafe { getpid() };
        let path = tmp_dir.join(format!("pon-shm-{pid}.bin"));
        let cpath = CString::new(path.as_os_str().as_bytes()).map_err(|_| "tmp path contains NUL")?;
        unsafe { unlink(cpath.as_ptr()); }
        let raw_fd = unsafe { open(cpath.as_ptr(), O_RDWR_CREAT_EXCL_CLOEXEC, 0o600 as c_int) };
        if raw_fd < 0 { return Err(os_error("open shm")); }
        unsafe { unlink(cpath.as_ptr()); }
        // Keep shm_fd >= 10 so dup2(3)/dup2(4) in posix_spawn never collides with it.
        // SAFETY: the duplicate is separately owned. Close the original once, and
        // either transfer the duplicate and its mapping to the pool or release them on error.
        let shm_fd = unsafe { fcntl(raw_fd, F_DUPFD_CLOEXEC, 10 as c_int) };
        unsafe { close(raw_fd); }
        if shm_fd < 0 { return Err(os_error("fcntl shm")); }
        if unsafe { ftruncate(shm_fd, STANDBY_CAP as i64) } != 0 {
            unsafe { close(shm_fd); }
            return Err(os_error("ftruncate shm"));
        }
        let base = unsafe { mmap(null_mut(), STANDBY_CAP, PROT_READ | PROT_WRITE, MAP_SHARED, shm_fd, 0) };
        if base as isize == -1 {
            unsafe { close(shm_fd); }
            return Err(os_error("mmap shm"));
        }
        Ok(StandbyPool { exe, shm_fd, base, cap: STANDBY_CAP, written: 0 })
    }

    /// Spawn a clean standby process (`pon __standby`) via `posix_spawn`.
    /// Runs off the critical path and creates zero COW pages in the daemon.
    pub fn prepare(&self) -> Result<Standby, String> {
        let mut sv = [-1; 2];
        // SAFETY: sv holds two descriptors. On success this function owns both
        // until it closes them or gives the parent end to Standby.
        if unsafe { socketpair(AF_UNIX, SOCK_STREAM, 0, sv.as_mut_ptr()) } != 0 {
            return Err(os_error("socketpair"));
        }
        let h_sv1 = unsafe { fcntl(sv[1], F_DUPFD_CLOEXEC, 10 as c_int) };
        unsafe {
            close(sv[1]);
            fcntl(sv[0], F_SETFD, FD_CLOEXEC);
        }
        if h_sv1 < 0 {
            unsafe { close(sv[0]); }
            return Err(os_error("fcntl sv1"));
        }
        let mut fa: *mut c_void = null_mut();
        let mut attr: *mut c_void = null_mut();
        let arg1 = b"__standby\0";
        let argv: [*mut c_char; 3] = [self.exe.as_ptr() as *mut c_char, arg1.as_ptr() as *mut c_char, null_mut()];
        // SAFETY: the daemon does not mutate its environment during spawn. argv is
        // null-terminated, its strings stay live and each initialized action or attribute
        // object is destroyed once, after its last use.
        let envp = unsafe { *_NSGetEnviron() };
        let mut pid: c_int = 0;
        let rc = unsafe {
            let mut rc = posix_spawn_file_actions_init(&mut fa);
            if rc == 0 {
                for &r in &[
                    posix_spawn_file_actions_addinherit_np(&mut fa, 0),
                    posix_spawn_file_actions_addinherit_np(&mut fa, 1),
                    posix_spawn_file_actions_addinherit_np(&mut fa, 2),
                    posix_spawn_file_actions_adddup2(&mut fa, h_sv1, 3),
                    posix_spawn_file_actions_adddup2(&mut fa, self.shm_fd, 4),
                ] {
                    if r != 0 { rc = r; break; }
                }
                if rc == 0 {
                    rc = posix_spawnattr_init(&mut attr);
                    if rc == 0 {
                        let all_sigs = !0u32;
                        let no_sigs = 0u32;
                        for &r in &[
                            posix_spawnattr_setflags(&mut attr, POSIX_SPAWN_CLOEXEC_DEFAULT | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK),
                            posix_spawnattr_setsigdefault(&mut attr, &all_sigs),
                            posix_spawnattr_setsigmask(&mut attr, &no_sigs),
                        ] {
                            if r != 0 { rc = r; break; }
                        }
                        if rc == 0 {
                            rc = posix_spawn(&mut pid, self.exe.as_ptr(), &fa, &attr, argv.as_ptr(), envp);
                        }
                        posix_spawnattr_destroy(&mut attr);
                    }
                }
                posix_spawn_file_actions_destroy(&mut fa);
            }
            close(h_sv1);
            rc
        };
        if rc != 0 {
            unsafe { close(sv[0]); }
            return Err(format!("posix_spawn: error {rc}"));
        }
        Ok(Standby { pid, sock: sv[0] })
    }
}

impl Drop for StandbyPool {
    fn drop(&mut self) {
        // SAFETY: these are the original mapping and descriptor. Child mappings are independent.
        unsafe {
            munmap(self.base, self.cap);
            close(self.shm_fd);
        }
    }
}

/// A pre-spawned `pon __standby` process waiting for code and fds.
pub struct Standby {
    pid: c_int,
    sock: c_int,
}

impl Standby {
    /// Emit `p` straight into `pool`'s shared buffer and wake this standby process.
    /// Must only be called when no previous standby child is still reading `pool`.
    pub fn launch(
        mut self, pool: &mut StandbyPool, p: &Program, io: Stdio, cwd_fd: RawFd, process: &[u8],
    ) -> Result<(i32, std::time::Duration), String> {
        let t = std::time::Instant::now();
        let l = Layout::new_for(p, 0, Platform::host())?;
        // After the program, the other process finds where addresses stand that it must fill in.
        let links = l.links();
        let payload = l.total + links.len() * 4;
        let len = payload + process.len();
        if len > pool.cap {
            return Err("program exceeds standby capacity".into());
        }
        let imports = imports()?;
        // SAFETY: `pool.base` is mapped RW for `pool.cap` bytes and no child reads it now.
        let buf = unsafe { std::slice::from_raw_parts_mut(pool.base as *mut u8, len) };
        // Clear bytes that a prior run may have touched so NUL terminators and padding are zero.
        let dirty = pool.written.min(len);
        if dirty > 0 { buf[..dirty].fill(0); }
        pool.written = pool.written.max(len);
        l.emit(buf)?;
        for (slot, i) in buf[l.got..l.tables()].chunks_exact_mut(8).zip(&l.imports) {
            slot.copy_from_slice(&imports[i.index()].to_le_bytes());
        }
        for (to, at) in buf[l.total..].chunks_exact_mut(4).zip(&links) { to.copy_from_slice(&at.to_le_bytes()) }
        buf[payload..].copy_from_slice(process);
        let link_time = t.elapsed();
        let mut launch = LaunchMsg { writable: l.writable, start: l.start, got: l.got, lines: l.lines, total: l.total, links: links.len(), process: process.len() };
        let c_len = (size_of::<CmsgHdr>() + 4 * 4) as u32;
        let mut ctrl = Control4 {
            hdr: CmsgHdr { len: c_len, level: SOL_SOCKET, kind: SCM_RIGHTS },
            fds: [io.stdin, io.stdout, io.stderr, cwd_fd],
        };
        let mut iov = IoVec { base: (&raw mut launch).cast(), len: size_of::<LaunchMsg>() };
        let msg = MsgHdr {
            name: null_mut(), namelen: 0, iov: &mut iov, iovlen: 1,
            control: (&raw mut ctrl).cast(), controllen: c_len, flags: 0,
        };
        loop {
            // SAFETY: the launch record and four borrowed descriptors live through
            // sendmsg. The last write to the mapping precedes this handoff.
            let n = unsafe { sendmsg(self.sock, &msg, 0) };
            if n == size_of::<LaunchMsg>() as isize { break; }
            if n < 0 && Error::last_os_error().raw_os_error() == Some(EINTR) { continue; }
            return Err(os_error("standby sendmsg"));
        }
        let pid = self.pid;
        let sock = self.sock;
        self.pid = 0;
        self.sock = -1;
        // Should somebody have stopped it while it waited, it goes on now.
        // SAFETY: ownership was taken out of self above. Drop cannot close or reap twice.
        unsafe { close(sock); kill(pid, SIGCONT); }
        Ok((pid, link_time))
    }
}

// Darwin RLIM_NLIMITS. Each entry is a soft and hard limit. The final bit
// mask is zero on direct runs, which already inherit the caller's limits.
const LIMITS: usize = 9;
const LIMIT_BYTES: usize = LIMITS * 16;

fn limits() -> Option<[u8; LIMIT_BYTES]> {
    let mut bytes = [0; LIMIT_BYTES];
    for (n, pair) in bytes.chunks_exact_mut(16).enumerate() {
        let mut r = RLimit { cur: 0, max: 0 };
        // SAFETY: a writable Darwin rlimit for each resource number.
        if unsafe { getrlimit(n as i32, &mut r) } != 0 { return None; }
        pair[..8].copy_from_slice(&r.cur.to_le_bytes());
        pair[8..].copy_from_slice(&r.max.to_le_bytes());
    }
    Some(bytes)
}

pub fn append_limits(process: &mut Vec<u8>) {
    // If querying fails, require a client launch to preserve the actual limits.
    process.extend(limits().unwrap_or([255; LIMIT_BYTES]));
    let flags = if has_inherited_fds() { FORCE_CLIENT } else { 0u16 };
    process.extend(flags.to_le_bytes());
}

fn limit(pair: &[u8]) -> RLimit {
    RLimit { cur: u64::from_le_bytes(pair[..8].try_into().unwrap()),
             max: u64::from_le_bytes(pair[8..].try_into().unwrap()) }
}

/// Those that `append_limits` put there and which of them the daemon will set.
pub fn limits_of(process: &[u8]) -> &[u8] { &process[process.len().saturating_sub(LIMIT_BYTES + 2)..] }

/// Called only by the daemon, after it has raised its descriptor limit.
/// Mark differences for the runner. Avoid trying to raise a hard limit or
/// resize the stack of an already running process.
pub fn prepare_limits(process: &mut [u8]) -> bool {
    static OWN: OnceLock<Option<[u8; LIMIT_BYTES]>> = OnceLock::new();
    let Some(own) = OWN.get_or_init(limits) else { return false };
    let Some((payload, mask)) = process.split_last_chunk_mut::<2>() else { return false };
    if u16::from_le_bytes(*mask) & FORCE_CLIENT != 0 {
        *mask = 0u16.to_le_bytes();
        return false;
    }
    let Some((_, wanted)) = payload.split_last_chunk::<LIMIT_BYTES>() else { return false };
    let mut changes = 0u16;
    if wanted != own {
        for (n, (a, b)) in own.chunks_exact(16).zip(wanted.chunks_exact(16)).enumerate() {
            if a == b { continue; }
            let (old, new) = (limit(a), limit(b));
            if n == 3 || new.max > old.max || new.cur > old.cur { return false; }
            changes |= 1 << n;
        }
    }
    *mask = changes.to_le_bytes();
    true
}

/// Only in the single-threaded child. Both pointer tables and the bytes they
/// reference must remain live through libc exit. Never change the daemon's environment.
unsafe fn install_process(data: &[u8]) {
    if data.is_empty() { return }
    let Some((data, changes)) = data.split_last_chunk::<2>() else { unsafe { _exit(126) } };
    let Some((data, limits)) = data.split_last_chunk::<LIMIT_BYTES>() else { unsafe { _exit(126) } };
    let mut changes = u16::from_le_bytes(*changes) & !FORCE_CLIENT;
    while changes != 0 {
        let n = changes.trailing_zeros() as usize;
        changes &= changes - 1;
        if n >= LIMITS { unsafe { _exit(126) } }
        let r = limit(&limits[n * 16..][..16]);
        // SAFETY: only change this runner's limits, before transferring control.
        if unsafe { setrlimit(n as i32, &r) } != 0 { unsafe { _exit(126) } }
    }
    let Some((bytes, end)) = data.split_last_chunk::<4>() else { unsafe { _exit(126) } };
    let Some((bytes, mask)) = bytes.split_last_chunk::<2>() else { unsafe { _exit(126) } };
    let split = u32::from_le_bytes(*end) as usize;
    if split < 2 || split > bytes.len() || bytes[split-1] != 0 || bytes[split-2] != 0 || bytes.last() != Some(&0) {
        unsafe { _exit(126) }
    }
    let table = |mut b: &[u8]| {
        let mut pointers = vec![];
        while let Some(i) = b.iter().position(|&c| c == 0) {
            pointers.push(b.as_ptr().cast_mut().cast::<c_char>());
            b = &b[i+1..];
        }
        pointers.push(null_mut());
        pointers.leak().as_mut_ptr()
    };
    unsafe {
        umask(u16::from_le_bytes(*mask));
        *_NSGetArgv() = table(&bytes[..split-1]);
        *_NSGetEnviron() = table(&bytes[split..]);
    }
}

/// Entry point of a pre-spawned `pon __standby` runner process.
/// Receives linked code via fd 4 (shared mapping) and stdio+cwd via fd 3,
/// copies the image into private RX memory, drops all daemon fds/mappings,
/// resets signals, and runs `start()` through libc `exit`.
pub fn standby_main() -> ! {
    // SAFETY: the paired launcher passes its private control socket and shared file
    // as 3 and 4. Layout supplies page boundaries, aligned in-image links and a C ABI
    // entry point. After the message the parent leaves the bytes alone until exit.
    // Copy to a separate mapping before patching, protecting and executing it.
    unsafe {
        let src = mmap(null_mut(), STANDBY_CAP, PROT_READ, MAP_SHARED, 4, 0);
        close(4);
        if src as isize == -1 { _exit(126); }
        // The heap's state comes after the program, on pages that nothing was written to.
        let code = mmap(null_mut(), STANDBY_CAP + HEAP_SIZE + PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE_ANON, -1, 0);
        if code as isize == -1 { _exit(126); }
        // Pre-fault the first 512 KB off the hot path so copying code takes ~15 us.
        let mut off = 0usize;
        while off < 512 * 1024 {
            *(code as *mut u8).add(off) = 0;
            off += PAGE;
        }

        let mut launch: LaunchMsg = std::mem::zeroed();
        let mut ctrl: Control4 = std::mem::zeroed();
        let mut iov = IoVec { base: (&raw mut launch).cast(), len: size_of::<LaunchMsg>() };
        let mut msg = MsgHdr {
            name: null_mut(), namelen: 0, iov: &mut iov, iovlen: 1,
            control: (&raw mut ctrl).cast(), controllen: size_of::<Control4>() as u32, flags: 0,
        };
        loop {
            let n = recvmsg(3, &mut msg, 0);
            if n == size_of::<LaunchMsg>() as isize { break; }
            if n < 0 && Error::last_os_error().raw_os_error() == Some(EINTR) { continue; }
            _exit(0);
        }
        close(3);
        if (msg.controllen as usize) < size_of::<CmsgHdr>() + 16 { _exit(126); }
        let total = launch.total;
        let payload = total + launch.links * 4;
        if payload + launch.process > STANDBY_CAP { _exit(126); }
        std::ptr::copy_nonoverlapping(src as *const u8, code as *mut u8, total);
        for i in 0..launch.links {
            let at = *(src as *const u8).add(total).cast::<u32>().add(i);
            *(code as *mut u8).add(at as usize).cast::<u64>() += code as u64;
        }
        let process = std::slice::from_raw_parts(src.byte_add(payload).cast::<u8>(), launch.process).to_vec();
        install_process(&process);
        munmap(src, STANDBY_CAP);
        if mprotect(code, launch.got, PROT_READ | PROT_EXEC) != 0
            || mprotect((code as *mut u8).add(launch.got).cast(), launch.writable - launch.got, PROT_READ) != 0
        {
            _exit(126);
        }
        sys_icache_invalidate(code, launch.lines);
        let fds = ctrl.fds;
        let ok = fchdir(fds[3]) == 0
            && dup2(fds[0], 0) >= 0
            && dup2(fds[1], 1) >= 0
            && dup2(fds[2], 2) >= 0;
        for fd in fds { if fd > 2 { close(fd); } }
        if !ok { _exit(126); }
        // Restore signals (Rust std startup ignores SIGPIPE before main).
        for sig in 1..32 { signal(sig, 0); }
        sigprocmask(SIG_SETMASK, &0, null_mut());
        let start: extern "C" fn() -> c_int = std::mem::transmute((code as *const u8).add(launch.start));
        exit(start())
    }
}

const SIGKILL: c_int = 9;
const SIGCONT: c_int = 19;

impl Drop for Standby {
    fn drop(&mut self) {
        // SAFETY: only an unconsumed standby still owns the socket and unreaped child.
        if self.sock >= 0 { unsafe { close(self.sock); } }
        // It runs nothing yet. Asking it to end is not enough: it may have been stopped.
        if self.pid > 0 {
            unsafe { kill(self.pid, SIGKILL); }
            let _ = wait(self.pid);
        }
    }
}

/// Whether the current process has any open descriptor >= 3 without `FD_CLOEXEC`.
fn has_inherited_fds() -> bool {
    const PROC_PIDLISTFDS: c_int = 1;
    let mut list = [[0i32; 2]; 512];
    let size = std::mem::size_of_val(&list) as c_int;
    // SAFETY: proc_pidinfo writes at most `size` bytes; fcntl(F_GETFD) is read-only.
    unsafe {
        let got = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, list.as_mut_ptr().cast(), size);
        if got <= 0 || got >= size { return true; }
        for &[fd, _] in &list[..got as usize / 8] {
            if fd >= 3 {
                let flags = fcntl(fd, F_GETFD, 0);
                if flags >= 0 && flags & FD_CLOEXEC == 0 { return true; }
            }
        }
        false
    }
}

/// Close every descriptor from `first` on that has `FD_CLOEXEC` set,
/// matching `execve` while keeping caller-inherited descriptors open.
unsafe fn close_cloexec_from(first: c_int) {
    const PROC_PIDLISTFDS: c_int = 1;
    let mut list = [[0i32; 2]; 1024];
    let size = std::mem::size_of_val(&list) as c_int;
    // SAFETY: called in the single-threaded child right after fork.
    unsafe {
        loop {
            let got = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, list.as_mut_ptr().cast(), size);
            if got <= 0 {
                for fd in first..getdtablesize().min(65536) {
                    let flags = fcntl(fd, F_GETFD, 0);
                    if flags >= 0 && flags & FD_CLOEXEC != 0 { close(fd); }
                }
                return;
            }
            let mut closed = 0;
            for &[fd, _] in &list[..got as usize / 8] {
                if fd >= first {
                    let flags = fcntl(fd, F_GETFD, 0);
                    if flags >= 0 && flags & FD_CLOEXEC != 0 && close(fd) == 0 {
                        closed += 1;
                    }
                }
            }
            if got < size { return; }
            if closed == 0 {
                for fd in first..getdtablesize().min(65536) {
                    let flags = fcntl(fd, F_GETFD, 0);
                    if flags >= 0 && flags & FD_CLOEXEC != 0 { close(fd); }
                }
                return;
            }
        }
    }
}

/// Close every descriptor from `first` on, asking the kernel which are open:
/// the highest possible number can be in the millions.
unsafe fn close_from(first: c_int) {
    const PROC_PIDLISTFDS: c_int = 1;
    let mut list = [[0i32; 2]; 512]; // struct proc_fdinfo: number, type
    let size = std::mem::size_of_val(&list) as c_int;
    // SAFETY: the kernel writes at most `size` bytes.
    unsafe {
        loop {
            let got = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, list.as_mut_ptr().cast(), size);
            if got <= 0 {
                (first..getdtablesize().min(65536)).for_each(|fd| {
                    close(fd);
                });
                return;
            }
            let mut closed = 0;
            for [fd, _] in &list[..got as usize / 8] {
                closed += (*fd >= first && close(*fd) == 0) as i32;
            }
            if got < size || closed == 0 {
                return;
            }
        }
    }
}

struct Fd(c_int);
impl Fd {
    fn new(fd: c_int) -> Option<Fd> {
        (fd >= 0).then_some(Fd(fd))
    }
}
impl Drop for Fd {
    fn drop(&mut self) {
        // SAFETY: this descriptor is owned by self.
        unsafe { close(self.0) };
    }
}

/// Wait for a pid from `spawn`. Fails if the pid was already waited for, or if
/// this process ignores SIGCHLD, which makes the kernel discard exit codes.
pub fn wait(pid: i32) -> Result<Exit, String> {
    if pid <= 0 {
        return Err(format!("{pid} is not a pid from spawn")); // waitpid would wait for any child
    }
    let mut status = 0;
    loop {
        // SAFETY: `status` is writable.
        if unsafe { waitpid(pid, &mut status, 0) } == pid {
            let signal = status & 0x7f;
            return Ok(if signal == 0 { Exit::Code(status >> 8 & 0xff) } else { Exit::Signal(signal) });
        }
        if Error::last_os_error().raw_os_error() != Some(EINTR) {
            return Err(os_error("waitpid"));
        }
    }
}
