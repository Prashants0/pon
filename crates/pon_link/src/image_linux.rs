//! Runs a program straight from memory in a forked child or standby process (Linux).
use crate::layout::Layout;
use pon_ir::{HEAP_SIZE, Import, Platform, Program};
const PAGE: usize = Platform::host().page_size();
use std::ffi::{CString, c_char, c_int, c_long, c_uint, c_void};
use std::io::Error;
use std::mem::size_of;
use std::os::fd::RawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::ptr::null_mut;
use std::sync::OnceLock;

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
#[repr(C, align(8))]
struct Control4 { hdr: CmsgHdr, fds: [c_int; 4] }

#[repr(C)]
#[derive(Clone, Copy)]
struct LaunchMsg { writable: usize, start: usize, got: usize, imports: usize, lines: usize, total: usize, links: usize, process: usize }

#[repr(C)]
struct RLimit { cur: u64, max: u64 }

#[repr(C)]
#[derive(Clone, Copy)]
struct SigSet { bits: [u64; 16] }

unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, offset: i64) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn fork() -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn kill(pid: c_int, signal: c_int) -> c_int;
    fn exit(code: c_int) -> !;
    fn _exit(code: c_int) -> !;
    fn fflush(file: *mut c_void) -> c_int;
    fn signal(sig: c_int, handler: usize) -> usize;
    fn sigprocmask(how: c_int, set: *const SigSet, old: *mut SigSet) -> c_int;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn dup2(from: c_int, to: c_int) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn fchdir(fd: c_int) -> c_int;
    fn socketpair(domain: c_int, kind: c_int, proto: c_int, sv: *mut c_int) -> c_int;
    fn sendmsg(s: c_int, m: *const MsgHdr, flags: c_int) -> isize;
    fn recvmsg(s: c_int, m: *mut MsgHdr, flags: c_int) -> isize;
    fn ftruncate(fd: c_int, length: i64) -> c_int;
    fn getrlimit(what: c_int, r: *mut RLimit) -> c_int;
    fn setrlimit(what: c_int, r: *const RLimit) -> c_int;
    fn umask(mask: c_uint) -> c_uint;
    fn syscall(num: c_long, ...) -> c_long;
    static mut environ: *mut *mut c_char;
}

const PROT_READ: c_int = 1;
const PROT_WRITE: c_int = 2;
const PROT_EXEC: c_int = 4;
const MAP_SHARED: c_int = 0x01;
const MAP_PRIVATE_ANON: c_int = 0x22;
const AF_UNIX: c_int = 1;
const SOCK_STREAM: c_int = 1;
const SOL_SOCKET: c_int = 1;
const SCM_RIGHTS: c_int = 1;
const RTLD_DEFAULT: *mut c_void = null_mut();
const RTLD_LAZY_GLOBAL: c_int = 0x101;
const F_GETFD: c_int = 1;
const F_SETFD: c_int = 2;
const FD_CLOEXEC: c_int = 1;
const FORCE_CLIENT: u16 = 1 << 15;
const F_DUPFD_CLOEXEC: c_int = 1030;
#[cfg(target_arch = "aarch64")]
const O_DIRECTORY: c_int = 0x4000;
#[cfg(target_arch = "x86_64")]
const O_DIRECTORY: c_int = 0x10000;
const O_DIR_CLOEXEC: c_int = O_DIRECTORY | 0x80000;
/// `O_RDWR | O_CLOEXEC | O_TMPFILE` (fallback if `memfd_create` returns `ENOSYS`).
const O_TMPFILE_RDWR_CLOEXEC: c_int = 2 | 0x80000 | 0x400000 | O_DIRECTORY;
const SIG_SETMASK: c_int = 2;
const EINTR: i32 = 4;
const ENOSYS: i32 = 38;
const RLIMIT_FSIZE: c_int = 1;
const RLIMIT_NOFILE: c_int = 7;
const SIGKILL: c_int = 9;
const SIGCONT: c_int = 18;
/// Linux `memfd_create` syscall number (available since Linux 3.17).
#[cfg(target_arch = "aarch64")]
const SYS_MEMFD_CREATE: c_long = 279;
#[cfg(target_arch = "x86_64")]
const SYS_MEMFD_CREATE: c_long = 319;
const MFD_CLOEXEC: c_uint = 1;
/// Linux generic syscall `close_range` (available since Linux 5.9 on all architectures).
const SYS_CLOSE_RANGE: c_long = 436;
/// Capacity of the shared code transfer buffer used by pre-spawned standby runners.
const STANDBY_CAP: usize = 8 * 1024 * 1024;

