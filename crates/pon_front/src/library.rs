//! The library: functions that compiled programs need besides their own, written
//! in Pon (`library.pon`) and compiled like any other when one is asked for.
use crate::types::*;
use crate::scan::scan;
use crate::{Item, Lowered, Sigs, lower_fn};
use pon_ir::{BitOp, CFn, Inst, IrFn, SymId, Ty};
use std::sync::OnceLock;

/// What the library can do beyond the language.
#[derive(Clone, Copy)]
pub enum Do {
    Load(Ty),
    Store(Ty),
    C(CFn),
    /// Append a literal to a String.
    Say,
    /// Panic with a literal.
    Stop,
    /// Address of a line of `TABLES`.
    Table(usize),
    /// Write the text of a float, or its `{:?}`, and give its length.
    Format(Ty, bool),
    /// The same with so many digits after the point.
    Fixed(u32),
    /// Unary integer bit operation.
    Bit(BitOp, Ty),
    /// Wrapping bit rotation (`left`, `ty`).
    Rotate(bool, Ty),
    /// Upper half of a double-width product.
    MulHi(Ty),
    /// Fused multiply-add (`F32` or `F64`).
    Fma(Ty),
}
pub struct Raw { pub name: &'static str, pub args: &'static [Tv], pub ret: Tv, pub what: Do }

