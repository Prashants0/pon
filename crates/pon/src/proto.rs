//! Messages between a command and the background process.
//!
//! Request: u32 length, then the body, with five descriptors attached: stdin,
//! stdout, stderr, working directory, source file. Answer: any number of
//! frames, each a tag byte, a u32 length and that many bytes.
//!
//! On Windows there are no descriptors. After the request come the full name of the file and its text,
//! each with its length before it.
use crate::exec::{Cmd, Done, Request};
use pon_front::macros::{Outside, Variables};
use std::io;
use std::time::Duration;

/// Shared by every version of Pon, so that `pon stop` reaches old ones too.
pub const STOP: &[u8] = b"\x08\0\0\0PON STOP";
pub const FDS: usize = 5;
/// Larger requests are refused.
pub const MAX_REQUEST: usize = 1 << 20;

pub const OUT: u8 = b'O';
pub const ERR: u8 = b'E';
pub const BINARY: u8 = b'B';
/// The program has started; carries its process id.
pub const STARTED: u8 = b'S';
/// Tests start now.
pub const TESTING: u8 = b'T';
/// Last frame: the program asks for variables of the environment with `env!`, which the command has to send. Nothing was done.
pub const ASKING: u8 = b'V';
/// How many examples are in the doc comments of a library.
pub const EXAMPLES: u8 = b'D';
/// Last frame; carries the exit code.
pub const EXIT: u8 = b'X';

pub fn encode(key: u64, r: &Request) -> Vec<u8> {
    let mut b = vec![0; 4];
    b.extend_from_slice(b"PON DO  ");
    b.extend_from_slice(&key.to_le_bytes());
    b.push(r.cmd as u8);
    b.push(r.json as u8);
    b.push(r.time as u8);
    b.push(r.release as u8);
    b.extend_from_slice(&(r.limit.as_nanos().min(u64::MAX as u128) as u64).to_le_bytes());
    b.extend_from_slice(r.file.as_bytes());
    b.push(0);
    match &r.variables {
        Some(v) => { b.extend_from_slice(&(v.len() as u32 + 1).to_le_bytes()); b.extend_from_slice(v); }
        None => b.extend_from_slice(&[0; 4]),
    }
    r.crates.write(&mut b);
    b.extend_from_slice(&r.process);
    let len = (b.len() - 4) as u32;
    b[..4].copy_from_slice(&len.to_le_bytes());
    b
}

/// `body` excludes the length. None for anything we do not understand.
pub fn decode(key: u64, body: &[u8]) -> Option<Request> {
    let rest = body.strip_prefix(b"PON DO  ")?.strip_prefix(&key.to_le_bytes())?;
    let (&[cmd, json, time, release], rest) = rest.split_first_chunk::<4>()?;
    let (limit, file) = rest.split_first_chunk::<8>()?;
    let end = file.iter().position(|&b| b == 0)?;
    let (len, rest) = file[end + 1..].split_first_chunk::<4>()?;
    let len = u32::from_le_bytes(*len) as usize;
    let (variables, process) = rest.split_at_checked(len.saturating_sub(1))?;
    let file = &file[..end];
    let (crates, process) = crate::files::Crates::read(process)?;
    Some(Request {
        process: process.to_vec(), crates,
        variables: (len > 0).then(|| variables.to_vec()),
        cmd: [Cmd::Check, Cmd::Build, Cmd::Run, Cmd::Test].into_iter().find(|&c| c as u8 == cmd)?,
        json: json != 0, time: time != 0, release: release != 0,
        target: pon_ir::Platform::host(),
        limit: Duration::from_nanos(u64::from_le_bytes(*limit)),
        file: String::from_utf8(file.to_vec()).ok()?,
    })
}

/// What macros may ask for, on the side of the background process.
pub fn outside(r: &mut Request, folder: Option<std::path::PathBuf>) -> Outside {
    Outside { folder, variables: r.variables.take().map_or(Variables::Unknown, Variables::Given), ..Outside::default() }
}
/// All variables of this process, for `ASKING`.
pub fn variables() -> Vec<u8> {
    let mut all = vec![];
    for (name, value) in std::env::vars_os() {
        for part in [name.as_encoded_bytes(), b"=", value.as_encoded_bytes(), b"\0"] { all.extend_from_slice(part) }
    }
    all
}

