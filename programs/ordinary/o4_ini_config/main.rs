// A configuration reader in several files: `parser` reads INI text, `value` converts values,
// `config` gives typed access with defaults and reports what is wrong.
mod config;
mod parser;
mod value;

use config::{Config, ConfigError};
use value::Duration;

const TEXT: &str = r#"
; server settings
name = demo service
verbose = yes

[server]
host = 127.0.0.1
port = 8080
timeout = 30s
workers=4
tags = web, api ,internal

[database]
url = "postgres://db/main ; not a comment"
pool = 12
retry_delay = 1500ms
ratio = 0.75

[limits]
max_body = 10mb
burst = 1_000
"#;

#[derive(Debug)]
struct Settings {
    name: String,
    verbose: bool,
    host: String,
    port: u16,
    timeout: Duration,
    workers: usize,
    tags: Vec<String>,
    pool: u32,
    retry: Duration,
    ratio: f64,
    max_body: u64,
    burst: u32,
    cache: bool,
}

fn load(text: &str) -> Result<Settings, ConfigError> {
    let cfg = Config::parse(text)?;
    Ok(Settings {
        name: cfg.get("", "name")?,
        verbose: cfg.get_or("", "verbose", false)?,
        host: cfg.get("server", "host")?,
        port: cfg.get("server", "port")?,
        timeout: cfg.get("server", "timeout")?,
        workers: cfg.get_or("server", "workers", 1)?,
        tags: cfg.list("server", "tags"),
        pool: cfg.get("database", "pool")?,
        retry: cfg.get_or("database", "retry_delay", Duration::from_millis(500))?,
        ratio: cfg.get("database", "ratio")?,
        max_body: cfg.get::<value::Size>("limits", "max_body")?.bytes(),
        burst: cfg.get("limits", "burst")?,
        cache: cfg.get_or("cache", "enabled", true)?,
    })
}

fn main() {
    match load(TEXT) {
        Ok(s) => {
            println!("{s:#?}");
            println!("timeout in ms: {}, retry: {}", s.timeout.as_millis(), s.retry);
        }
        Err(e) => println!("error: {e}"),
    }
    let cfg = Config::parse(TEXT).expect("valid");
    println!("sections: {:?}", cfg.sections().collect::<Vec<_>>());
    for (key, value) in cfg.entries("server") {
        println!("  server.{key} = {value:?}");
    }
    println!("database url: {}", cfg.raw("database", "url").unwrap_or("?"));

    let broken = [
        "[server\nport = 1",
        "[server]\nport 80",
        "[server]\nport = 80\nport = 81",
        "[server]\nhost = h\nport = 99999\ntimeout = 3s",
        "name = x\n[server]\nhost = h\nport = 80\ntimeout = soon",
        "name = x\n[server]\nhost = h\nport = 80\ntimeout = 5m\n[database]\npool = 1\nratio = 0.5\n[limits]\nmax_body = 3 parsecs\nburst = 1",
        "name = x\nverbose = maybe",
        "[]\nname = x",
    ];
    for text in broken {
        match load(text) {
            Ok(_) => println!("ok?"),
            Err(e) => println!("error: {e}"),
        }
    }
}
