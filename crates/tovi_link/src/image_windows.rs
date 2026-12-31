//! Runs a program on Windows: as a file in a folder of our own, which goes when the program has ended.
use crate::fd::RawFd;
use tovi_ir::{CompiledFn, Import, Program};
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

type Handle = *mut c_void;

#[repr(C)]
struct StartupInfo {
    size: u32, reserved: *mut u16, desktop: *mut u16, title: *mut u16, numbers: [u32; 7], flags: u32, show: u16,
    size2: u16, reserved2: *mut u8, stdio: [Handle; 3],
}
/// `STARTUPINFOEXW`
#[repr(C)]
struct StartupInfoEx { info: StartupInfo, list: *mut c_void }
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
    fn InitializeProcThreadAttributeList(list: *mut c_void, count: u32, flags: u32, size: *mut usize) -> i32;
    fn UpdateProcThreadAttribute(list: *mut c_void, flags: u32, what: usize, value: *const c_void, size: usize, old: *mut c_void, old_size: *mut usize) -> i32;
    fn DeleteProcThreadAttributeList(list: *mut c_void);
    fn TerminateProcess(process: Handle, code: u32) -> i32;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn DuplicateHandle(from: Handle, h: Handle, to: Handle, copy: *mut Handle, access: u32, inherit: i32, options: u32) -> i32;
    fn SetHandleInformation(h: Handle, mask: u32, flags: u32) -> i32;
    fn GetStdHandle(which: u32) -> Handle;
    fn GetConsoleCP() -> u32;
    fn QueryInformationJobObject(job: Handle, class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
    fn GetEnvironmentStringsW() -> *mut u16;
    fn FreeEnvironmentStringsW(all: *mut u16) -> i32;
    fn GetSystemDirectoryW(buf: *mut u16, len: u32) -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn GetProcessTimes(process: Handle, begun: *mut u64, ended: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
}

/// How a program ended. There are no signals here: an exception is a code from 0xC0000000 on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit { Code(i32), Signal(i32) }

/// 0, 1 and 2 are our own streams, every other number is a handle.
#[derive(Clone, Copy)]
pub struct Stdio { pub stdin: RawFd, pub stdout: RawFd, pub stderr: RawFd }

/// A program that can be started.
pub struct Image { file: Vec<u8>, line: Vec<u16>, /** If not as here. */ home: Option<Arc<Home>> }

struct Kid { pid: i32, process: isize, file: PathBuf, /** Was it ended because its time was over? */ late: Option<Arc<Mutex<bool>>>, /** Its folder stays that long. */ _home: Option<Arc<Home>> }
static KIDS: Mutex<Vec<Kid>> = Mutex::new(vec![]);
fn kids() -> MutexGuard<'static, Vec<Kid>> { lock(&KIDS) }

fn last(what: &str) -> String { format!("{what}: {}", std::io::Error::last_os_error()) }

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);
fn nanos() -> u128 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()) }

/// What a folder of the process `pid` is called that it made at `time`. The end tells it from what others may have there.
fn folder_name(pid: u32, time: u128) -> String {
    let start = format!("tovi-{pid}-{time:x}");
    let check = format!("made by tovi: {start}").bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{start}-{check:x}")
}

/// What Windows gives every user, in case that the folder that somebody chose does not exist.
fn usual_temp() -> Option<PathBuf> { std::env::var_os("LOCALAPPDATA").map(|d| Path::new(&d).join("Temp")) }

