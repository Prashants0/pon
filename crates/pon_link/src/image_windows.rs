//! Runs a program on Windows: as a file in a folder of our own, which goes when the program has ended.
use crate::fd::RawFd;
use pon_ir::{CompiledFn, Import, Program};
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

type Handle = *mut c_void;

#[repr(C)]
struct StartupInfo {
    size: u32, reserved: *mut u16, desktop: *mut u16, title: *mut u16, numbers: [u32; 7], flags: u32, show: u16,
    size2: u16, reserved2: *mut u8, stdio: [Handle; 3],
}
#[repr(C)]
struct ProcessInfo { process: Handle, thread: Handle, pid: u32, tid: u32 }
/// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`
#[repr(C)]
struct JobLimits { times: [i64; 2], flags: u32, sizes: [usize; 2], active: u32, affinity: usize, classes: [u32; 2], io: [u64; 6], memory: [usize; 4] }

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateProcessW(
        exe: *const u16, line: *mut u16, sec: *const c_void, thread_sec: *const c_void, inherit: i32, flags: u32,
        env: *const c_void, cwd: *const u16, si: *const StartupInfo, pi: *mut ProcessInfo,
    ) -> i32;
    fn CreateJobObjectW(sec: *const c_void, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    fn ResumeThread(thread: Handle) -> u32;
    fn TerminateProcess(process: Handle, code: u32) -> i32;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn DuplicateHandle(from: Handle, h: Handle, to: Handle, copy: *mut Handle, access: u32, inherit: i32, options: u32) -> i32;
    fn SetHandleInformation(h: Handle, mask: u32, flags: u32) -> i32;
    fn GetStdHandle(which: u32) -> Handle;
    fn QueryInformationJobObject(job: Handle, class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
    fn GetEnvironmentStringsW() -> *mut u16;
    fn FreeEnvironmentStringsW(all: *mut u16) -> i32;
    fn GetSystemDirectoryW(buf: *mut u16, len: u32) -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
}

/// How a program ended. There are no signals here: an exception is a code from 0xC0000000 on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit { Code(i32), Signal(i32) }

/// 0, 1 and 2 are our own streams, every other number is a handle.
#[derive(Clone, Copy)]
pub struct Stdio { pub stdin: RawFd, pub stdout: RawFd, pub stderr: RawFd }

/// A program that can be started.
pub struct Image { file: Vec<u8>, line: Vec<u16>, /** Where it starts and its variables, if not as here. */ home: Option<[Vec<u16>; 2]> }

struct Kid { pid: i32, process: isize, file: PathBuf }
static KIDS: Mutex<Vec<Kid>> = Mutex::new(vec![]);
fn kids() -> MutexGuard<'static, Vec<Kid>> { KIDS.lock().unwrap_or_else(|e| e.into_inner()) }

fn last(what: &str) -> String { format!("{what}: {}", std::io::Error::last_os_error()) }

static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);
fn own_folder() -> MutexGuard<'static, Option<PathBuf>> { FOLDER.lock().unwrap_or_else(|e| e.into_inner()) }
fn nanos() -> u128 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()) }

/// The folder of this process; another one than `lost`. It is new and only its owner may write there, so no library of
/// somebody else is loaded from it.
fn folder(lost: Option<&Path>) -> Result<PathBuf, String> {
    let mut own = own_folder();
    if let Some(f) = own.as_deref() && Some(f) != lost { return Ok(f.to_path_buf()) }
    let name = format!("pon-{}-{:x}", std::process::id(), nanos());
    let mut error = String::new();
    // The command that started a background process may have had a place of its own, which is gone now.
    let usual = std::env::var_os("LOCALAPPDATA").map(|d| Path::new(&d).join("Temp"));
    for place in [Some(std::env::temp_dir()), usual].into_iter().flatten() {
        let f = place.join(&name);
        match std::fs::create_dir(&f) {
            Ok(()) => return Ok(own.insert(f).clone()),
            Err(e) => error = format!("cannot create {}: {e}", f.display()),
        }
    }
    Err(error)
}