const I64: Tv = 4;
const U64: Tv = 5;
const U16: Tv = 10;
macro_rules! memory {
    ($($ty:ident $tv:expr, $load:literal $store:literal)*) => {
        &[
            $(Raw { name: $load, args: &[USIZE], ret: $tv, what: Do::Load(Ty::$ty) },
              Raw { name: $store, args: &[USIZE, $tv], ret: UNIT, what: Do::Store(Ty::$ty) },)*
            Raw { name: "c_fgetc", args: &[USIZE], ret: I32, what: Do::C(CFn::Fgetc) },
            Raw { name: "c_ungetc", args: &[I32, USIZE], ret: I32, what: Do::C(CFn::Ungetc) },
            Raw { name: "c___open", args: &[USIZE, I32, I32], ret: I32, what: Do::C(CFn::Open) },
            Raw { name: "c_close", args: &[I32], ret: I32, what: Do::C(CFn::Close) },
            Raw { name: "c_isatty", args: &[I32], ret: I32, what: Do::C(CFn::Isatty) },
            Raw { name: "c_socket", args: &[I32, I32, I32], ret: I32, what: Do::C(CFn::Socket) },
            Raw { name: "c_bind", args: &[I32, USIZE, U32], ret: I32, what: Do::C(CFn::Bind) },
            Raw { name: "c_listen", args: &[I32, I32], ret: I32, what: Do::C(CFn::Listen) },
            Raw { name: "c_accept4", args: &[I32, USIZE, USIZE, I32], ret: I32, what: Do::C(CFn::Accept4) },
            Raw { name: "w_CreateFileW", args: &[USIZE], ret: USIZE, what: Do::C(CFn::CreateFileW) },
            Raw { name: "w_ReadFile", args: &[USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::ReadFile) },
            Raw { name: "w_WriteFile", args: &[USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WriteFile) },
            Raw { name: "w_CloseHandle", args: &[USIZE], ret: USIZE, what: Do::C(CFn::CloseHandle) },
            Raw { name: "w_GetLastError", args: &[], ret: USIZE, what: Do::C(CFn::GetLastError) },
            Raw { name: "w_SetLastError", args: &[USIZE], ret: USIZE, what: Do::C(CFn::SetLastError) },
            Raw { name: "w_GetFileInformationByHandle", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetFileInformationByHandle) },
            Raw { name: "w_GetFileInformationByHandleEx", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetFileInformationByHandleEx) },
            Raw { name: "w_SetFileInformationByHandle", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::SetFileInformationByHandle) },
            Raw { name: "w_SetFilePointerEx", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::SetFilePointerEx) },
            Raw { name: "w_FlushFileBuffers", args: &[USIZE], ret: USIZE, what: Do::C(CFn::FlushFileBuffers) },
            Raw { name: "w_DuplicateHandle", args: &[USIZE], ret: USIZE, what: Do::C(CFn::DuplicateHandle) },
            Raw { name: "w_GetCurrentProcess", args: &[], ret: USIZE, what: Do::C(CFn::GetCurrentProcess) },
            Raw { name: "w_CreateDirectoryW", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::CreateDirectoryW) },
            Raw { name: "w_RemoveDirectoryW", args: &[USIZE], ret: USIZE, what: Do::C(CFn::RemoveDirectoryW) },
            Raw { name: "w_DeleteFileW", args: &[USIZE], ret: USIZE, what: Do::C(CFn::DeleteFileW) },
            Raw { name: "w_MoveFileExW", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::MoveFileExW) },
            Raw { name: "w_CopyFileExW", args: &[USIZE, USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::CopyFileExW) },
            Raw { name: "w_FindFirstFileExW", args: &[USIZE, USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::FindFirstFileExW) },
            Raw { name: "w_FindNextFileW", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::FindNextFileW) },
            Raw { name: "w_FindClose", args: &[USIZE], ret: USIZE, what: Do::C(CFn::FindClose) },
            Raw { name: "w_GetFinalPathNameByHandleW", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetFinalPathNameByHandleW) },
            Raw { name: "w_CreateHardLinkW", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::CreateHardLinkW) },
            Raw { name: "w_SetFileAttributesW", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::SetFileAttributesW) },
            Raw { name: "w_DeviceIoControl", args: &[USIZE], ret: USIZE, what: Do::C(CFn::DeviceIoControl) },
            Raw { name: "w_GetFullPathNameW", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetFullPathNameW) },
            Raw { name: "w_GetCurrentDirectoryW", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetCurrentDirectoryW) },
            Raw { name: "w_SetCurrentDirectoryW", args: &[USIZE], ret: USIZE, what: Do::C(CFn::SetCurrentDirectoryW) },
            Raw { name: "w_GetTempPathW", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetTempPathW) },
            Raw { name: "w_GetModuleFileNameW", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetModuleFileNameW) },
            Raw { name: "w_GetModuleHandleW", args: &[USIZE], ret: USIZE, what: Do::C(CFn::GetModuleHandleW) },
            Raw { name: "w_FormatMessageW", args: &[USIZE], ret: USIZE, what: Do::C(CFn::FormatMessageW) },
            Raw { name: "w_GetConsoleMode", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetConsoleMode) },
            Raw { name: "w_GetStdHandle", args: &[USIZE], ret: USIZE, what: Do::C(CFn::GetStdHandle) },
            Raw { name: "w_GetFileType", args: &[USIZE], ret: USIZE, what: Do::C(CFn::GetFileType) },
            Raw { name: "w_GetEnvironmentVariableW", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetEnvironmentVariableW) },
            Raw { name: "w_GetEnvironmentStringsW", args: &[], ret: USIZE, what: Do::C(CFn::GetEnvironmentStringsW) },
            Raw { name: "w_FreeEnvironmentStringsW", args: &[USIZE], ret: USIZE, what: Do::C(CFn::FreeEnvironmentStringsW) },
            Raw { name: "w_CompareStringOrdinal", args: &[USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::CompareStringOrdinal) },
            Raw { name: "w_CreateProcessW", args: &[USIZE], ret: USIZE, what: Do::C(CFn::CreateProcessW) },
            Raw { name: "w_WaitForSingleObject", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WaitForSingleObject) },
            Raw { name: "w_WaitForMultipleObjects", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WaitForMultipleObjects) },
            Raw { name: "w_GetExitCodeProcess", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetExitCodeProcess) },
            Raw { name: "w_TerminateProcess", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::TerminateProcess) },
            Raw { name: "w_CreateNamedPipeW", args: &[USIZE], ret: USIZE, what: Do::C(CFn::CreateNamedPipeW) },
            Raw { name: "w_CreateEventW", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::CreateEventW) },
            Raw { name: "w_ResetEvent", args: &[USIZE], ret: USIZE, what: Do::C(CFn::ResetEvent) },
            Raw { name: "w_GetOverlappedResult", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetOverlappedResult) },
            Raw { name: "w_CancelIo", args: &[USIZE], ret: USIZE, what: Do::C(CFn::CancelIo) },
            Raw { name: "w_GetSystemDirectoryW", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetSystemDirectoryW) },
            Raw { name: "w_GetWindowsDirectoryW", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetWindowsDirectoryW) },
            Raw { name: "w_SetHandleInformation", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::SetHandleInformation) },
            Raw { name: "w_WSAStartup", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WSAStartup) },
            Raw { name: "w_WSASocketW", args: &[USIZE, USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WSASocketW) },
            Raw { name: "w_WSADuplicateSocketW", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WSADuplicateSocketW) },
            Raw { name: "w_select", args: &[USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsSelect) },
            Raw { name: "w_closesocket", args: &[USIZE], ret: USIZE, what: Do::C(CFn::WsClose) },
            Raw { name: "w_bind", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsBind) },
            Raw { name: "w_listen", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsListen) },
            Raw { name: "w_accept", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsAccept) },
            Raw { name: "w_connect", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsConnect) },
            Raw { name: "w_shutdown", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsShutdown) },
            Raw { name: "w_setsockopt", args: &[USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsSetOption) },
            Raw { name: "w_getsockopt", args: &[USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsGetOption) },
            Raw { name: "w_getsockname", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsLocal) },
            Raw { name: "w_getpeername", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsPeer) },
            Raw { name: "w_recv", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsRecv) },
            Raw { name: "w_send", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsSend) },
            Raw { name: "w_recvfrom", args: &[USIZE, USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsRecvFrom) },
            Raw { name: "w_sendto", args: &[USIZE, USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsSendTo) },
            Raw { name: "w_ioctlsocket", args: &[USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsControl) },
            Raw { name: "w_getaddrinfo", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::WsLookup) },
            Raw { name: "w_freeaddrinfo", args: &[USIZE], ret: USIZE, what: Do::C(CFn::WsLookupFree) },
            Raw { name: "w_GetCommandLineW", args: &[], ret: USIZE, what: Do::C(CFn::GetCommandLineW) },
            Raw { name: "w_CreateWaitableTimerExW", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::CreateWaitableTimerExW) },
            Raw { name: "w_SetWaitableTimer", args: &[USIZE, USIZE, USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::SetWaitableTimer) },
            Raw { name: "w_GetFileAttributesW", args: &[USIZE], ret: USIZE, what: Do::C(CFn::GetFileAttributesW) },
            Raw { name: "w_Sleep", args: &[USIZE], ret: USIZE, what: Do::C(CFn::Sleep) },
            Raw { name: "w_QueryPerformanceFrequency", args: &[USIZE], ret: USIZE, what: Do::C(CFn::QueryPerformanceFrequency) },
            Raw { name: "c_accept", args: &[I32, USIZE, USIZE], ret: I32, what: Do::C(CFn::Accept) },
            Raw { name: "c_connect", args: &[I32, USIZE, U32], ret: I32, what: Do::C(CFn::Connect) },
            Raw { name: "c_shutdown", args: &[I32, I32], ret: I32, what: Do::C(CFn::Shutdown) },
            Raw { name: "c_setsockopt", args: &[I32, I32, I32, USIZE, U32], ret: I32, what: Do::C(CFn::Setsockopt) },
            Raw { name: "c_getsockopt", args: &[I32, I32, I32, USIZE, USIZE], ret: I32, what: Do::C(CFn::Getsockopt) },
            Raw { name: "c_getsockname", args: &[I32, USIZE, USIZE], ret: I32, what: Do::C(CFn::Getsockname) },
            Raw { name: "c_getpeername", args: &[I32, USIZE, USIZE], ret: I32, what: Do::C(CFn::Getpeername) },
            Raw { name: "c_recv", args: &[I32, USIZE, USIZE, I32], ret: I64, what: Do::C(CFn::Recv) },
            Raw { name: "c_send", args: &[I32, USIZE, USIZE, I32], ret: I64, what: Do::C(CFn::Send) },
            Raw { name: "c_recvfrom", args: &[I32, USIZE, USIZE, I32, USIZE, USIZE], ret: I64, what: Do::C(CFn::Recvfrom) },
            Raw { name: "c_sendto", args: &[I32, USIZE, USIZE, I32, USIZE, U32], ret: I64, what: Do::C(CFn::Sendto) },
            Raw { name: "c_getaddrinfo", args: &[USIZE, USIZE, USIZE, USIZE], ret: I32, what: Do::C(CFn::Getaddrinfo) },
            Raw { name: "c_freeaddrinfo", args: &[USIZE], ret: UNIT, what: Do::C(CFn::Freeaddrinfo) },
            Raw { name: "c_gai_strerror", args: &[I32], ret: USIZE, what: Do::C(CFn::GaiStrerror) },
            Raw { name: "c_read", args: &[I32, USIZE, USIZE], ret: I64, what: Do::C(CFn::Read) },
            Raw { name: "c_stat", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::Stat) },
            Raw { name: "c_fstat", args: &[I32, USIZE], ret: I32, what: Do::C(CFn::Fstat) },
            Raw { name: "c_lstat", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::Lstat) },
            Raw { name: "c_mkdir", args: &[USIZE, I32], ret: I32, what: Do::C(CFn::Mkdir) },
            Raw { name: "c_unlink", args: &[USIZE], ret: I32, what: Do::C(CFn::Unlink) },
            Raw { name: "c_rmdir", args: &[USIZE], ret: I32, what: Do::C(CFn::Rmdir) },
            Raw { name: "c_rename", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::Rename) },
            Raw { name: "c_opendir", args: &[USIZE], ret: USIZE, what: Do::C(CFn::Opendir) },
            Raw { name: "c_readdir", args: &[USIZE], ret: USIZE, what: Do::C(CFn::Readdir) },
            Raw { name: "c_closedir", args: &[USIZE], ret: I32, what: Do::C(CFn::Closedir) },
            Raw { name: "c_fchmod", args: &[I32, I32], ret: I32, what: Do::C(CFn::Fchmod) },
            Raw { name: "c_chmod", args: &[USIZE, I32], ret: I32, what: Do::C(CFn::Chmod) },
            Raw { name: "c_realpath", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::Realpath) },
            Raw { name: "c_readlink", args: &[USIZE, USIZE, USIZE], ret: I64, what: Do::C(CFn::Readlink) },
            Raw { name: "c_linkat", args: &[I32, USIZE, I32, USIZE, I32], ret: I32, what: Do::C(CFn::Linkat) },
            Raw { name: "c_lseek", args: &[I32, I64, I32], ret: I64, what: Do::C(CFn::Lseek) },
            Raw { name: "c_ftruncate", args: &[I32, I64], ret: I32, what: Do::C(CFn::Ftruncate) },
            Raw { name: "c___fcntl", args: &[I32, I32, USIZE], ret: I32, what: Do::C(CFn::Fcntl) },
            Raw { name: "c_clock_gettime", args: &[I32, USIZE], ret: I32, what: Do::C(CFn::ClockGetTime) },
            Raw { name: "c_nanosleep", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::Nanosleep) },
            Raw { name: "c__NSGetEnviron", args: &[], ret: USIZE, what: Do::C(CFn::Environ) },
            Raw { name: "c_getcwd", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::Getcwd) },
            Raw { name: "c_chdir", args: &[USIZE], ret: I32, what: Do::C(CFn::Chdir) },
            Raw { name: "c_posix_spawnp", args: &[USIZE, USIZE, USIZE, USIZE, USIZE, USIZE], ret: I32, what: Do::C(CFn::Spawn) },
            Raw { name: "c_posix_spawn_file_actions_init", args: &[USIZE], ret: I32, what: Do::C(CFn::ActionsInit) },
            Raw { name: "c_posix_spawn_file_actions_destroy", args: &[USIZE], ret: I32, what: Do::C(CFn::ActionsDrop) },
            Raw { name: "c_posix_spawn_file_actions_adddup2", args: &[USIZE, I32, I32], ret: I32, what: Do::C(CFn::ActionsDup) },
            Raw { name: "c_posix_spawn_file_actions_addclose", args: &[USIZE, I32], ret: I32, what: Do::C(CFn::ActionsClose) },
            Raw { name: "c_posix_spawn_file_actions_addchdir_np", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::ActionsCwd) },
            Raw { name: "c_waitpid", args: &[I32, USIZE, I32], ret: I32, what: Do::C(CFn::Wait) },
            Raw { name: "c_pipe", args: &[USIZE], ret: I32, what: Do::C(CFn::Pipe) },
            Raw { name: "c_poll", args: &[USIZE, U32, I32], ret: I32, what: Do::C(CFn::Poll) },
            Raw { name: "c_kill", args: &[I32, I32], ret: I32, what: Do::C(CFn::Kill) },
            Raw { name: "c_getpid", args: &[], ret: I32, what: Do::C(CFn::Getpid) },
            Raw { name: "c_openat", args: &[I32, USIZE, I32], ret: I32, what: Do::C(CFn::Openat) },
            Raw { name: "c_unlinkat", args: &[I32, USIZE, I32], ret: I32, what: Do::C(CFn::Unlinkat) },
            Raw { name: "c_fdopendir", args: &[I32], ret: USIZE, what: Do::C(CFn::Fdopendir) },
            Raw { name: "c_fclonefileat", args: &[I32, I32, USIZE, I32], ret: I32, what: Do::C(CFn::CloneFile) },
            Raw { name: "c_fcopyfile", args: &[I32, I32, USIZE, I32], ret: I32, what: Do::C(CFn::CopyFile) },
            Raw { name: "c_copyfile_state_alloc", args: &[], ret: USIZE, what: Do::C(CFn::CopyAlloc) },
            Raw { name: "c_copyfile_state_free", args: &[USIZE], ret: I32, what: Do::C(CFn::CopyFree) },
            Raw { name: "c_copyfile_state_get", args: &[USIZE, I32, USIZE], ret: I32, what: Do::C(CFn::CopyGet) },
            Raw { name: "c_posix_spawnattr_init", args: &[USIZE], ret: I32, what: Do::C(CFn::AttrInit) },
            Raw { name: "c_posix_spawnattr_destroy", args: &[USIZE], ret: I32, what: Do::C(CFn::AttrDrop) },
            Raw { name: "c_posix_spawnattr_setsigdefault", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::AttrDefault) },
            Raw { name: "c_posix_spawnattr_setflags", args: &[USIZE, I32], ret: I32, what: Do::C(CFn::AttrFlags) },
            Raw { name: "c__NSGetExecutablePath", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::ExePath) },
            Raw { name: "c_confstr", args: &[I32, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::Confstr) },
            Raw { name: "c_errno", args: &[], ret: USIZE, what: Do::C(CFn::Errno) },
            Raw { name: "c_strerror_r", args: &[I32, USIZE, USIZE], ret: I32, what: Do::C(CFn::StrerrorR) },
            Raw { name: "c_stderr", args: &[], ret: USIZE, what: Do::C(CFn::Stderr) },
            Raw { name: "c_flock", args: &[USIZE], ret: UNIT, what: Do::C(CFn::Flock) },
            Raw { name: "c_funlock", args: &[USIZE], ret: UNIT, what: Do::C(CFn::Funlock) },
            Raw { name: "c_write", args: &[I32, USIZE, USIZE], ret: I64, what: Do::C(CFn::Write) },
            Raw { name: "c_exit", args: &[I32], ret: UNIT, what: Do::C(CFn::Exit) },
            Raw { name: "c_stdout", args: &[], ret: USIZE, what: Do::C(CFn::Stdout) },
            Raw { name: "c_fwrite", args: &[USIZE, USIZE, USIZE, USIZE], ret: USIZE, what: Do::C(CFn::Fwrite) },
            Raw { name: "c_stdin", args: &[], ret: USIZE, what: Do::C(CFn::Stdin) },
            Raw { name: "c_getline", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::GetLine) },
            Raw { name: "c_posix_getline", args: &[USIZE, USIZE, USIZE], ret: I64, what: Do::C(CFn::PosixGetline) },
            Raw { name: "c_fsync", args: &[I32], ret: I32, what: Do::C(CFn::Fsync) },
            Raw { name: "c_syscall", args: &[I64, USIZE, USIZE, USIZE, USIZE, USIZE], ret: I64, what: Do::C(CFn::Syscall) },
            Raw { name: "c_posix_spawn", args: &[USIZE, USIZE, USIZE, USIZE, USIZE, USIZE], ret: I32, what: Do::C(CFn::PosixSpawn) },
            Raw { name: "c_fork", args: &[], ret: I32, what: Do::C(CFn::Fork) },
            Raw { name: "c_dup2", args: &[I32, I32], ret: I32, what: Do::C(CFn::Dup2) },
            Raw { name: "c_execve", args: &[USIZE, USIZE, USIZE], ret: I32, what: Do::C(CFn::Execve) },
            Raw { name: "c__exit", args: &[I32], ret: UNIT, what: Do::C(CFn::RawExit) },
            Raw { name: "c_actions_cwd_ptr", args: &[], ret: USIZE, what: Do::C(CFn::ActionsCwdPtr) },
            Raw { name: "c_pipe2", args: &[USIZE, I32], ret: I32, what: Do::C(CFn::Pipe2) },
            Raw { name: "c_signal", args: &[I32, USIZE], ret: USIZE, what: Do::C(CFn::Signal) },
            Raw { name: "c_ferror", args: &[USIZE], ret: I32, what: Do::C(CFn::Ferror) },
            Raw { name: "c_flush", args: &[USIZE], ret: I32, what: Do::C(CFn::Flush) },
            Raw { name: "c_argv", args: &[], ret: USIZE, what: Do::C(CFn::Argv) },
            Raw { name: "c_block", args: &[], ret: USIZE, what: Do::C(CFn::Block) },
            Raw { name: "c_attempt", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::Attempt) },
            Raw { name: "c_pthread_create", args: &[USIZE, USIZE, USIZE, USIZE], ret: I32, what: Do::C(CFn::ThreadCreate) },
            Raw { name: "c_pthread_join", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::ThreadJoin) },
            Raw { name: "c_pthread_detach", args: &[USIZE], ret: I32, what: Do::C(CFn::ThreadDetach) },
            Raw { name: "c_pthread_attr_init", args: &[USIZE], ret: I32, what: Do::C(CFn::ThreadAttrInit) },
            Raw { name: "c_pthread_attr_setstacksize", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::ThreadAttrStack) },
            Raw { name: "c_pthread_attr_destroy", args: &[USIZE], ret: I32, what: Do::C(CFn::ThreadAttrDrop) },
            Raw { name: "c_pthread_setname_np", args: &[USIZE], ret: I32, what: Do::C(CFn::ThreadName) },
            Raw { name: "c_pthread_key_create", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::KeyCreate) },
            Raw { name: "c_pthread_setspecific", args: &[USIZE, USIZE], ret: I32, what: Do::C(CFn::KeySet) },
            Raw { name: "c_sched_yield", args: &[], ret: I32, what: Do::C(CFn::Yield) },
            Raw { name: "c___ulock_wait", args: &[U32, USIZE, U64, U32], ret: I32, what: Do::C(CFn::WaitOn) },
            Raw { name: "c___ulock_wake", args: &[U32, USIZE, U64], ret: I32, what: Do::C(CFn::WakeOn) },
            Raw { name: "c_sysconf", args: &[I32], ret: I64, what: Do::C(CFn::Sysconf) },
            Raw { name: "c_atexit", args: &[USIZE, USIZE, USIZE], ret: I32, what: Do::C(CFn::AtExit) },
            Raw { name: "c_getenv", args: &[USIZE], ret: USIZE, what: Do::C(CFn::Getenv) },
            Raw { name: "malloc", args: &[USIZE], ret: USIZE, what: Do::C(CFn::Malloc) },
            Raw { name: "realloc", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::Realloc) },
            Raw { name: "free", args: &[USIZE], ret: UNIT, what: Do::C(CFn::Free) },
            Raw { name: "memcpy", args: &[USIZE, USIZE, USIZE], ret: UNIT, what: Do::C(CFn::Memcpy) },
            Raw { name: "memmove", args: &[USIZE, USIZE, USIZE], ret: UNIT, what: Do::C(CFn::Memmove) },
            Raw { name: "memset", args: &[USIZE, I32, USIZE], ret: UNIT, what: Do::C(CFn::Memset) },
            Raw { name: "memcmp", args: &[USIZE, USIZE, USIZE], ret: I32, what: Do::C(CFn::Memcmp) },
            Raw { name: "say", args: &[USIZE, REF_STR], ret: UNIT, what: Do::Say },
            Raw { name: "stop", args: &[REF_STR], ret: NEVER, what: Do::Stop },
            Raw { name: "alphabetic", args: &[], ret: USIZE, what: Do::Table(0) },
            Raw { name: "numeric", args: &[], ret: USIZE, what: Do::Table(1) },
            Raw { name: "unprintable", args: &[], ret: USIZE, what: Do::Table(2) },
            Raw { name: "upper", args: &[], ret: USIZE, what: Do::Table(3) },
            Raw { name: "lower", args: &[], ret: USIZE, what: Do::Table(4) },
            Raw { name: "cased", args: &[], ret: USIZE, what: Do::Table(5) },
            Raw { name: "case_ignorable", args: &[], ret: USIZE, what: Do::Table(6) },
            Raw { name: "upper_of", args: &[], ret: USIZE, what: Do::Table(7) },
            Raw { name: "lower_of", args: &[], ret: USIZE, what: Do::Table(8) },
            Raw { name: "upper_long", args: &[], ret: USIZE, what: Do::Table(9) },
            Raw { name: "format_f64", args: &[F64, USIZE], ret: USIZE, what: Do::Format(Ty::F64, false) },
            Raw { name: "format_f32", args: &[F32, USIZE], ret: USIZE, what: Do::Format(Ty::F32, false) },
            Raw { name: "fixed_0", args: &[F64, USIZE], ret: USIZE, what: Do::Fixed(0) },
            Raw { name: "fixed_1", args: &[F64, USIZE], ret: USIZE, what: Do::Fixed(1) },
            Raw { name: "fixed_2", args: &[F64, USIZE], ret: USIZE, what: Do::Fixed(2) },
            Raw { name: "fixed_3", args: &[F64, USIZE], ret: USIZE, what: Do::Fixed(3) },
            Raw { name: "fixed_4", args: &[F64, USIZE], ret: USIZE, what: Do::Fixed(4) },
            Raw { name: "fixed_5", args: &[F64, USIZE], ret: USIZE, what: Do::Fixed(5) },
            Raw { name: "fixed_6", args: &[F64, USIZE], ret: USIZE, what: Do::Fixed(6) },
            Raw { name: "fixed_all", args: &[F64, USIZE], ret: USIZE, what: Do::Fixed(1074) },
            Raw { name: "strtod", args: &[USIZE, USIZE], ret: F64, what: Do::C(CFn::Strtod) },
            Raw { name: "strtof", args: &[USIZE, USIZE], ret: F32, what: Do::C(CFn::Strtof) },
            Raw { name: "c_asin", args: &[F64], ret: F64, what: Do::C(CFn::Asin) },
            Raw { name: "c_acos", args: &[F64], ret: F64, what: Do::C(CFn::Acos) },
            Raw { name: "c_atan", args: &[F64], ret: F64, what: Do::C(CFn::Atan) },
            Raw { name: "c_sinh", args: &[F64], ret: F64, what: Do::C(CFn::Sinh) },
            Raw { name: "c_cosh", args: &[F64], ret: F64, what: Do::C(CFn::Cosh) },
            Raw { name: "c_tanh", args: &[F64], ret: F64, what: Do::C(CFn::Tanh) },
            Raw { name: "c_asinh", args: &[F64], ret: F64, what: Do::C(CFn::Asinh) },
            Raw { name: "c_acosh", args: &[F64], ret: F64, what: Do::C(CFn::Acosh) },
            Raw { name: "c_exp2", args: &[F64], ret: F64, what: Do::C(CFn::Exp2) },
            Raw { name: "c_expm1", args: &[F64], ret: F64, what: Do::C(CFn::ExpM1) },
            Raw { name: "c_log1p", args: &[F64], ret: F64, what: Do::C(CFn::Ln1p) },
            Raw { name: "c_cbrt", args: &[F64], ret: F64, what: Do::C(CFn::Cbrt) },
            Raw { name: "c_hypot", args: &[F64, F64], ret: F64, what: Do::C(CFn::Hypot) },
            Raw { name: "c_fma", args: &[F64, F64, F64], ret: F64, what: Do::C(CFn::Fma) },
            Raw { name: "c_asinf", args: &[F32], ret: F32, what: Do::C(CFn::AsinF) },
            Raw { name: "c_acosf", args: &[F32], ret: F32, what: Do::C(CFn::AcosF) },
            Raw { name: "c_atanf", args: &[F32], ret: F32, what: Do::C(CFn::AtanF) },
            Raw { name: "c_sinhf", args: &[F32], ret: F32, what: Do::C(CFn::SinhF) },
            Raw { name: "c_coshf", args: &[F32], ret: F32, what: Do::C(CFn::CoshF) },
            Raw { name: "c_tanhf", args: &[F32], ret: F32, what: Do::C(CFn::TanhF) },
            Raw { name: "c_asinhf", args: &[F32], ret: F32, what: Do::C(CFn::AsinhF) },
            Raw { name: "c_acoshf", args: &[F32], ret: F32, what: Do::C(CFn::AcoshF) },
            Raw { name: "c_exp2f", args: &[F32], ret: F32, what: Do::C(CFn::Exp2F) },
            Raw { name: "c_expm1f", args: &[F32], ret: F32, what: Do::C(CFn::ExpM1F) },
            Raw { name: "c_log1pf", args: &[F32], ret: F32, what: Do::C(CFn::Ln1pF) },
            Raw { name: "c_cbrtf", args: &[F32], ret: F32, what: Do::C(CFn::CbrtF) },
            Raw { name: "c_hypotf", args: &[F32, F32], ret: F32, what: Do::C(CFn::HypotF) },
            Raw { name: "debug_f64", args: &[F64, USIZE], ret: USIZE, what: Do::Format(Ty::F64, true) },
            Raw { name: "debug_f32", args: &[F32, USIZE], ret: USIZE, what: Do::Format(Ty::F32, true) },
            Raw { name: "clz_8", args: &[U8], ret: U32, what: Do::Bit(BitOp::LeadingZeros, Ty::U8) },
            Raw { name: "clz_16", args: &[U16], ret: U32, what: Do::Bit(BitOp::LeadingZeros, Ty::U16) },
            Raw { name: "clz_32", args: &[U32], ret: U32, what: Do::Bit(BitOp::LeadingZeros, Ty::U32) },
            Raw { name: "clz_64", args: &[U64], ret: U32, what: Do::Bit(BitOp::LeadingZeros, Ty::U64) },
            Raw { name: "ctz_8", args: &[U8], ret: U32, what: Do::Bit(BitOp::TrailingZeros, Ty::U8) },
            Raw { name: "ctz_16", args: &[U16], ret: U32, what: Do::Bit(BitOp::TrailingZeros, Ty::U16) },
            Raw { name: "ctz_32", args: &[U32], ret: U32, what: Do::Bit(BitOp::TrailingZeros, Ty::U32) },
            Raw { name: "ctz_64", args: &[U64], ret: U32, what: Do::Bit(BitOp::TrailingZeros, Ty::U64) },
            Raw { name: "popcnt_8", args: &[U8], ret: U32, what: Do::Bit(BitOp::CountOnes, Ty::U8) },
            Raw { name: "popcnt_16", args: &[U16], ret: U32, what: Do::Bit(BitOp::CountOnes, Ty::U16) },
            Raw { name: "popcnt_32", args: &[U32], ret: U32, what: Do::Bit(BitOp::CountOnes, Ty::U32) },
            Raw { name: "popcnt_64", args: &[U64], ret: U32, what: Do::Bit(BitOp::CountOnes, Ty::U64) },
            Raw { name: "bswap_8", args: &[U8], ret: U8, what: Do::Bit(BitOp::SwapBytes, Ty::U8) },
            Raw { name: "bswap_16", args: &[U16], ret: U16, what: Do::Bit(BitOp::SwapBytes, Ty::U16) },
            Raw { name: "bswap_32", args: &[U32], ret: U32, what: Do::Bit(BitOp::SwapBytes, Ty::U32) },
            Raw { name: "bswap_64", args: &[U64], ret: U64, what: Do::Bit(BitOp::SwapBytes, Ty::U64) },
            Raw { name: "rbit_8", args: &[U8], ret: U8, what: Do::Bit(BitOp::ReverseBits, Ty::U8) },
            Raw { name: "rbit_16", args: &[U16], ret: U16, what: Do::Bit(BitOp::ReverseBits, Ty::U16) },
            Raw { name: "rbit_32", args: &[U32], ret: U32, what: Do::Bit(BitOp::ReverseBits, Ty::U32) },
            Raw { name: "rbit_64", args: &[U64], ret: U64, what: Do::Bit(BitOp::ReverseBits, Ty::U64) },
            Raw { name: "rotl_8", args: &[U8, U32], ret: U8, what: Do::Rotate(true, Ty::U8) },
            Raw { name: "rotl_16", args: &[U16, U32], ret: U16, what: Do::Rotate(true, Ty::U16) },
            Raw { name: "rotl_32", args: &[U32, U32], ret: U32, what: Do::Rotate(true, Ty::U32) },
            Raw { name: "rotl_64", args: &[U64, U32], ret: U64, what: Do::Rotate(true, Ty::U64) },
            Raw { name: "rotr_8", args: &[U8, U32], ret: U8, what: Do::Rotate(false, Ty::U8) },
            Raw { name: "rotr_16", args: &[U16, U32], ret: U16, what: Do::Rotate(false, Ty::U16) },
            Raw { name: "rotr_32", args: &[U32, U32], ret: U32, what: Do::Rotate(false, Ty::U32) },
            Raw { name: "rotr_64", args: &[U64, U32], ret: U64, what: Do::Rotate(false, Ty::U64) },
            Raw { name: "umulh", args: &[U64, U64], ret: U64, what: Do::MulHi(Ty::U64) },
            Raw { name: "smulh", args: &[I64, I64], ret: I64, what: Do::MulHi(Ty::I64) },
            Raw { name: "fma_f64", args: &[F64, F64, F64], ret: F64, what: Do::Fma(Ty::F64) },
            Raw { name: "fma_f32", args: &[F32, F32, F32], ret: F32, what: Do::Fma(Ty::F32) },
        ]
    };
}
/// For an ordinary Raw node (op = 0), `Node::a` indexes this table.
pub static RAW: &[Raw] = memory! {
    Bool BOOL, "load_bool" "store_bool"
    I8 7, "load_i8" "store_i8"
    U8 U8, "load_u8" "store_u8"
    I16 9, "load_i16" "store_i16"
    U16 10, "load_u16" "store_u16"
    I32 I32, "load_i32" "store_i32"
    U32 3, "load_u32" "store_u32"
    I64 I64, "load_i64" "store_i64"
    U64 5, "load_u64" "store_u64"
    Usize USIZE, "load_usize" "store_usize"
    F64 F64, "load_f64" "store_f64"
};


