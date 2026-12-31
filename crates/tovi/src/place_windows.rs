//! Where the background process for this user and this compiler is: at a pipe whose name says whose it is.
//! Windows gives such a name to one process at a time and takes it back when that ends, however it ends.
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

type Handle = *mut c_void;
#[repr(C)]
struct Security { len: u32, descriptor: *mut c_void, inherit: i32 }

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateNamedPipeW(name: *const u16, open: u32, how: u32, most: u32, out: u32, into: u32, ms: u32, sec: *const Security) -> Handle;
    fn ConnectNamedPipe(pipe: Handle, overlapped: *mut c_void) -> i32;
    fn WaitNamedPipeW(name: *const u16, ms: u32) -> i32;
    fn PeekNamedPipe(h: Handle, buf: *mut u8, len: u32, read: *mut u32, there: *mut u32, left: *mut u32) -> i32;
    fn GetNamedPipeServerProcessId(pipe: Handle, pid: *mut u32) -> i32;
    fn GetNamedPipeClientProcessId(pipe: Handle, pid: *mut u32) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    fn TerminateProcess(process: Handle, code: u32) -> i32;
    fn GetModuleHandleW(name: *const u16) -> *const u8;
    fn GetFileInformationByHandleEx(file: Handle, class: i32, info: *mut c_void, len: u32) -> i32;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn GetTokenInformation(token: Handle, class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(text: *const u16, revision: u32, sd: *mut *mut c_void, len: *mut u32) -> i32;
}

const PIPES: &str = r"\\.\pipe\";
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

fn mix(h: &mut u64, bytes: &[u8]) { for &b in bytes { *h = (*h ^ b as u64).wrapping_mul(0x100_0000_01b3); } }
const START: u64 = 0xcbf2_9ce4_8422_2325;
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// A user, and what the process may do: a process of an administrator has other rights than the usual ones of the same user.
#[derive(PartialEq)]
struct Who { user: Vec<u8>, level: Vec<u8>, limited: u32 }

fn who(process: Handle) -> io::Result<Who> {
    // SAFETY: every place for an answer can be written and is as large as the call is told. The two kinds of answers that are
    // asked for with `sid` begin with the address of an identifier, which stands behind it in the same block.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(process, 8, &mut token) == 0 { return Err(io::Error::last_os_error()) } // TOKEN_QUERY
        let token = OwnedHandle::from_raw_handle(token);
        let mut n = 0;
        let mut sid = |class: i32| {
            let mut b = [0u64; 32];
            if GetTokenInformation(token.as_raw_handle(), class, b.as_mut_ptr().cast(), size_of_val(&b) as u32, &mut n) == 0 { return Err(io::Error::last_os_error()) }
            let at = b[0] as *const u8;
            Ok(std::slice::from_raw_parts(at, 8 + 4 * *at.add(1) as usize).to_vec())
        };
        let (user, level) = (sid(1)?, sid(25)?); // TokenUser, TokenIntegrityLevel
        let mut limited = 0u32;
        GetTokenInformation(token.as_raw_handle(), 21, (&raw mut limited).cast(), 4, &mut n); // TokenHasRestrictions
        Ok(Who { user, level, limited })
    }
}
fn we() -> io::Result<&'static Who> {
    static WE: OnceLock<Who> = OnceLock::new();
    if let Some(w) = WE.get() { return Ok(w) }
    // SAFETY: this handle stands for ourselves and need not be closed.
    let w = who(unsafe { GetCurrentProcess() })?;
    Ok(WE.get_or_init(|| w))
}
fn open(pid: u32, access: u32) -> Option<OwnedHandle> {
    // SAFETY: the handle that this gives belongs to us alone.
    unsafe { let h = OpenProcess(access, 0, pid); if h.is_null() { None } else { Some(OwnedHandle::from_raw_handle(h)) } }
}
fn is_us(pid: u32) -> bool {
    open(pid, PROCESS_QUERY_LIMITED_INFORMATION).is_some_and(|p| who(p.as_raw_handle()).is_ok_and(|w| we().is_ok_and(|us| *us == w)))
}