pub fn frame(out: &mut Vec<u8>, tag: u8, body: &[u8]) {
    out.push(tag);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
}

/// All of an answer but `STARTED` and `TESTING`.
pub fn answer(out: &mut Vec<u8>, d: &Done) {
    for (tag, text) in [(OUT, d.out.as_bytes()), (ERR, d.err.as_bytes())] {
        if !text.is_empty() { frame(out, tag, text); }
    }
    if let Some(b) = &d.binary { frame(out, BINARY, b); }
    if d.examples > 0 { frame(out, EXAMPLES, &(d.examples as i32).to_le_bytes()) }
    frame(out, EXIT, &d.code.to_le_bytes());
}

/// What had happened when an answer broke off.
#[derive(Debug, PartialEq)]
pub enum Cut { /** Nothing. */ Before, /** `ASKING` came. */ Asking, /** Tests had started, maybe. */ Testing, /** The program with this process id had. */ Running(i32) }

/// Read an answer. Err if it is not whole.
pub fn read_answer(mut read: impl FnMut(&mut [u8]) -> io::Result<usize>) -> Result<Done, Cut> {
    let mut done = Done::default();
    let mut so_far = Cut::Before;
    let (mut buf, mut at) = (vec![], 0);
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        while let Some((tag, body)) = take_frame(&buf, &mut at) {
            let b: &[u8] = &buf[body];
            let number = || b.try_into().map(i32::from_le_bytes).unwrap_or(2);
            match tag {
                OUT => done.out.push_str(&String::from_utf8_lossy(b)),
                ERR => done.err.push_str(&String::from_utf8_lossy(b)),
                BINARY => done.binary = Some(b.to_vec()),
                EXAMPLES => done.examples = number() as usize,
                STARTED => so_far = Cut::Running(number()),
                TESTING => so_far = Cut::Testing,
                ASKING => return Err(Cut::Asking),
                EXIT => { done.code = number(); return Ok(done); }
                _ => {}
            }
        }
        match read(&mut chunk) {
            Ok(n) if n > 0 => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            _ => return Err(so_far),
        }
    }
}

/// Take one whole frame off the front of `buf`, if there is one.
pub fn take_frame(buf: &[u8], at: &mut usize) -> Option<(u8, std::ops::Range<usize>)> {
    let head = buf.get(*at..*at + 5)?;
    let len = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    let body = *at + 5..*at + 5 + len;
    if buf.len() < body.end { return None; }
    *at = body.end;
    Some((head[0], body))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let r = Request { process: vec![0, 255], variables: None, cmd: Cmd::Test, json: true, time: false, release: true, target: pon_ir::Platform::host(), limit: Duration::from_millis(1500), file: "a é.pon".into(),
            crates: crate::files::Crates { is: crate::files::About { bare: true, examples: true, main: false, shown: "a/é.rs".into(), features: vec!["f".into()], variables: [("A".into(), "".into())].into() }, names: vec![("é".into(), 1)], others: ["a¹", "b¹2"].map(|p| crate::files::Crate { path: p.into(), file: format!("../{p}/src/lib.rs").into(), names: vec![("x".into(), 0)], is: Default::default() }).into() } };
        let b = encode(7, &r);
        assert_eq!(u32::from_le_bytes(b[..4].try_into().unwrap()) as usize, b.len() - 4);
        assert_eq!(decode(7, &b[4..]), Some(r.clone()));
        assert_eq!(decode(8, &b[4..]), None);
        for v in [vec![], b"A=1\0".to_vec()] {
            let r = Request { variables: Some(v), ..r.clone() };
            assert_eq!(decode(7, &encode(7, &r)[4..]), Some(r));
        }
        for n in 0..32 { assert_eq!(decode(7, &b[4..4 + n]), None); }
        assert_eq!(STOP.len() - 4, STOP[0] as usize);

        let mut f = vec![];
        frame(&mut f, OUT, b"hello");
        frame(&mut f, EXIT, b"");
        let mut at = 0;
        assert_eq!(take_frame(&f[..9], &mut at), None);
        assert_eq!(take_frame(&f, &mut at), Some((OUT, 5..10)));
        assert_eq!(take_frame(&f, &mut at), Some((EXIT, 15..15)));
        assert_eq!(take_frame(&f, &mut at), None);
    }
}