#[inline]
unsafe fn icache_invalidate(start: *mut c_void, len: usize) {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let mut ctr: u64;
        std::arch::asm!("mrs {}, ctr_el0", out(reg) ctr, options(nomem, nostack, preserves_flags));
        let dline = 4usize << ((ctr >> 16) & 0xf);
        let iline = 4usize << (ctr & 0xf);
        let s = start as usize;
        let e = s + len;
        let mut a = s & !(dline - 1);
        while a < e {
            std::arch::asm!("dc cvau, {}", in(reg) a, options(nostack, preserves_flags));
            a += dline;
        }
        std::arch::asm!("dsb ish", options(nostack, preserves_flags));
        let mut a = s & !(iline - 1);
        while a < e {
            std::arch::asm!("ic ivau, {}", in(reg) a, options(nostack, preserves_flags));
            a += iline;
        }
        std::arch::asm!("dsb ish", "isb", options(nostack, preserves_flags));
    }
    #[cfg(not(target_arch = "aarch64"))]
    let _ = (start, len);
}

pub struct Image {
    base: *mut c_void,
    len: usize,
    start: usize,
    process: Vec<u8>,
}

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

/// Resolve one import on demand via `dlsym`, caching every lookup so missing
/// symbols that a program does not use never break `pon run` / `pon test`.
fn resolve_import(imp: Import) -> Result<u64, String> {
    static LIBM: OnceLock<usize> = OnceLock::new();
    static CACHE: [OnceLock<Option<u64>>; Import::ALL.len()] = [const { OnceLock::new() }; Import::ALL.len()];
    let sym = imp.symbol_for(Platform::host());
    if sym.is_empty() { return Ok(0); }
    let addr = *CACHE[imp.index()].get_or_init(|| {
        // Ensure libm symbols are globally visible even if the binary was linked with --as-needed.
        let libm = *LIBM.get_or_init(|| unsafe { dlopen(c"libm.so.6".as_ptr(), RTLD_LAZY_GLOBAL) } as usize) as *mut c_void;
        if imp.is_pthread() {
            static PTHREAD: OnceLock<usize> = OnceLock::new();
            // SAFETY: a constant, terminated library name. Keep the handle for the process lifetime.
            PTHREAD.get_or_init(|| unsafe { dlopen(c"libpthread.so.0".as_ptr(), RTLD_LAZY_GLOBAL) } as usize);
        }
        let name = CString::new(sym).unwrap();
        let mut ptr = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) };
        if ptr.is_null() && !libm.is_null() {
            ptr = unsafe { dlsym(libm, name.as_ptr()) };
        }
        (!ptr.is_null()).then_some(ptr as u64)
    });
    match addr {
        Some(a) => Ok(a),
        None if imp.is_weak_linux() => Ok(0),
        None => Err(format!("libc/libm has no {sym}")),
    }
}