/// Different for every build of the compiler, even at the same path.
pub fn compiler_key() -> io::Result<u64> {
    let mut h = START;
    // SAFETY: Windows has loaded our own program from a file with these headers, which stay readable. Offsets are those of
    // the PE format.
    unsafe {
        let base = GetModuleHandleW(null());
        let pe = base.add(base.add(0x3c).cast::<u32>().read_unaligned() as usize);
        let head = pe.add(24);
        let size = head.add(60).cast::<u32>().read_unaligned() as usize;
        // The time of linking, sizes, sections, but not the address that it was loaded to.
        mix(&mut h, std::slice::from_raw_parts(pe, 24 + 24));
        let rest = head.add(32);
        mix(&mut h, std::slice::from_raw_parts(rest, size - rest.offset_from(base) as usize));
    }
    // FILE_READ_ATTRIBUTES
    let file = OpenOptions::new().access_mode(0x80).open(std::env::current_exe()?)?;
    let m = file.metadata()?;
    for n in [m.file_size(), m.creation_time(), m.last_write_time()] { mix(&mut h, &n.to_le_bytes()); }
    let mut id = [0u8; 24];
    // SAFETY: FileIdInfo = 18 has this size. Without an answer it stays empty, as on some disks of other computers.
    unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), 18, id.as_mut_ptr().cast(), 24) };
    mix(&mut h, &id);
    Ok(h)
}

/// `scope` tells users apart, and folders in TOVI_SOCKET_DIR. Every version of Tovi must find the same, for `tovi stop`.
pub struct Place { pub scope: u64, pub key: u64 }

pub fn scope() -> io::Result<u64> {
    let (mut h, us) = (START, we()?);
    for part in [&us.user, &us.level, &us.limited.to_le_bytes()[..]] { mix(&mut h, part); }
    if let Some(d) = std::env::var_os("TOVI_SOCKET_DIR") {
        for c in std::path::absolute(d)?.as_os_str().encode_wide() { mix(&mut h, &c.to_le_bytes()); }
    }
    Ok(h)
}

impl Place {
    pub fn find() -> Result<Place, String> {
        Ok(Place { scope: scope().map_err(|e| format!("cannot tell who we are: {e}"))?, key: compiler_key().map_err(|e| format!("cannot identify the compiler: {e}"))? })
    }
    fn name(&self) -> String { format!("{PIPES}tovi-{:016x}-{:016x}", self.scope, self.key) }
    pub fn connect(&self) -> io::Result<File> { connect(&self.name()) }

    /// One end for one command. `first` fails if somebody has the name already.
    pub fn listen(&self, first: bool) -> io::Result<File> {
        static SECURITY: OnceLock<usize> = OnceLock::new();
        let descriptor = match SECURITY.get() {
            Some(d) => *d,
            None => { let d = only_for(&we()?.user)?; *SECURITY.get_or_init(|| d) }
        };
        let security = Security { len: size_of::<Security>() as u32, descriptor: descriptor as *mut c_void, inherit: 0 };
        // PIPE_ACCESS_DUPLEX, FILE_FLAG_FIRST_PIPE_INSTANCE. PIPE_REJECT_REMOTE_CLIENTS = 8, at most 255 at a time.
        let open = if first { 0x80003 } else { 3 };
        // SAFETY: name and description live through the call; what it gives belongs to us alone.
        unsafe {
            let h = CreateNamedPipeW(wide(&self.name()).as_ptr(), open, 8, 255, 1 << 16, 1 << 16, 0, &security);
            if h as isize == -1 { Err(io::Error::last_os_error()) } else { Ok(File::from_raw_handle(h)) }
        }
    }
}

/// Only this user may open it. The description stays for good.
fn only_for(user: &[u8]) -> io::Result<usize> {
    let high = user[2..8].iter().fold(0u64, |n, &b| n << 8 | b as u64);
    let mut text = format!("D:P(A;;GA;;;S-{}-{high}", user[0]);
    for part in user[8..].chunks_exact(4) { text += &format!("-{}", u32::from_le_bytes(part.try_into().unwrap())); }
    text.push(')');
    let mut d = null_mut();
    // SAFETY: the text ends with 0, and the answer is an address.
    if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(&text).as_ptr(), 1, &mut d, null_mut()) } == 0 { return Err(io::Error::last_os_error()) }
    Ok(d as usize)
}

