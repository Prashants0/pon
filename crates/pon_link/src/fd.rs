//! What stands for an open file or pipe: a descriptor, or on Windows the number of a handle, which has 32 bits.
#[cfg(unix)]
pub use std::os::fd::{AsRawFd, OwnedFd, RawFd};

#[cfg(windows)]
mod windows {
    use std::os::windows::io::{AsRawHandle, OwnedHandle};
    pub type RawFd = i32;
    pub trait AsRawFd { fn as_raw_fd(&self) -> RawFd; }
    pub struct OwnedFd(pub OwnedHandle);
    impl AsRawFd for OwnedFd { fn as_raw_fd(&self) -> RawFd { self.0.as_raw_handle() as isize as i32 } }
    impl From<std::fs::File> for OwnedFd { fn from(f: std::fs::File) -> OwnedFd { OwnedFd(f.into()) } }
}
#[cfg(windows)]
pub use windows::*;
