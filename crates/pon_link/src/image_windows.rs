//! Runs a program on Windows: as a file in a folder of our own, which goes when the program has ended.
use crate::fd::RawFd;
use pon_ir::{CompiledFn, Import, Program};
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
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
}

/// How a program ended. There are no signals here: an exception is a code from 0xC0000000 on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit { Code(i32), Signal(i32) }

/// 0, 1 and 2 are our own streams, every other number is a handle.
#[derive(Clone, Copy)]
pub struct Stdio { pub stdin: RawFd, pub stdout: RawFd, pub stderr: RawFd }

/// A program that can be started.
pub struct Image { file: Vec<u8>, line: Vec<u16> }

struct Kid { pid: i32, process: isize, file: PathBuf }
static KIDS: Mutex<Vec<Kid>> = Mutex::new(vec![]);
fn kids() -> MutexGuard<'static, Vec<Kid>> { KIDS.lock().unwrap_or_else(|e| e.into_inner()) }

fn last(what: &str) -> String { format!("{what}: {}", std::io::Error::last_os_error()) }

/// The folder of this process. It is new and only its owner may write there, so no library of somebody else is loaded from it.
fn folder() -> Result<&'static Path, String> {
    if let Some(f) = FOLDER.get() { return Ok(f) }
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let f = std::env::temp_dir().join(format!("pon-{}-{time:x}", std::process::id()));
    std::fs::create_dir(&f).map_err(|e| format!("cannot create {}: {e}", f.display()))?;
    Ok(FOLDER.get_or_init(|| f))
}
static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// All that we start ends with us, however we end. What those start themselves may go on.
fn job() -> Handle {
    static JOB: OnceLock<usize> = OnceLock::new();
    *JOB.get_or_init(|| {
        const KILL_ON_JOB_CLOSE: u32 = 0x2000;
        const SILENT_BREAKAWAY_OK: u32 = 0x1000;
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
        Ok(Image { file: Image::pack(p, shims)?, line: vec![] })
    }
    pub fn pack(p: &Program, shims: &[(Import, CompiledFn)]) -> Result<Vec<u8>, String> { crate::pe::pe_x64(p, shims) }
    pub fn unpack(data: &[u8]) -> Result<Image, String> { Ok(Image { file: data.to_vec(), line: vec![] }) }
    /// Its command line: UTF-16 in bytes.
    pub fn set_process(&mut self, data: &[u8]) { self.line = data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect() }

    pub fn spawn_local(&self, io: Stdio, _: &Path) -> Result<i32, String> { self.spawn(io) }
    pub fn spawn_at(&self, _: Stdio, _: RawFd) -> Result<i32, String> { Err("there is no background process on Windows".into()) }
    /// The program was built to write its report to `report`, so it needs this very number.
    pub fn spawn_reporting(&self, io: Stdio, report: RawFd, _: Option<RawFd>, _: u64) -> Result<i32, String> {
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
        let file = folder()?.join(format!("program{n}.exe"));
        std::fs::write(&file, &self.file).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        self.start(&file, io).inspect_err(|_| remove(&file)).map(|(pid, process)| {
            kids().push(Kid { pid, process: process as isize, file });
            pid
        })
    }

    fn start(&self, file: &Path, io: Stdio) -> Result<(i32, Handle), String> {
        const USE_STDIO: u32 = 0x100;
        const SUSPENDED: u32 = 4;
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
            let good = CreateProcessW(exe.as_ptr(), line.as_mut_ptr(), null(), null(), 1, SUSPENDED, null(), null(), &si, &mut pi);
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

/// None that anybody can change with a shell.
pub fn limits_of(_: &[u8]) -> &[u8] { &[] }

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
    if let Some(f) = FOLDER.get() { let _ = std::fs::remove_dir_all(f); }
}

/// Only the background process keeps programs ready, and there is none here.
pub enum StandbyPool {}
pub enum Standby {}
impl Standby {
    pub fn launch(self, _: &mut StandbyPool, _: &Program, _: Stdio, _: RawFd, _: &[u8]) -> Result<(i32, Duration), String> { match self {} }
}