/// Wait for a command at this end. False if there was one that is gone again.
pub fn accept(pipe: &File) -> bool {
    // SAFETY: the pipe is open and was made for waiting in place.
    unsafe { ConnectNamedPipe(pipe.as_raw_handle(), null_mut()) != 0 || io::Error::last_os_error().raw_os_error() == Some(535) } // ERROR_PIPE_CONNECTED
}
/// Is the command at the other end one of ours?
pub fn client_is_us(pipe: &File) -> bool {
    let mut pid = 0;
    // SAFETY: the place for the answer can be written.
    unsafe { GetNamedPipeClientProcessId(pipe.as_raw_handle(), &mut pid) != 0 && is_us(pid) }
}
/// Has the other end been closed?
pub fn is_gone(pipe: &File) -> bool {
    // SAFETY: nothing is written anywhere.
    unsafe { PeekNamedPipe(pipe.as_raw_handle(), null_mut(), 0, null_mut(), null_mut(), null_mut()) == 0 }
}

/// Connect, and make sure that the other end is run by this user, with the rights that we have.
pub fn connect(name: &str) -> io::Result<File> {
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        // SECURITY_IDENTIFICATION: the other side can see who we are, but not act as we.
        match OpenOptions::new().read(true).write(true).security_qos_flags(0x10000).open(name) {
            Ok(pipe) => return if server(&pipe).is_some_and(is_us) { Ok(pipe) } else { Err(io::ErrorKind::PermissionDenied.into()) },
            // ERROR_PIPE_BUSY: all its ends are taken for the moment.
            // SAFETY: the name ends with 0.
            Err(e) if e.raw_os_error() == Some(231) && Instant::now() < end => { unsafe { WaitNamedPipeW(wide(name).as_ptr(), 20) }; }
            Err(e) => return Err(e),
        }
    }
}
fn server(pipe: &File) -> Option<u32> {
    let mut pid = 0;
    // SAFETY: the place for the answer can be written.
    (unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) } != 0).then_some(pid)
}
/// The process at the other end, to wait for it.
pub fn server_process(pipe: &File) -> Option<OwnedHandle> { open(server(pipe)?, 0x100001) } // SYNCHRONIZE | PROCESS_TERMINATE

// SAFETY of both: the handle is open and is that of a process.
pub fn has_ended(process: &OwnedHandle, limit: Duration) -> bool { unsafe { WaitForSingleObject(process.as_raw_handle(), limit.as_millis() as u32) == 0 } }
pub fn end(process: &OwnedHandle) { unsafe { TerminateProcess(process.as_raw_handle(), 1) }; }
/// End ourselves, whatever other threads are doing.
pub fn end_us() { unsafe { TerminateProcess(GetCurrentProcess(), 3) }; }

/// The pipes of all background processes of this user.
pub fn all() -> io::Result<Vec<String>> {
    let begin = format!("tovi-{:016x}-", scope()?);
    Ok(std::fs::read_dir(PIPES)?.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with(&begin)).map(|n| format!("{PIPES}{n}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn one_place_for_each() {
        let place = Place { scope: 0x7e57 << 32 | std::process::id() as u64, key: 1 };
        assert_eq!(place.connect().unwrap_err().kind(), io::ErrorKind::NotFound);
        let first = place.listen(true).unwrap();
        assert!(place.listen(true).is_err());
        let client = std::thread::spawn({
            let name = place.name();
            move || { let mut p = connect(&name).unwrap(); p.write_all(b"abc").unwrap(); let mut s = String::new(); p.read_to_string(&mut s).unwrap(); s }
        });
        assert!(accept(&first) && client_is_us(&first) && !is_gone(&first));
        let mut b = [0; 3];
        (&first).read_exact(&mut b).unwrap();
        (&first).write_all(&b).unwrap();
        // What was written can still be read after this.
        drop(first);
        assert_eq!(client.join().unwrap(), "abc");
        // Nobody has the name any more.
        let again = place.listen(true).unwrap();
        let client = place.connect().unwrap();
        assert!(accept(&again));
        drop(client);
        assert!(is_gone(&again));
        assert_eq!(compiler_key().unwrap(), compiler_key().unwrap());
    }
}
