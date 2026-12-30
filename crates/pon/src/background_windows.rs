//! Hands commands to the background process, starts it and ends it. See `place_windows.rs` for where it is.
use crate::daemon::MAX_SOURCE;
use crate::exec::{self, Cmd, Done, Request};
use crate::place::{self, Place};
use crate::proto::{self, Cut};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};

/// Have the background process do it. Err says why it could not; nothing has been printed in that case, and no test started. Only tests run
/// there: a program is started here, where its console is.
pub fn ask(req: &Request, mut file: &File) -> Result<Done, String> {
    let place = Place::find()?;
    let source = crate::files::source(req.file.as_ref(), file).map_err(|e| format!("cannot read the file: {e}"))?;
    if source.len() > MAX_SOURCE { return Err("the file is too large".into()) }
    let path = std::fs::canonicalize(&req.file).map_err(|e| format!("cannot find the full name of the file: {e}"))?;
    let given = std::path::absolute(&req.file).map_err(|e| format!("cannot find the full name of the file: {e}"))?;
    let bytes = |p: &Path| -> Vec<u8> { p.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect() };
    let (path, base) = (bytes(&path), bytes(given.parent().ok_or("the file has no folder")?));
    let mut message = if req.cmd == Cmd::Test {
        proto::encode(place.key, &Request { process: pon_link::home()?, ..req.clone() })
    } else {
        proto::encode(place.key, req)
    };
    if message.len() > proto::MAX_REQUEST { return Err("there are too many variables".into()) }
    for part in [&path, &base, &source] {
        message.extend_from_slice(&(part.len() as u32).to_le_bytes());
        message.extend_from_slice(part);
    }
    let pipe = connect(&place)?;
    (&pipe).write_all(&message).map_err(|e| format!("it hung up: {e}"))?;
    match proto::read_answer(|b| (&pipe).read(b)) {
        Err(Cut::Asking) if req.variables.is_none() => {
            io::Seek::rewind(&mut file).map_err(|e| format!("cannot read the file again: {e}"))?;
            ask(&Request { variables: Some(proto::variables()), ..req.clone() }, file)
        }
        Err(Cut::Testing) => Ok(exec::tests_interrupted(req)),
        answer => answer.map_err(|_| "it stopped before answering".into()),
    }
}

fn connect(place: &Place) -> Result<File, String> {
    let e = match place.connect() {
        Ok(p) => return Ok(p),
        Err(e) => e,
    };
    if e.kind() != io::ErrorKind::NotFound { return Err(format!("cannot connect: {e}")) }
    let exe = std::env::current_exe().map_err(|e| format!("cannot start it: {e}"))?;
    let process = pon_link::start_alone(&exe, &format!("__daemon {:x} {:x}", place.scope, place.key)).map_err(|e| format!("cannot start it: {e}"))?;
    let begun = Instant::now();
    loop {
        // It ends at once if another one was faster, which then answers.
        let ended = place::has_ended(&process, Duration::ZERO);
        match place.connect() {
            Ok(p) => return Ok(p),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(format!("cannot connect after starting it: {e}")),
            Err(_) if ended || begun.elapsed() > Duration::from_secs(3) => return Err("cannot start it: it gave no sign of life".into()),
            Err(_) => std::thread::sleep(Duration::from_millis(1)),
        }
    }
}

/// `pon stop`: end every background process of this user, whatever its version.
pub fn stop() -> i32 {
    let all = match place::all() {
        Ok(all) => all,
        Err(e) => return crate::client::fail(false, "cannot-stop", &format!("cannot look for background processes: {e}"), None),
    };
    let mut stopped = 0;
    for name in all {
        let Ok(pipe) = place::connect(&name) else { continue };
        let Some(process) = place::server_process(&pipe) else { continue };
        if (&pipe).write_all(proto::STOP).is_err() || !place::has_ended(&process, Duration::from_secs(2)) {
            place::end(&process);
            place::has_ended(&process, Duration::from_secs(2));
        }
        stopped += 1;
    }
    match stopped {
        0 => println!("no background process was running"),
        n => println!("stopped {n} background process{}", if n == 1 { "" } else { "es" }),
    }
    0
}