impl Image {
    pub fn load(p: &Program) -> Result<Image, String> {
        let l = Layout::new_for(p, 0, Platform::host())?;
        let mut addrs = Vec::with_capacity(l.imports.len());
        for &imp in &l.imports {
            addrs.push(resolve_import(imp)?);
        }
        Self::map(l.start, l.got, l.writable, l.total, l.heap, l.links(), |buf| {
            l.emit(buf)?;
            for (slot, addr) in buf[l.got..l.tables()].chunks_exact_mut(8).zip(&addrs) {
                slot.copy_from_slice(&addr.to_le_bytes());
            }
            Ok(())
        })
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

    pub fn unpack(data: &[u8]) -> Result<Image, String> {
        let bad = "invalid program image";
        let page = Platform::host().page_size();
        let (bytes, trailer) = data.split_last_chunk::<48>().ok_or(bad)?;
        let [start, got, tables, writable, total, heap] = std::array::from_fn(|i| {
            usize::from_le_bytes(trailer[i * 8..][..8].try_into().unwrap())
        });
        if start >= got || got > tables || tables > writable || writable > total || writable % page != 0 || total > bytes.len()
            || got % page != 0 || total % page != 0 || tables % 8 != 0 || bytes.len() % 4 != 0
            || ![0, PAGE, HEAP_SIZE, HEAP_SIZE + PAGE].contains(&heap) { return Err(bad.into()); }
        let links = bytes[total..].chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let mut addrs = Vec::with_capacity((tables - got) / 8);
        for slot in bytes[got..tables].chunks_exact(8) {
            let index = usize::from_le_bytes(slot.try_into().unwrap());
            let imp = *Import::ALL.get(index).ok_or(bad)?;
            addrs.push(resolve_import(imp)?);
        }
        Self::map(start, got, writable, total, heap, links, |buf| {
            buf[..total].copy_from_slice(&bytes[..total]);
            for (slot, addr) in buf[got..tables].chunks_exact_mut(8).zip(&addrs) {
                slot.copy_from_slice(&addr.to_le_bytes());
            }
            Ok(())
        })
    }

    fn map(start: usize, got: usize, writable: usize, total: usize, heap: usize, links: impl IntoIterator<Item = u32>,
           emit: impl FnOnce(&mut [u8]) -> Result<(), String>) -> Result<Image, String> {
        let len = total.checked_add(heap).ok_or("program too large")?;
        let base = unsafe { mmap(null_mut(), len, PROT_READ | PROT_WRITE, MAP_PRIVATE_ANON, -1, 0) };
        if base as isize == -1 {
            return Err(os_error("mmap"));
        }
        let image = Image { base, len, start, process: vec![] };
        let buf = unsafe { std::slice::from_raw_parts_mut(base as *mut u8, len) };
        emit(buf)?;
        for at in links {
            let word = buf.get_mut(at as usize..at as usize + 8).ok_or("invalid image relocation")?;
            let offset = u64::from_le_bytes((&*word).try_into().unwrap());
            word.copy_from_slice(&((base as u64).wrapping_add(offset)).to_le_bytes());
        }
        unsafe {
            // `got` and `writable` are aligned to 64 KB, a multiple of every Linux page size (4K/16K/64K).
            if mprotect(base, got, PROT_READ | PROT_EXEC) != 0
                || mprotect(base.byte_add(got), writable - got, PROT_READ) != 0
            {
                return Err(os_error("cannot make memory executable"));
            }
            icache_invalidate(base, got);
        }
        Ok(image)
    }

    pub fn set_process(&mut self, data: &[u8]) { self.process = data.to_vec(); }

    pub fn spawn(&self, io: Stdio, cwd: &std::path::Path) -> Result<i32, String> {
        let path = CString::new(cwd.as_os_str().as_bytes()).map_err(|_| "directory name contains a NUL byte")?;
        let dir = Fd::new(unsafe { open(path.as_ptr(), O_DIR_CLOEXEC) })
            .ok_or_else(|| os_error(&format!("cannot enter directory {}", cwd.display())))?;
        self.spawn_with_dir(io, None, &dir, false)
    }

    /// Like `spawn`, but preserves caller-inherited descriptors (those without `FD_CLOEXEC`),
    /// matching `execve`. Used for direct and client-side `pon run`.
    pub fn spawn_local(&self, io: Stdio, cwd: &std::path::Path) -> Result<i32, String> {
        let path = CString::new(cwd.as_os_str().as_bytes()).map_err(|_| "directory name contains a NUL byte")?;
        let dir = Fd::new(unsafe { open(path.as_ptr(), O_DIR_CLOEXEC) })
            .ok_or_else(|| os_error(&format!("cannot enter directory {}", cwd.display())))?;
        self.spawn_with_dir(io, None, &dir, true)
    }

    pub fn spawn_at(&self, io: Stdio, cwd_fd: RawFd) -> Result<i32, String> {
        let dir = Fd::new(unsafe { fcntl(cwd_fd, F_DUPFD_CLOEXEC, FREE_FD) })
            .ok_or_else(|| os_error(&format!("cannot use descriptor {cwd_fd} as cwd")))?;
        self.spawn_with_dir(io, None, &dir, false)
    }

    pub fn spawn_reporting(&self, io: Stdio, report: RawFd, cwd_fd: Option<RawFd>, _: u64) -> Result<i32, String> {
        let dir = match cwd_fd {
            Some(fd) => Fd::new(unsafe { fcntl(fd, F_DUPFD_CLOEXEC, FREE_FD) })
                .ok_or_else(|| os_error(&format!("cannot use descriptor {fd} as cwd")))?,
            None => Fd::new(unsafe { open(c".".as_ptr(), O_DIR_CLOEXEC) })
                .ok_or_else(|| os_error("cannot enter directory ."))?,
        };
        self.spawn_with_dir(io, Some(report), &dir, false)
    }

    fn spawn_with_dir(&self, io: Stdio, report: Option<RawFd>, dir: &Fd, keep_inherited: bool) -> Result<i32, String> {
        let copy = |fd: RawFd, name: &str| {
            Fd::new(unsafe { fcntl(fd, F_DUPFD_CLOEXEC, FREE_FD) })
                .ok_or_else(|| os_error(&format!("cannot use descriptor {fd} as {name}")))
        };
        let mut fds = vec![copy(io.stdin, "stdin")?, copy(io.stdout, "stdout")?, copy(io.stderr, "stderr")?];
        if let Some(fd) = report { fds.push(copy(fd, "report")?) }
        unsafe {
            fflush(null_mut());
            let all = SigSet { bits: [!0u64; 16] };
            let mut old_mask = SigSet { bits: [0; 16] };
            sigprocmask(SIG_SETMASK, &all, &mut old_mask);
            let pid = fork();
            if pid == 0 {
                self.run_child(dir, &fds, keep_inherited);
            }
            let result = if pid < 0 { Err(os_error("fork")) } else { Ok(pid) };
            sigprocmask(SIG_SETMASK, &old_mask, null_mut());
            result
        }
    }

    unsafe fn run_child(&self, dir: &Fd, fds: &[Fd], keep_inherited: bool) -> ! {
        unsafe {
            for sig in 1..64 {
                signal(sig, 0);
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
            let none = SigSet { bits: [0; 16] };
            sigprocmask(SIG_SETMASK, &none, null_mut());
            let (argc, argv) = install_process(&self.process);
            let start: extern "C" fn(c_int, *mut *mut c_char) -> c_int = std::mem::transmute(self.base.byte_add(self.start));
            exit(start(argc, argv))
        }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe { munmap(self.base, self.len) };
    }
}

pub struct StandbyPool {
    exe: std::path::PathBuf,
    shm_fd: c_int,
    base: *mut c_void,
    cap: usize,
    written: usize,
}
unsafe impl Send for StandbyPool {}

impl StandbyPool {
    pub fn new(exe: &std::path::Path, tmp_dir: &std::path::Path) -> Result<StandbyPool, String> {
        let mut lim = RLimit { cur: 0, max: 0 };
        if unsafe { getrlimit(RLIMIT_FSIZE, &mut lim) } == 0 && lim.cur < STANDBY_CAP as u64 {
            return Err("file size limit too small for standby pool".into());
        }
        let mut raw_fd = unsafe { syscall(SYS_MEMFD_CREATE, c"pon-shm".as_ptr(), MFD_CLOEXEC) as c_int };
        if raw_fd < 0 && Error::last_os_error().raw_os_error() == Some(ENOSYS) {
            let cdir = CString::new(tmp_dir.as_os_str().as_bytes()).map_err(|_| "tmp path contains NUL")?;
            raw_fd = unsafe { open(cdir.as_ptr(), O_TMPFILE_RDWR_CLOEXEC, 0o600 as c_int) };
        }
        if raw_fd < 0 { return Err(os_error("memfd_create")); }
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
        Ok(StandbyPool { exe: exe.to_path_buf(), shm_fd, base, cap: STANDBY_CAP, written: 0 })
    }

    pub fn prepare(&self) -> Result<Standby, String> {
        let mut sv = [-1; 2];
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
        let shm_fd = self.shm_fd;
        let mut cmd = std::process::Command::new(&self.exe);
        cmd.arg("__standby");
        // SAFETY: async-signal-safe dup2/signal calls in pre_exec before execve.
        unsafe {
            cmd.pre_exec(move || {
                if dup2(h_sv1, 3) < 0 || dup2(shm_fd, 4) < 0 {
                    return Err(Error::last_os_error());
                }
                for sig in 1..64 { signal(sig, 0); }
                let none = SigSet { bits: [0; 16] };
                sigprocmask(SIG_SETMASK, &none, null_mut());
                Ok(())
            });
        }
        let res = cmd.spawn();
        unsafe { close(h_sv1); }
        match res {
            Ok(child) => Ok(Standby { pid: child.id() as c_int, sock: sv[0] }),
            Err(e) => {
                unsafe { close(sv[0]); }
                Err(format!("spawn standby: {e}"))
            }
        }
    }
}

impl Drop for StandbyPool {
    fn drop(&mut self) {
        unsafe {
            munmap(self.base, self.cap);
            close(self.shm_fd);
        }
    }
}

pub struct Standby {
    pid: c_int,
    sock: c_int,
}

impl Standby {
    pub fn launch(
        mut self, pool: &mut StandbyPool, p: &Program, io: Stdio, cwd_fd: RawFd, process: &[u8],
    ) -> Result<(i32, std::time::Duration), String> {
        let t = std::time::Instant::now();
        let l = Layout::new_for(p, 0, Platform::host())?;
        let links = l.links();
        let payload = l.total + links.len() * 4;
        let len = payload + process.len();
        if len > pool.cap {
            return Err("program exceeds standby capacity".into());
        }
        let buf = unsafe { std::slice::from_raw_parts_mut(pool.base as *mut u8, len) };
        let dirty = pool.written.min(len);
        if dirty > 0 { buf[..dirty].fill(0); }
        pool.written = pool.written.max(len);
        l.emit(buf)?;
        // Store import indices; `standby_main` resolves them in its own ASLR address space.
        for (slot, i) in buf[l.got..l.got + l.imports.len() * 8].chunks_exact_mut(8).zip(&l.imports) {
            slot.copy_from_slice(&(i.index() as u64).to_le_bytes());
        }
        for (to, at) in buf[l.total..].chunks_exact_mut(4).zip(&links) { to.copy_from_slice(&at.to_le_bytes()); }
        buf[payload..].copy_from_slice(process);
        let link_time = t.elapsed();
        let mut launch = LaunchMsg {
            writable: l.writable, start: l.start, got: l.got, imports: l.imports.len(), lines: l.lines,
            total: l.total, links: links.len(), process: process.len(),
        };
        let c_len = size_of::<CmsgHdr>() + 4 * 4;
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
            let n = unsafe { sendmsg(self.sock, &msg, 0) };
            if n == size_of::<LaunchMsg>() as isize { break; }
            if n < 0 && Error::last_os_error().raw_os_error() == Some(EINTR) { continue; }
            return Err(os_error("standby sendmsg"));
        }
        let pid = self.pid;
        let sock = self.sock;
        self.pid = 0;
        self.sock = -1;
        unsafe { close(sock); kill(pid, SIGCONT); }
        Ok((pid, link_time))
    }
}

// Linux RLIM_NLIMITS. Each entry is a soft and hard limit. The final bit
// mask is zero on direct runs, which already inherit the caller's limits.
const LIMITS: usize = 16;
const LIMIT_BYTES: usize = LIMITS * 16;

fn limits() -> Option<[u8; LIMIT_BYTES]> {
    let mut bytes = [0; LIMIT_BYTES];
    for (n, pair) in bytes.chunks_exact_mut(16).enumerate() {
        let mut r = RLimit { cur: 0, max: 0 };
        if unsafe { getrlimit(n as i32, &mut r) } != 0 { return None; }
        pair[..8].copy_from_slice(&r.cur.to_le_bytes());
        pair[8..].copy_from_slice(&r.max.to_le_bytes());
    }
    Some(bytes)
}

pub fn append_limits(process: &mut Vec<u8>) {
    process.extend(limits().unwrap_or([255; LIMIT_BYTES]));
    let flags = if has_inherited_fds() { FORCE_CLIENT } else { 0u16 };
    process.extend(flags.to_le_bytes());
}

fn limit(pair: &[u8]) -> RLimit {
    RLimit {
        cur: u64::from_le_bytes(pair[..8].try_into().unwrap()),
        max: u64::from_le_bytes(pair[8..].try_into().unwrap()),
    }
}

/// Those that `append_limits` put there and which of them the daemon will set.
pub fn limits_of(process: &[u8]) -> &[u8] { &process[process.len().saturating_sub(LIMIT_BYTES + 2)..] }

/// Called only by the daemon, after it has raised its descriptor limit.
/// Mark differences for the runner. Avoid trying to raise a hard limit or
/// resize the stack (RLIMIT_STACK = 3) of an already running process.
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
            if n == 3 || n == 15 || new.max > old.max || new.cur > old.cur { return false; }
            changes |= 1 << n;
        }
    }
    *mask = changes.to_le_bytes();
    true
}

