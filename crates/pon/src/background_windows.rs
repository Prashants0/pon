//! There is no background process on Windows yet: each command does its work itself.
use crate::exec::{Done, Request};

pub fn ask(_: &Request, _: &std::fs::File) -> Result<Done, String> { Err("there is none on Windows yet".into()) }

pub fn stop() -> i32 {
    println!("no background process was running");
    0
}
