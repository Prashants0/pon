//! Where the background process for this user and this compiler lives.
use crate::sys;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

pub struct Place { pub dir: PathBuf, pub key: u64 }

/// Different for every build of the compiler, even at the same path.
pub fn compiler_key() -> io::Result<u64> {
    let m = std::fs::metadata(std::env::current_exe()?)?;
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |bytes: &[u8]| for &b in bytes { h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3); };
    mix(&sys::build_uuid());
    for n in [m.dev() as i64, m.ino() as i64, m.size() as i64, m.mtime(), m.mtime_nsec(), m.ctime(), m.ctime_nsec()] {
        mix(&n.to_le_bytes());
    }
    Ok(h)
}

/// The directory for sockets, created if needed. It must belong to this user
/// and be closed to everyone else.
pub fn socket_dir() -> Result<PathBuf, String> {
    let dir = match std::env::var_os("TOVI_SOCKET_DIR") {
        Some(d) => std::path::absolute(d).map_err(|e| e.to_string())?,
        None => match sys::user_temp_dir() {
            Some(t) => t.join("tovi"),
            None => PathBuf::from(format!("/tmp/tovi-{}", sys::euid())),
        },
    };
    let bad = |e: io::Error| format!("{}: {e}", dir.display());
    let m = match std::fs::symlink_metadata(&dir) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
                Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(bad(e)),
                _ => std::fs::symlink_metadata(&dir).map_err(bad)?,
            }
        }
        Err(e) => return Err(bad(e)),
    };
    if !m.is_dir() || m.uid() != sys::euid() || m.mode() & 0o077 != 0 {
        return Err(format!("{} must be a directory that only you can access (mode 700)", dir.display()));
    }
    Ok(dir)
}

impl Place {
    pub fn find() -> Result<Place, String> {
        Ok(Place { dir: socket_dir()?, key: compiler_key().map_err(|e| format!("cannot identify the compiler: {e}"))? })
    }
    fn file(&self, end: &str) -> PathBuf { self.dir.join(format!("{:016x}.{end}", self.key)) }
    pub fn socket(&self) -> PathBuf { self.file("sock") }
    pub fn lock(&self) -> PathBuf { self.file("lock") }
    pub fn connect(&self) -> io::Result<OwnedFd> { connect(&self.socket()) }
}

/// Socket paths are limited to 103 bytes; reach longer ones by a relative name.
/// Callers have a single thread, so changing directory briefly is safe.
fn with_short_path<T>(path: &Path, f: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    if path.as_os_str().len() < 100 { return f(path); }
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else { return f(path) };
    let here = std::fs::File::open(".")?;
    std::env::set_current_dir(dir)?;
    let r = f(Path::new(name));
    sys::fchdir(here.as_raw_fd())?;
    r
}

/// Connect, and make sure that the other end is run by this user.
pub fn connect(path: &Path) -> io::Result<OwnedFd> {
    let fd = OwnedFd::from(with_short_path(path, |p| UnixStream::connect(p))?);
    if !sys::peer_is_us(fd.as_raw_fd()) { return Err(io::ErrorKind::PermissionDenied.into()); }
    Ok(fd)
}
pub fn listen(path: &Path) -> io::Result<UnixListener> {
    with_short_path(path, |p| UnixListener::bind(p))
}