/// Only in the single-threaded child. Installs `environ` and returns `(argc, argv)`.
unsafe fn install_process(data: &[u8]) -> (c_int, *mut *mut c_char) {
    if data.is_empty() {
        static EMPTY: [u8; 4] = *b"pon\0";
        let argv = vec![EMPTY.as_ptr().cast_mut().cast::<c_char>(), null_mut()];
        return (1, argv.leak().as_mut_ptr());
    }
    let Some((data, changes)) = data.split_last_chunk::<2>() else { unsafe { _exit(126) } };
    let Some((data, limits)) = data.split_last_chunk::<LIMIT_BYTES>() else { unsafe { _exit(126) } };
    let mut changes = u16::from_le_bytes(*changes) & !FORCE_CLIENT;
    while changes != 0 {
        let n = changes.trailing_zeros() as usize;
        changes &= changes - 1;
        if n >= LIMITS { unsafe { _exit(126) } }
        let r = limit(&limits[n * 16..][..16]);
        if unsafe { setrlimit(n as i32, &r) } != 0 { unsafe { _exit(126) } }
    }
    let Some((bytes, end)) = data.split_last_chunk::<4>() else { unsafe { _exit(126) } };
    let Some((bytes, mask)) = bytes.split_last_chunk::<2>() else { unsafe { _exit(126) } };
    let split = u32::from_le_bytes(*end) as usize;
    if split < 2 || split > bytes.len() || bytes[split - 1] != 0 || bytes[split - 2] != 0 || bytes.last() != Some(&0) {
        unsafe { _exit(126) }
    }
    let table = |mut b: &[u8]| -> (c_int, *mut *mut c_char) {
        let mut pointers = vec![];
        while let Some(i) = b.iter().position(|&c| c == 0) {
            pointers.push(b.as_ptr().cast_mut().cast::<c_char>());
            b = &b[i + 1..];
        }
        let n = pointers.len() as c_int;
        pointers.push(null_mut());
        (n, pointers.leak().as_mut_ptr())
    };
    let (argc, argv) = table(&bytes[..split - 1]);
    let (_, envp) = table(&bytes[split..]);
    unsafe {
        umask(u16::from_le_bytes(*mask) as c_uint);
        environ = envp;
    }
    (argc, argv)
}