/// Remove folders of processes that were killed before they could do it.
pub fn sweep() {
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let name = e.file_name();
        let Some((pid, time)) = name.to_str().and_then(|n| n.strip_prefix("pon-")?.split_once('-')) else { continue };
        let (Ok(pid), Ok(time)) = (pid.parse::<u32>(), u128::from_str_radix(time, 16)) else { continue };
        // Not those of the last hour, in case that somebody there counts processes in another way.
        if nanos().saturating_sub(time) < 3_600_000_000_000 || !e.file_type().is_ok_and(|t| t.is_dir()) || !has_no_process(pid) { continue }
        let Ok(files) = std::fs::read_dir(e.path()).and_then(|d| d.collect::<Result<Vec<_>, _>>()) else { continue };
        if !files.iter().all(|f| f.file_name().to_str().is_some_and(|n| n.starts_with("program") && n.ends_with(".exe"))) { continue }
        for f in files { let _ = std::fs::remove_file(f.path()); }
        let _ = std::fs::remove_dir(e.path());
    }
}
fn has_no_process(pid: u32) -> bool {
    const QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_PARAMETER: i32 = 87;
    // SAFETY: a handle that this gives is closed at once.
    unsafe {
        let h = OpenProcess(QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() { return std::io::Error::last_os_error().raw_os_error() == Some(INVALID_PARAMETER) }
        CloseHandle(h);
    }
    false
}

/// Where we are and the variables that we have, for `set_home`.
pub fn home() -> Result<Vec<u8>, String> {
    let here = std::env::current_dir().map_err(|e| format!("cannot find the current directory: {e}"))?;
    let mut all: Vec<u16> = here.as_os_str().encode_wide().collect();
    if all.len() > 257 { return Err("the name of the current directory is too long".into()) }
    all.push(0);
    // SAFETY: the system gives texts that end with 0, one after the other, and one more 0. It is freed once.
    unsafe {
        let begin = GetEnvironmentStringsW();
        if begin.is_null() { return Err(last("GetEnvironmentStrings")) }
        let mut n = 0;
        while *begin.add(n) != 0 {
            while *begin.add(n) != 0 { n += 1; }
            n += 1;
        }
        all.extend_from_slice(std::slice::from_raw_parts(begin, n));
        FreeEnvironmentStringsW(begin);
    }
    all.extend([0, 0]);
    Ok(all.iter().flat_map(|c| c.to_le_bytes()).collect())
}

/// What the job allows that we are in, if any.
fn limits_here() -> Option<u32> {
    // SAFETY: the structure consists of numbers and is as large as the call is told.
    unsafe {
        let mut limits: JobLimits = std::mem::zeroed();
        (QueryInformationJobObject(null_mut(), 9, (&raw mut limits).cast(), size_of::<JobLimits>() as u32, null_mut()) != 0).then_some(limits.flags)
    }
}
/// Who made the job may wait until all in it have ended, which a process that goes on would hold up. It does not wait if it
/// ends them itself.
pub fn may_stay() -> bool { limits_here().is_none_or(|f| f & KILL_ON_JOB_CLOSE != 0) }

/// Start `exe`, which goes on when we have ended. It gets none of our handles and has a console that nobody sees, which
/// all that it starts will use.
pub fn start_alone(exe: &Path, args: &str) -> Result<OwnedHandle, String> {
    const NO_WINDOW: u32 = 0x0800_0000;
    const BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let leave = match limits_here() {
        Some(f) if f & BREAKAWAY_OK != 0 => BREAKAWAY_FROM_JOB,
        Some(f) if f & (SILENT_BREAKAWAY_OK | KILL_ON_JOB_CLOSE) == 0 => return Err("this command runs in a job that may wait for it".into()),
        _ => 0,
    };
    let name: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let mut line: Vec<u16> = [b'"' as u16].into_iter().chain(exe.as_os_str().encode_wide()).chain(format!("\" {args}\0").encode_utf16()).collect();
    let si = StartupInfo {
        size: size_of::<StartupInfo>() as u32, reserved: null_mut(), desktop: null_mut(), title: null_mut(), numbers: [0; 7],
        flags: 0, show: 0, size2: 0, reserved2: null_mut(), stdio: [null_mut(); 3],
    };
    let mut pi = ProcessInfo { process: null_mut(), thread: null_mut(), pid: 0, tid: 0 };
    // Nobody could remove the folder that it is in.
    let mut cwd = [0u16; 300];
    // SAFETY: all texts end with 0 and live through the calls, as do the structures. The handle of the thread is closed, that
    // of the process has one owner.
    unsafe {
        if GetSystemDirectoryW(cwd.as_mut_ptr(), 299) == 0 { return Err(last("GetSystemDirectory")) }
        if CreateProcessW(name.as_ptr(), line.as_mut_ptr(), null(), null(), 0, NO_WINDOW | leave, null(), cwd.as_ptr(), &si, &mut pi) == 0 { return Err(last("CreateProcess")) }
        CloseHandle(pi.thread);
        Ok(OwnedHandle::from_raw_handle(pi.process))
    }
}

const BREAKAWAY_OK: u32 = 0x800;
const SILENT_BREAKAWAY_OK: u32 = 0x1000;
const KILL_ON_JOB_CLOSE: u32 = 0x2000;

/// All that we start ends with us, however we end. What those start themselves may go on.
fn job() -> Handle {
    static JOB: OnceLock<usize> = OnceLock::new();
    *JOB.get_or_init(|| {
        // SAFETY: the structure consists of numbers, is filled and lives through the call. The job stays open for good.
        unsafe {
            let limits = JobLimits { flags: KILL_ON_JOB_CLOSE | SILENT_BREAKAWAY_OK, ..std::mem::zeroed() };
            let job = CreateJobObjectW(null(), null());
            if !job.is_null() { SetInformationJobObject(job, 9, (&raw const limits).cast(), size_of::<JobLimits>() as u32); }
            job as usize
        }
    }) as Handle
}

impl Image {
    pub fn load(p: &Program, shims: &[(Import, CompiledFn)]) -> Result<Image, String> {
        Ok(Image { file: Image::pack(p, shims)?, line: vec![], home: None })
    }
    pub fn pack(p: &Program, shims: &[(Import, CompiledFn)]) -> Result<Vec<u8>, String> { crate::pe::pe_x64(p, shims) }
    pub fn unpack(data: &[u8]) -> Result<Image, String> { Ok(Image { file: data.to_vec(), line: vec![], home: None }) }
    /// Its command line: UTF-16 in bytes.
    pub fn set_process(&mut self, data: &[u8]) { self.line = data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect() }

    /// It starts where, and with the variables, that a command had: what `home` gave there. Nothing: as here.
    pub fn set_home(&mut self, data: &[u8]) {
        let all: Vec<u16> = data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        self.home = all.iter().position(|&c| c == 0).map(|i| [all[..=i].to_vec(), all[i + 1..].to_vec()]);
    }

    pub fn spawn_local(&self, io: Stdio, _: &Path) -> Result<i32, String> { self.spawn(io) }
    pub fn spawn_at(&self, _: Stdio, _: RawFd) -> Result<i32, String> { Err("the background process starts no programs on Windows".into()) }
    /// The program was built to write its report to `report`, so it needs this very number.
    pub fn spawn_reporting(&self, io: Stdio, report: RawFd, _: Option<RawFd>, _: u32) -> Result<i32, String> {
        // SAFETY: the handle is open, and only its flags change.
        if unsafe { SetHandleInformation(report as isize as Handle, 1, 1) } == 0 { return Err(last("SetHandleInformation")) }
        let r = self.spawn(io);
        // SAFETY: as before.
        unsafe { SetHandleInformation(report as isize as Handle, 1, 0) };
        r
    }

    fn spawn(&self, io: Stdio) -> Result<i32, String> {
        static NUMBER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let home = folder(None)?;
        let mut file = home.join(format!("program{n}.exe"));
        let mut written = std::fs::write(&file, &self.file);
        // Somebody has tidied up.
        if written.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            file = folder(Some(&home))?.join(format!("program{n}.exe"));
            written = std::fs::write(&file, &self.file);
        }
        written.map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        self.start(&file, io).inspect_err(|_| remove(&file)).map(|(pid, process)| {
            kids().push(Kid { pid, process: process as isize, file });
            pid
        })
    }

    fn start(&self, file: &Path, io: Stdio) -> Result<(i32, Handle), String> {
        const USE_STDIO: u32 = 0x100;
        const SUSPENDED: u32 = 4;
        const UNICODE_ENVIRONMENT: u32 = 0x400;
        let exe: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
        let mut line = self.line.clone();
        if line.is_empty() { line = [&[b'"' as u16], &exe[..exe.len() - 1], &[b'"' as u16]].concat(); }
        line.push(0);
        let mut si = StartupInfo {
            size: size_of::<StartupInfo>() as u32, reserved: null_mut(), desktop: null_mut(), title: null_mut(), numbers: [0; 7],
            flags: USE_STDIO, show: 0, size2: 0, reserved2: null_mut(), stdio: [null_mut(); 3],
        };
        let mut pi = ProcessInfo { process: null_mut(), thread: null_mut(), pid: 0, tid: 0 };
        // SAFETY: all texts end with 0 and live through the calls, as do the structures. Every handle made here is closed
        // here, except the one of the process.
        unsafe {
            let ours = GetCurrentProcess();
            for (to, from) in si.stdio.iter_mut().zip([io.stdin, io.stdout, io.stderr]) {
                let h = if (0..3).contains(&from) { GetStdHandle((-10 - from) as u32) } else { from as isize as Handle };
                // Who has no such stream gives none.
                if !h.is_null() && h as isize != -1 && DuplicateHandle(ours, h, ours, to, 0, 1, 2) == 0 { *to = null_mut(); }
            }
            let (cwd, env) = self.home.as_ref().map_or((null(), null()), |[cwd, env]| (cwd.as_ptr(), env.as_ptr().cast()));
            let good = CreateProcessW(exe.as_ptr(), line.as_mut_ptr(), null(), null(), 1, SUSPENDED | UNICODE_ENVIRONMENT, env, cwd, &si, &mut pi);
            let error = last("CreateProcess");
            for h in si.stdio { if !h.is_null() { CloseHandle(h); } }
            if good == 0 { return Err(error) }
            AssignProcessToJobObject(job(), pi.process);
            ResumeThread(pi.thread);
            CloseHandle(pi.thread);
        }
        Ok((pi.pid as i32, pi.process))
    }
}

