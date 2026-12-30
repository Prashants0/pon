//! Hands commands to the background process, starts it and ends it.
use crate::client::fail;
use crate::exec::{self, Done, Request};
use crate::place::{self, Place};
use crate::proto::{self, Cut};
use crate::sys;
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Have the background process do it. Err says why it could not; nothing has
/// been printed or run in that case, not even a test.
pub fn ask(req: &Request, file: &File) -> Result<Done, String> {
    let place = Place::find()?;
    let message = proto::encode(place.key, req);
    if message.len() > proto::MAX_REQUEST { return Err("the file name is too long".into()); }
    let cwd = File::open(".").map_err(|e| format!("cannot open the current directory: {e}"))?;
    let sock = connect(&place)?;
    let fds = [0, 1, 2, cwd.as_raw_fd(), file.as_raw_fd()];
    sys::send_with_fds(sock.as_raw_fd(), &message, &fds).map_err(|e| format!("it hung up: {e}"))?;
    drop(cwd);

    match proto::read_answer(|b| sys::read_fd(sock.as_raw_fd(), b)) {
        Err(Cut::Asking) if req.variables.is_none() => {
            // It has moved our read position.
            io::Seek::rewind(&mut &*file).map_err(|e| format!("cannot read the file again: {e}"))?;
            ask(&Request { variables: Some(proto::variables()), ..req.clone() }, file)
        }
        Err(Cut::Asking) => Err("it did not understand the variables of the environment".into()),
        Ok(done) => Ok(done),
        Err(Cut::Before) => Err("it stopped before answering".into()),
        Err(Cut::Testing) => Ok(exec::tests_interrupted(req)),
        // The program may have printed already, so starting over could repeat its output.
        Err(Cut::Running(pid)) => {
            sys::kill(pid);
            let err = "pon: the background process stopped while the program was running, so its output is incomplete; run it again\n";
            Ok(Done { err: err.into(), code: 2, ..Done::default() })
        }
    }
}

fn connect(place: &Place) -> Result<OwnedFd, String> {
    let e = match place.connect() {
        Ok(s) => return Ok(s),
        Err(e) => e,
    };
    if !matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) { return Err(format!("cannot connect: {e}")); }
    start(place).map_err(|e| format!("cannot start it: {e}"))?;
    place.connect().map_err(|e| format!("cannot connect after starting it: {e}"))
}

/// Start the background process and wait until it, or another one, is listening.
fn start(place: &Place) -> io::Result<()> {
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg("__daemon").arg(&place.dir).arg(format!("{:x}", place.key)).env_clear();
    if let Some(v) = std::env::var_os("PON_IDLE_MS") { cmd.env("PON_IDLE_MS", v); }
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let pipe = OwnedFd::from(child.stdout.ok_or(io::ErrorKind::Other)?);
    let mut b = [0];
    if !sys::wait_readable(pipe.as_raw_fd(), Duration::from_secs(3)) || sys::read_fd(pipe.as_raw_fd(), &mut b)? != 1 {
        return Err(io::Error::other("it gave no sign of life"));
    }
    Ok(())
}

/// `pon stop`: end every background process of this user, whatever its version.
pub fn stop() -> i32 {
    let dir = match place::socket_dir() {
        Ok(d) => d,
        Err(e) => return fail(false, "cannot-stop", &e, None),
    };
    let mut stopped = 0;
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "sock") { continue; }
        let Ok(sock) = place::connect(&path) else { continue };
        let pid = sys::peer_pid(sock.as_raw_fd());
        if sys::send_with_fds(sock.as_raw_fd(), proto::STOP, &[]).is_err() { continue; }
        // It closes the connection by exiting.
        let gone = sys::wait_readable(sock.as_raw_fd(), Duration::from_secs(2));
        if !gone { if let Some(pid) = pid { sys::kill(pid); } }
        stopped += 1;
    }
    match stopped {
        0 => println!("no background process was running"),
        n => println!("stopped {n} background process{}", if n == 1 { "" } else { "es" }),
    }
    0
}