pub fn standby_main() -> ! {
    unsafe {
        let src = mmap(null_mut(), STANDBY_CAP, PROT_READ, MAP_SHARED, 4, 0);
        close(4);
        if src as isize == -1 { _exit(126); }
        let code = mmap(null_mut(), STANDBY_CAP + HEAP_SIZE + PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE_ANON, -1, 0);
        if code as isize == -1 { _exit(126); }
        let mut off = 0usize;
        while off < 512 * 1024 {
            *(code as *mut u8).add(off) = 0;
            off += 4096;
        }

        let mut launch: LaunchMsg = std::mem::zeroed();
        let mut ctrl: Control4 = std::mem::zeroed();
        let mut iov = IoVec { base: (&raw mut launch).cast(), len: size_of::<LaunchMsg>() };
        let mut msg = MsgHdr {
            name: null_mut(), namelen: 0, iov: &mut iov, iovlen: 1,
            control: (&raw mut ctrl).cast(), controllen: size_of::<Control4>(), flags: 0,
        };
        loop {
            let n = recvmsg(3, &mut msg, 0);
            if n == size_of::<LaunchMsg>() as isize { break; }
            if n < 0 && Error::last_os_error().raw_os_error() == Some(EINTR) { continue; }
            _exit(0);
        }
        close(3);
        if msg.controllen < size_of::<CmsgHdr>() + 16 { _exit(126); }
        let total = launch.total;
        let payload = total + launch.links * 4;
        if payload + launch.process > STANDBY_CAP { _exit(126); }
        std::ptr::copy_nonoverlapping(src as *const u8, code as *mut u8, total);
        for k in 0..launch.imports {
            let slot = (code as *mut u8).add(launch.got + k * 8).cast::<u64>();
            let idx = *slot as usize;
            let Some(&imp) = Import::ALL.get(idx) else { _exit(126) };
            let Ok(addr) = resolve_import(imp) else { _exit(126) };
            *slot = addr;
        }
        for i in 0..launch.links {
            let at = *(src as *const u8).add(total).cast::<u32>().add(i);
            *(code as *mut u8).add(at as usize).cast::<u64>() += code as u64;
        }
        let process = std::slice::from_raw_parts(src.byte_add(payload).cast::<u8>(), launch.process).to_vec();
        let (argc, argv) = install_process(&process);
        munmap(src, STANDBY_CAP);
        if mprotect(code, launch.got, PROT_READ | PROT_EXEC) != 0
            || mprotect((code as *mut u8).add(launch.got).cast(), launch.writable - launch.got, PROT_READ) != 0
        {
            _exit(126);
        }
        icache_invalidate(code, launch.got);
        let fds = ctrl.fds;
        let ok = fchdir(fds[3]) == 0
            && dup2(fds[0], 0) >= 0
            && dup2(fds[1], 1) >= 0
            && dup2(fds[2], 2) >= 0;
        for fd in fds { if fd > 2 { close(fd); } }
        if !ok { _exit(126); }
        close_from(3);
        for sig in 1..64 { signal(sig, 0); }
        let none = SigSet { bits: [0; 16] };
        sigprocmask(SIG_SETMASK, &none, null_mut());
        let start: extern "C" fn(c_int, *mut *mut c_char) -> c_int = std::mem::transmute((code as *const u8).add(launch.start));
        exit(start(argc, argv))
    }
}