/// Sets of characters, each a line; see `in_table`.
pub const TABLES: &str = include_str!("tables.txt");

macro_rules! functions {
    ($($id:ident)*) => {
        #[allow(non_camel_case_types)]
        #[repr(u32)]
        enum Number { $($id),* }
        /// The functions, by what the source calls them.
        #[allow(non_upper_case_globals)]
        pub mod f { $(#[allow(dead_code)] pub const $id: super::SymId = super::SymId(super::Number::$id as u32);)* }
        pub(crate) const NAMES: &[&str] = &[$(stringify!($id)),*];
    };
}
// In the order of the source.
functions! {
    grown room_told room_unsure grown_bytes grown_large doubled resize lengthen overflow no_memory reserve widen widen_exactly fresh copy_of free_all forget forget_as copy_all
    char_len encode encode_long decode before to_upper to_lower
    is_ascii is_digit is_upper is_lower is_letter is_letter_or_digit is_hex is_ascii_white is_punctuation is_graphic is_control
    is_white is_alphabetic is_numeric is_alphanumeric entry in_table
    is_uppercase is_lowercase case_of upper_case lower_case ends_word upper_all lower_all
    same_bytes copy_bytes find_byte rfind_byte count_byte same_text order_text starts_with ends_with bad_cut find after_match trim_start trim_end word_end line_size line_text
    splits_char count_chars count_chars_long count_chars_packets first_chars
    room put put_char put_many shorten gap join repeat replace upper_text lower_text
    put_bool digit_pair put_i64 put_long put_u64 put_f64 put_f64_debug put_f32 put_f32_debug put_radix put_plus pad zeros put_escaped put_debug put_debug_char
    first_char last_char nth_char is_char digit digit_char rfind parse_int digits_end float_copy parse_f64 parse_f32 is_named parse_bool parse_char put_fault
    product_fits signed_product_fits power power_fits smaller larger
    begin assert_open assert_ints assert_uints index_message lengths_message range_message cut_message
    text_len is_pretty fmt_done fmt_text fmt_bool fmt_char fmt_i64 fmt_u64 fmt_f64 fmt_f32 fmt_quoted fmt_fault fmt_put item item_done indent items_done should_round put_fixed finish_exp put_f64_exp put_f32_exp put_i64_exp put_u64_exp
    u128_mul_fits i128_mul_fits u128_div64 u128_divrem i128_divrem u128_to_f64 i128_to_f64 u128_to_f32 i128_to_f32 f64_to_u128 f64_to_i128 put_u64_pad19 put_u128 put_i128 put_radix128 put_u128_exp put_i128_exp fmt_u128 fmt_i128 fmt_debug_int fmt_debug_int128 parse_u128 u128_pow u128_pow_fits load_u128 store_u128 load_i128 store_i128
    sort_texts text_below swap_texts write_stderr
    sort_bool sort_i8 sort_u8 sort_i16 sort_u16 sort_i32 sort_u32 sort_i64 sort_u64 sort_usize sort_i128 sort_u128
}

/// Does release code have this function only once, instead of a copy at every call? The loop it gets there is long, and knowing
/// the arguments makes it no shorter.
pub fn stays_alone(sym: SymId) -> bool { sym == f::count_chars_long }
/// Another function with the same result that release code is made from, because the optimizer can do more with it.
pub fn in_release(sym: SymId) -> Option<&'static IrFn> {
    static PACKETS: OnceLock<Option<IrFn>> = OnceLock::new();
    if sym != f::count_chars_long { return None }
    PACKETS.get_or_init(|| { let mut ir = function(f::count_chars_packets)?.ir; ir.sym = sym; Some(ir) }).as_ref()
}

/// The function that sorts numbers of this type.
pub fn sort(ty: Ty) -> SymId {
    match ty {
        Ty::I8 => f::sort_i8, Ty::U8 => f::sort_u8, Ty::I16 => f::sort_i16, Ty::U16 => f::sort_u16, Ty::I32 => f::sort_i32, Ty::U32 => f::sort_u32,
        Ty::I64 => f::sort_i64, Ty::U64 => f::sort_u64, Ty::Usize => f::sort_usize, _ => f::sort_bool,
    }
}

pub(crate) const LIB_SRC: &str = include_str!("library.pon");
pub(crate) const SORT_SRC: &str = include_str!("sort.pon");

pub(crate) struct Library { pub(crate) src: &'static str, pub(crate) items: Vec<Item>, pub(crate) sigs: Sigs }

pub(crate) fn build_library_checked(lib_src: &'static str) -> Result<Library, Vec<String>> {
    let mut sigs = Sigs::for_library();
    let items = scan(lib_src, false).map_err(|diags| {
        diags.iter().map(|d| crate::instance::format_pon_diag("crates/pon_front/src/library.pon", 1, 0, lib_src, d)).collect::<Vec<_>>()
    })?;
    for i in &items {
        let s = sigs.intern(&i.name);
        sigs.set(s, Some(i.sig.clone()));
    }
    for n in &NAMES[items.len()..] { sigs.intern(n); }
    Ok(Library { src: lib_src, items, sigs })
}

pub(crate) fn library_live() -> &'static Library {
    static LIBRARY: OnceLock<Library> = OnceLock::new();
    LIBRARY.get_or_init(|| build_library_checked(LIB_SRC).unwrap_or_else(|e| panic!("library.pon scan failed:\n{}", e.join("\n"))))
}

/// The function that `std.pon` calls `lib::name`.
pub fn named(name: &[u8]) -> Option<(SymId, &'static crate::FnSig)> {
    if let Some(p) = crate::pre::get() {
        let i = NAMES[..p.lib_named_count].iter().position(|n| n.as_bytes() == name)?;
        return match p.lib_sig(i) { Some(crate::Sig::Fn(f)) => Some((SymId(i as u32), f)), _ => None };
    }
    let l = library_live();
    let i = NAMES[..l.items.len()].iter().position(|n| n.as_bytes() == name)?;
    match &l.items[i].sig { crate::Sig::Fn(f) => Some((SymId(i as u32), f)), _ => None }
}
pub fn signature(sym: SymId) -> Option<&'static crate::Sig> {
    if let Some(p) = crate::pre::get() { return p.lib_sig(sym.0 as usize) }
    library_live().items.get(sym.0 as usize).map(|i| &i.sig)
}
pub fn name(sym: SymId) -> &'static str { NAMES.get(sym.0 as usize).unwrap_or(&"") }