/// A scanner of viruses may hold the file for a moment.
fn remove(file: &Path) {
    for ms in [0, 1, 5, 20, 50] {
        std::thread::sleep(Duration::from_millis(ms));
        if !matches!(std::fs::remove_file(file), Err(e) if e.kind() != std::io::ErrorKind::NotFound) { return }
    }
}

/// The handle of a program that was started here and not waited for.
pub fn process(pid: i32) -> Option<isize> { kids().iter().find(|k| k.pid == pid).map(|k| k.process) }

pub fn kill(pid: i32) {
    if let Some(k) = kids().iter().find(|k| k.pid == pid) {
        // SAFETY: the handle is open as long as it stands in the list, which is locked.
        unsafe { TerminateProcess(k.process as Handle, 1) };
    }
}

pub fn wait(pid: i32) -> Result<Exit, String> {
    let process = process(pid).ok_or(format!("{pid} is not a pid from spawn"))? as Handle;
    let mut code = 0;
    // SAFETY: only `wait` closes this handle, after it has taken it from the list.
    let known = unsafe { WaitForSingleObject(process, u32::MAX) == 0 && GetExitCodeProcess(process, &mut code) != 0 };
    let result = if known { Ok(Exit::Code(code as i32)) } else { Err(last("GetExitCodeProcess")) };
    let kid = { let mut all = kids(); all.iter().position(|k| k.pid == pid).map(|i| all.swap_remove(i)) };
    if let Some(k) = kid {
        // SAFETY: as before.
        unsafe { CloseHandle(process) };
        remove(&k.file);
    }
    result
}

/// End what still runs, and remove what we wrote.
pub fn clean() {
    let left = std::mem::take(&mut *kids());
    for k in &left {
        // SAFETY: the handle was in the list, so it is open, and nobody else has it now.
        unsafe { TerminateProcess(k.process as Handle, 1); WaitForSingleObject(k.process as Handle, 1000); CloseHandle(k.process as Handle); }
        remove(&k.file);
    }
    if let Some(f) = own_folder().take() { let _ = std::fs::remove_dir_all(f); }
}

/// Programs are files here, so none is kept ready.
pub enum StandbyPool {}
pub enum Standby {}
impl Standby {
    pub fn launch(self, _: &mut StandbyPool, _: &Program, _: Stdio, _: RawFd, _: &[u8]) -> Result<(i32, Duration), String> { match self {} }
}