impl Drop for Standby {
    fn drop(&mut self) {
        if self.sock >= 0 { unsafe { close(self.sock); } }
        if self.pid > 0 {
            unsafe { kill(self.pid, SIGKILL); }
            let _ = wait(self.pid);
        }
    }
}

/// Whether the current process has any open descriptor >= 3 without `FD_CLOEXEC`.
fn has_inherited_fds() -> bool {
    if let Ok(entries) = std::fs::read_dir("/proc/self/fd") {
        for entry in entries.flatten() {
            if let Some(fd) = entry.file_name().to_str().and_then(|s| s.parse::<c_int>().ok()) {
                if fd >= 3 {
                    let flags = unsafe { fcntl(fd, F_GETFD, 0) };
                    if flags >= 0 && flags & FD_CLOEXEC == 0 { return true; }
                }
            }
        }
        return false;
    }
    let mut r = RLimit { cur: 0, max: 0 };
    let max = if unsafe { getrlimit(RLIMIT_NOFILE, &mut r) } == 0 { (r.cur as c_int).min(65536) } else { 4096 };
    for fd in 3..max {
        let flags = unsafe { fcntl(fd, F_GETFD, 0) };
        if flags >= 0 && flags & FD_CLOEXEC == 0 { return true; }
    }
    false
}