pub fn function(sym: SymId) -> Option<Lowered> {
    let mut low = if let Some(p) = crate::pre::get() { p.lib_ir(sym.0 as usize)? } else { function_live(sym)? };
    // They are made once for all programs, but only some have to know that these texts last.
    if pon_ir::cleanup() {
        let texts: Vec<_> = low.ir.insts.iter().filter_map(|i| match i { Inst::PanicBytes { len, .. } => Some(len.0 as usize), _ => None }).collect();
        for i in texts { if let Inst::Const { bits, .. } = &mut low.ir.insts[i] { *bits |= pon_ir::LASTS } }
    }
    Some(low)
}

pub(crate) fn function_checked(l: &Library, sort_src: &str, sym: SymId) -> Result<Lowered, Vec<String>> {
    if let Some(i) = l.items.get(sym.0 as usize) {
        let text = &l.src[i.start as usize..i.end as usize];
        let base_line = l.src[..i.start as usize].bytes().filter(|&b| b == b'\n').count() as u32 + 1;
        return lower_fn(text, i, &l.sigs).map_err(|diags| {
            diags.iter().map(|d| crate::instance::format_pon_diag("crates/pon_front/src/library.pon", base_line, i.col, text, d)).collect()
        });
    }
    let Some(ty) = name(sym).strip_prefix("sort_") else {
        return Err(vec![format!("missing library function `{}`", name(sym))]);
    };
    let size = match ty { "bool" | "i8" | "u8" => "1", "i16" | "u16" => "2", "i32" | "u32" => "4", "i128" | "u128" => "16", _ => "8" };
    let top = if ty.starts_with('i') { "128" } else { "0" };
    let src = sort_src.replace("_T", &format!("_{ty}")).replace("SIZE", size).replace("TOP", top);
    let items = scan(&src, false).map_err(|diags| {
        diags.iter().map(|d| crate::instance::format_pon_diag("crates/pon_front/src/sort.pon", 1, 0, &src, d)).collect::<Vec<_>>()
    })?;
    let Some(i) = items.first() else {
        return Err(vec![format!("crates/pon_front/src/sort.pon: no item found for `{}`", name(sym))]);
    };
    let text = &src[i.start as usize..i.end as usize];
    let base_line = src[..i.start as usize].bytes().filter(|&b| b == b'\n').count() as u32 + 1;
    lower_fn(text, i, &l.sigs).map_err(|diags| {
        diags.iter().map(|d| crate::instance::format_pon_diag("crates/pon_front/src/sort.pon", base_line, i.col, text, d)).collect()
    })
}