/// The folder that stands in `own`, another one than `lost`; made in the first place of `temp` that is good if there is none. It is new and only its owner
/// may write there, so no library of somebody else is loaded from it.
fn folder(own: &Mutex<Option<PathBuf>>, temp: &[Option<PathBuf>; 2], lost: Option<&Path>) -> Result<PathBuf, String> {
    let mut own = lock(own);
    if let Some(f) = own.as_deref() && Some(f) != lost { return Ok(f.to_path_buf()) }
    let mut error = String::new();
    for place in temp.iter().flatten() {
        // The clock may stand still for a while.
        for _ in 0..100 {
            let f = place.join(folder_name(std::process::id(), nanos()));
            match std::fs::create_dir(&f) {
                Ok(()) => return Ok(own.insert(f).clone()),
                Err(e) => error = format!("cannot create {}: {e}", f.display()),
            }
            if !f.exists() { break }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    Err(error)
}
/// All of it goes, also what a program wrote beside itself.
fn remove_folder(own: &Mutex<Option<PathBuf>>) {
    if let Some(f) = lock(own).take() { again_until_done(|| std::fs::remove_dir_all(&f)) }
}

/// Remove folders of processes that were killed before they could do it.
pub fn sweep() { sweep_in(&std::env::temp_dir()) }
fn sweep_in(temp: &Path) {
    for e in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        let name = e.file_name();
        let Some((pid, time)) = name.to_str().and_then(|n| {
            let mut parts = n.strip_prefix("tovi-")?.split('-');
            let (pid, time) = (parts.next()?.parse().ok()?, u128::from_str_radix(parts.next()?, 16).ok()?);
            (n == folder_name(pid, time)).then_some((pid, time))
        }) else { continue };
        // Not those of the last hour, in case that somebody there counts processes in another way.
        if nanos().saturating_sub(time) < 3_600_000_000_000 || !e.file_type().is_ok_and(|t| t.is_dir()) || !has_no_process(pid) { continue }
        let Ok(files) = std::fs::read_dir(e.path()).and_then(|d| d.collect::<Result<Vec<_>, _>>()) else { continue };
        // If a program wrote something there, somebody may want to see it.
        let ours = |n: &str| n.strip_prefix("program").and_then(|n| n.strip_suffix(".exe")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if !files.iter().all(|f| f.file_name().to_str().is_some_and(ours)) { continue }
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

/// The surroundings of a command, for programs that another process starts for it. They get a folder of their own, which
/// goes with the last of them.
pub struct Home { temp: [Option<PathBuf>; 2], here: Vec<u16>, variables: Vec<u16>, folder: Mutex<Option<PathBuf>> }
impl Home {
    /// `data` is what `home` gave to the command. None if there is nothing: programs start as we did.
    pub fn new(data: &[u8]) -> Option<Arc<Home>> {
        let all: Vec<u16> = data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        let mut parts = all.splitn(4, |&c| c == 0);
        let temp = [parts.next()?, parts.next()?].map(|t| (!t.is_empty()).then(|| OsString::from_wide(t).into()));
        let (here, variables) = (parts.next()?, parts.next()?);
        Some(Home { temp, here: [here, &[0]].concat(), variables: variables.to_vec(), folder: Mutex::new(None) }.into())
    }
}
impl Drop for Home {
    fn drop(&mut self) { remove_folder(&self.folder) }
}

/// Where files go that are not kept, where we are, and the variables that we have.
pub fn home() -> Result<Vec<u8>, String> {
    let temp = [Some(std::env::temp_dir()), usual_temp()].map(|t| t.and_then(|t| std::path::absolute(t).ok()).unwrap_or_default());
    let here = std::env::current_dir().map_err(|e| format!("cannot find the current directory: {e}"))?;
    let here: Vec<u16> = here.as_os_str().encode_wide().collect();
    if here.len() > 257 { return Err("the name of the current directory is too long".into()) }
    let mut all: Vec<u16> = temp.iter().flat_map(|t| t.as_os_str().encode_wide().chain([0])).chain(here).chain([0]).collect();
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
    pub fn pack(p: &Program, shims: &[(Import, CompiledFn)]) -> Result<Vec<u8>, String> { crate::pe::pe(p, shims, tovi_ir::Platform::host()) }
    pub fn unpack(data: &[u8]) -> Result<Image, String> { Ok(Image { file: data.to_vec(), line: vec![], home: None }) }
    /// Its command line: UTF-16 in bytes.
    pub fn set_process(&mut self, data: &[u8]) { self.line = data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect() }

    /// It starts for a command that is somewhere else.
    pub fn set_home(&mut self, home: Option<Arc<Home>>) { self.home = home }

    pub fn spawn_local(&self, io: Stdio, _: &Path) -> Result<i32, String> { self.spawn(io, None, None) }
    pub fn spawn_at(&self, _: Stdio, _: RawFd) -> Result<i32, String> { Err("the background process starts no programs on Windows".into()) }
    /// The program was built to write its report to `report`, so it needs this very number.
    pub fn spawn_reporting(&self, io: Stdio, report: RawFd, _: Option<RawFd>, micros: u64) -> Result<i32, String> {
        // SAFETY: the handle is open, and only its flags change.
        if unsafe { SetHandleInformation(report as isize as Handle, 1, 1) } == 0 { return Err(last("SetHandleInformation")) }
        let r = self.spawn(io, Some(report as isize as Handle), Some(micros));
        // SAFETY: as before.
        unsafe { SetHandleInformation(report as isize as Handle, 1, 0) };
        r
    }

    /// `more`: another handle that it gets. `limit`: microseconds after which it is ended.
    fn spawn(&self, io: Stdio, more: Option<Handle>, limit: Option<u64>) -> Result<i32, String> {
        static NUMBER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let here;
        let (own, temp) = match &self.home {
            Some(h) => (&h.folder, &h.temp),
            None => { here = [Some(std::env::temp_dir()), usual_temp()]; (&FOLDER, &here) }
        };
        let first = folder(own, temp, None)?;
        let mut file = first.join(format!("program{n}.exe"));
        let mut written = std::fs::write(&file, &self.file);
        // Somebody has tidied up.
        if written.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            file = folder(own, temp, Some(&first))?.join(format!("program{n}.exe"));
            written = std::fs::write(&file, &self.file);
        }
        written.map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        let (pid, process) = self.start(&file, io, more).inspect_err(|_| remove(&file))?;
        kids().push(Kid { pid, process: process as isize, file, late: None, _home: self.home.clone() });
        if let Some(micros) = limit {
            match end_after(process, micros) {
                Ok(late) => if let Some(k) = kids().iter_mut().find(|k| k.pid == pid) { k.late = Some(late) },
                Err(e) => { kill(pid); let _ = wait(pid); return Err(format!("cannot limit its time: {e}")) }
            }
        }
        Ok(pid)
    }

    fn start(&self, file: &Path, io: Stdio, more: Option<Handle>) -> Result<(i32, Handle), String> {
        const USE_STDIO: u32 = 0x100;
        const SUSPENDED: u32 = 4;
        const UNICODE_ENVIRONMENT: u32 = 0x400;
        const DETACHED: u32 = 8;
        const EXTENDED_STARTUPINFO: u32 = 0x80000;
        const HANDLE_LIST: usize = 0x20002;
        const JOB_LIST: usize = 0x2000d;
        let exe: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
        let mut line = self.line.clone();
        if line.is_empty() { line = [&[b'"' as u16], &exe[..exe.len() - 1], &[b'"' as u16]].concat(); }
        line.push(0);
        let info = StartupInfo {
            size: size_of::<StartupInfoEx>() as u32, reserved: null_mut(), desktop: null_mut(), title: null_mut(), numbers: [0; 7],
            flags: USE_STDIO, show: 0, size2: 0, reserved2: null_mut(), stdio: [null_mut(); 3],
        };
        let mut si = StartupInfoEx { info, list: null_mut() };
        let jobs = [job()];
        // Room for a list with two things, which takes 72 bytes.
        let mut room = [0usize; 16];
        let mut pi = ProcessInfo { process: null_mut(), thread: null_mut(), pid: 0, tid: 0 };
        // SAFETY: all texts end with 0 and live through the calls, as do the structures. Every handle made here is closed
        // here, except the one of the process.
        unsafe {
            let ours = GetCurrentProcess();
            for (to, from) in si.info.stdio.iter_mut().zip([io.stdin, io.stdout, io.stderr]) {
                let h = if (0..3).contains(&from) { GetStdHandle((-10 - from) as u32) } else { from as isize as Handle };
                // Who has no such stream gives none.
                if !h.is_null() && h as isize != -1 && DuplicateHandle(ours, h, ours, to, 0, 1, 2) == 0 { *to = null_mut(); }
            }
            // It gets these and no others: another program may be starting right now, whose streams would stay open as long as
            // this one runs.
            let given: Vec<Handle> = si.info.stdio.into_iter().filter(|h| !h.is_null()).chain(more).collect();
            let (cwd, env) = self.home.as_ref().map_or((null(), null()), |h| (h.here.as_ptr(), h.variables.as_ptr().cast()));
            // Without a console of ours, Windows would open a new one for the program, which would then wait for keys there if it has
            // no input. It gets none, as if it had been started in our place.
            let console = if GetConsoleCP() == 0 { DETACHED } else { 0 };
            let mut create = |flags: u32, si: &StartupInfoEx| CreateProcessW(exe.as_ptr(), line.as_mut_ptr(), null(), null(), !given.is_empty() as i32, flags | console | UNICODE_ENVIRONMENT, env, cwd, (&raw const *si).cast(), &mut pi) != 0;
            // It belongs to the job from its beginning. Put there afterwards, it would stay for good if we are killed in between.
            let mut size = size_of_val(&room);
            let list = room.as_mut_ptr().cast();
            let mut good = false;
            if !jobs[0].is_null() && InitializeProcThreadAttributeList(list, 2, 0, &mut size) != 0 {
                si.list = list;
                let add = |what, value: &[Handle]| value.is_empty() || UpdateProcThreadAttribute(list, 0, what, value.as_ptr().cast(), size_of_val(value), null_mut(), null_mut()) != 0;
                good = add(JOB_LIST, &jobs) && add(HANDLE_LIST, &given) && create(EXTENDED_STARTUPINFO, &si);
                DeleteProcThreadAttributeList(list);
            }
            // Where that is not possible
            let later = !good;
            if later {
                si.info.size = size_of::<StartupInfo>() as u32;
                good = create(SUSPENDED, &si);
            }
            let error = last("CreateProcess");
            for h in si.info.stdio { if !h.is_null() { CloseHandle(h); } }
            if !good { return Err(error) }
            if later {
                AssignProcessToJobObject(jobs[0], pi.process);
                ResumeThread(pi.thread);
            }
            CloseHandle(pi.thread);
        }
        Ok((pi.pid as i32, pi.process))
    }
}

fn remove(file: &Path) { again_until_done(|| std::fs::remove_file(file)) }
/// A scanner of viruses may hold a file for a moment.
fn again_until_done(mut remove: impl FnMut() -> std::io::Result<()>) {
    for ms in [0, 1, 5, 20, 50] {
        std::thread::sleep(Duration::from_millis(ms));
        if !matches!(remove(), Err(e) if e.kind() != std::io::ErrorKind::NotFound) { return }
    }
}

/// None that anybody can change with a shell.
pub fn limits_of(_: &[u8]) -> &[u8] { &[] }

/// The handle of a program that was started here and not waited for.
pub fn process(pid: i32) -> Option<isize> { kids().iter().find(|k| k.pid == pid).map(|k| k.process) }

/// End the program when its time is over, whatever we are busy with then. What this gives becomes true if that happened.
fn end_after(process: Handle, micros: u64) -> std::io::Result<Arc<Mutex<bool>>> {
    let ms = micros.div_ceil(1000).min(u32::MAX as u64 - 1) as u32;
    let mut own = null_mut();
    // SAFETY: the copy of the handle belongs to the thread, which closes it.
    unsafe {
        let ours = GetCurrentProcess();
        if DuplicateHandle(ours, process, ours, &mut own, 0, 0, 2) == 0 { return Err(std::io::Error::last_os_error()) }
    }
    let late = Arc::new(Mutex::new(false));
    let (own, told) = (own as isize, late.clone());
    let thread = std::thread::Builder::new().stack_size(1 << 16).spawn(move || {
        let own = own as Handle;
        // SAFETY: as before. Who sees that the program has ended finds the answer after it, as that is locked.
        unsafe {
            if WaitForSingleObject(own, ms) != 0 {
                let mut late = lock(&told);
                // This fails if it has just ended by itself.
                *late = TerminateProcess(own, 1) != 0;
            }
            CloseHandle(own);
        }
    });
    if let Err(e) = thread {
        // SAFETY: there is no thread that has it.
        unsafe { CloseHandle(own as Handle) };
        return Err(e)
    }
    Ok(late)
}

/// How long a program ran that has ended and was not waited for, and whether its time was over then.
pub fn took(pid: i32) -> Option<(Duration, bool)> {
    let (process, late) = kids().iter().find(|k| k.pid == pid).map(|k| (k.process as Handle, k.late.clone()))?;
    let late = late.is_some_and(|l| *lock(&l));
    // Of its beginning, its end, and what it used, in 100 ns.
    let mut times = [0u64; 4];
    let [a, b, c, d] = &mut times;
    // SAFETY: the handle is open until `wait`, and four times are written.
    (unsafe { GetProcessTimes(process, a, b, c, d) } != 0).then(|| (Duration::from_nanos(times[1].saturating_sub(times[0]) * 100), late))
}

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
    drop(left);
    remove_folder(&FOLDER);
}

/// Programs are files here, so none is kept ready.
pub enum StandbyPool {}
pub enum Standby {}
impl Standby {
    pub fn launch(self, _: &mut StandbyPool, _: &Program, _: Stdio, _: RawFd, _: &[u8]) -> Result<(i32, Duration), String> { match self {} }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::windows::io::AsRawHandle;

    /// Not a test: the program that the next one starts.
    #[test]
    #[ignore]
    fn takes_long() { std::thread::sleep(Duration::from_secs(20)) }

    /// What is open for another program that is starting at the same time is not given to this one.
    #[test]
    fn a_program_gets_only_its_own_handles() {
        let exe = std::env::current_exe().unwrap();
        let mut image = Image::unpack(&std::fs::read(&exe).unwrap()).unwrap();
        image.set_process(&"program --ignored --exact image::tests::takes_long".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
        let file = std::env::temp_dir().join(format!("tovi-handles-{}", std::process::id()));
        for report in [false, true] {
            let (mut end, others) = std::io::pipe().unwrap();
            let own = std::fs::File::create(&file).unwrap();
            // SAFETY: the handle is open, and only its flags change.
            assert!(unsafe { SetHandleInformation(others.as_raw_handle(), 1, 1) } != 0);
            let io = Stdio { stdin: -1, stdout: own.as_raw_handle() as isize as RawFd, stderr: own.as_raw_handle() as isize as RawFd };
            let begun = std::time::Instant::now();
            let pid = if report { image.spawn_reporting(io, own.as_raw_handle() as isize as RawFd, None, 60_000_000) } else { image.spawn_local(io, Path::new("")) }.unwrap();
            drop(others);
            assert_eq!(end.read(&mut [0]).unwrap(), 0);
            let took = begun.elapsed();
            // SAFETY: the handle stays open until `wait`.
            let runs = process(pid).is_some_and(|p| unsafe { WaitForSingleObject(p as Handle, 0) } != 0);
            kill(pid);
            let _ = wait(pid);
            assert!(runs && took < Duration::from_secs(15), "{runs} {took:?}");
        }
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn only_our_own_folders_are_swept() {
        let temp = std::env::temp_dir().join(folder_name(std::process::id(), nanos()));
        let put = |folder: &str, file: &str| {
            std::fs::create_dir_all(temp.join(folder)).unwrap();
            std::fs::write(temp.join(folder).join(file), "x").unwrap();
        };
        // No process has an odd number.
        let (dead, long_ago) = (123_456_789, nanos() - 7_200_000_000_000);
        put(&folder_name(dead, long_ago), "program0.exe");
        put(&folder_name(dead, long_ago), "program12.exe");
        let stay = [
            (format!("tovi-{dead}-{long_ago:x}"), "program0.exe"), ("tovi-123456789-abcdef".into(), "program_notes.exe"),
            (folder_name(dead, long_ago) + "0", "program0.exe"), (folder_name(dead, long_ago + 1), "program_notes.exe"),
            (folder_name(dead, long_ago + 2), "program.exe"), (folder_name(dead, nanos()), "program0.exe"),
            (folder_name(std::process::id(), long_ago), "program0.exe"),
        ];
        for (folder, file) in &stay { put(folder, file); }
        sweep_in(&temp);
        for (folder, file) in &stay { assert!(temp.join(folder).join(file).exists(), "{folder}"); }
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), stay.len());
        std::fs::remove_dir_all(&temp).unwrap();
    }
}