/// Close every descriptor from `first` on that has `FD_CLOEXEC` set,
/// matching `execve` while keeping caller-inherited descriptors open.
unsafe fn close_cloexec_from(first: c_int) {
    unsafe {
        if let Ok(entries) = std::fs::read_dir("/proc/self/fd") {
            let open: Vec<c_int> = entries.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
            for fd in open {
                if fd >= first {
                    let flags = fcntl(fd, F_GETFD, 0);
                    if flags >= 0 && flags & FD_CLOEXEC != 0 { close(fd); }
                }
            }
            return;
        }
        let mut r = RLimit { cur: 0, max: 0 };
        let max = if getrlimit(RLIMIT_NOFILE, &mut r) == 0 { (r.cur as c_int).min(65536) } else { 4096 };
        for fd in first..max {
            let flags = fcntl(fd, F_GETFD, 0);
            if flags >= 0 && flags & FD_CLOEXEC != 0 { close(fd); }
        }
    }
}

/// Close every descriptor from `first` on, working even when `/proc` is absent.
unsafe fn close_from(first: c_int) {
    unsafe {
        if syscall(SYS_CLOSE_RANGE, first as c_uint, u32::MAX as c_uint, 0 as c_uint) == 0 {
            return;
        }
        if let Ok(entries) = std::fs::read_dir("/proc/self/fd") {
            let open: Vec<c_int> = entries.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
            for fd in open { if fd >= first { close(fd); } }
            return;
        }
        let mut r = RLimit { cur: 0, max: 0 };
        let max = if getrlimit(RLIMIT_NOFILE, &mut r) == 0 { (r.cur as c_int).min(65536) } else { 4096 };
        for fd in first..max { close(fd); }
    }
}

struct Fd(c_int);
impl Fd {
    fn new(fd: c_int) -> Option<Fd> { (fd >= 0).then_some(Fd(fd)) }
}
impl Drop for Fd {
    fn drop(&mut self) { unsafe { close(self.0) }; }
}

pub fn wait(pid: i32) -> Result<Exit, String> {
    if pid <= 0 {
        return Err(format!("{pid} is not a pid from spawn"));
    }
    let mut status = 0;
    loop {
        if unsafe { waitpid(pid, &mut status, 0) } == pid {
            let signal = status & 0x7f;
            return Ok(if signal == 0 { Exit::Code(status >> 8 & 0xff) } else { Exit::Signal(signal) });
        }
        if Error::last_os_error().raw_os_error() != Some(EINTR) {
            return Err(os_error("waitpid"));
        }
    }
}