pub(crate) fn function_live(sym: SymId) -> Option<Lowered> {
    function_checked(library_live(), SORT_SRC, sym).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_of_it_compiles() {
        let l = library_live();
        let names: Vec<&str> = l.items.iter().map(|i| &*i.name).collect();
        assert_eq!(names, NAMES[..f::sort_bool.0 as usize]);
        assert!(NAMES.len() <= crate::LIBRARY as usize);
        for (k, n) in NAMES.iter().enumerate() {
            let sym = SymId(k as u32);
            assert!(function_live(sym).is_some_and(|f| f.ir.sym == sym), "{n}: {:?}", l.items.get(k).map(|i| lower_fn(&l.src[i.start as usize..i.end as usize], i, &l.sigs).err()));
        }
        // The methods that ask about a character find their function by its position.
        let count = crate::builtin::METHODS.iter().filter(|m| m.name.starts_with("is_") && m.on & crate::builtin::CHAR != 0).count();
        assert_eq!((f::is_ascii.0 + count as u32, name(f::is_ascii)), (f::entry.0, "is_ascii"));
    }

    /// The tables say the same as Rust. If a new version of Unicode changes that, the
    /// lines printed here replace those in `tables.txt`.
    #[test]
    fn tables_match_rust() {
        let written = |numbers: Vec<u32>| [numbers.len() as u32].iter().chain(&numbers).flat_map(|n| [18, 12, 6, 0].map(|k| char::from((n >> k & 63) as u8 + 48))).collect::<String>();
        let table = |has: &dyn Fn(char) -> bool| {
            let (mut ends, mut on) = (vec![], false);
            for i in 0..0x110000 {
                if let Some(c) = char::from_u32(i) && has(c) != on { on = !on; ends.push(i) }
            }
            written(ends)
        };
        // Runs of characters that all lie as far from the ones they become: the first, the one after the last, and
        // twice that distance plus 2^22, or one more than that if only every second character is meant.
        let runs = |of: &dyn Fn(char) -> Vec<char>| {
            let mut all: Vec<[u32; 3]> = vec![];
            for c in (128..0x110000).filter_map(char::from_u32) {
                let to = of(c);
                if to.len() != 1 || to[0] == c { continue }
                let (i, far) = (c as u32, (to[0] as i32 - c as i32 + (1 << 21)) as u32 * 2);
                match all.last_mut() {
                    Some(r) if r[2] == far && r[1] == i => r[1] = i + 1,
                    Some(r) if r[2] | 1 == far + 1 && r[1] + 1 == i && (r[2] & 1 == 1 || r[1] == r[0] + 1) => (r[1], r[2]) = (i + 1, far + 1),
                    _ => all.push([i, i + 1, far]),
                }
            }
            written(all.concat())
        };
        // What only the rule for a `Σ` at the end of a word shows: does the `Σ` follow something with a case?
        let ends_word = |s: String| s.to_lowercase().ends_with('ς');
        let ignorable = |c: char| ends_word(format!("a{c}Σ")) && !ends_word(format!("{c}Σ"));
        let long: Vec<u32> = ('\0'..=char::MAX).filter(|c| c.to_uppercase().count() > 1).flat_map(|c| {
            let mut all = vec![c as u32];
            all.extend(c.to_uppercase().map(|c| c as u32));
            all.resize(4, 0);
            all
        }).collect();
        let want = [table(&|c| c.is_alphabetic()), table(&|c| c.is_numeric()), table(&|c| format!("{c:?}").starts_with("'\\u")),
            table(&|c| c.is_uppercase()), table(&|c| c.is_lowercase()), table(&|c| ends_word(format!("{c}Σ"))), table(&ignorable),
            runs(&|c| c.to_uppercase().collect()), runs(&|c| c.to_lowercase().collect()), written(long)].join("\n");
        assert!(TABLES.trim_end() == want, "tables.txt should be\n{want}");
    }
}
