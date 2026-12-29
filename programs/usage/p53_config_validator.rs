use std::collections::HashMap;
use std::fmt;

#[derive(Debug)]
enum ConfigError {
    Syntax(usize, String),
    Missing(&'static str),
    InvalidPort(String),
    InvalidWorkers(String),
    InvalidMode(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(l, s) => write!(f, "syntax error line {l}: {s}"),
            Self::Missing(k) => write!(f, "missing required key '{k}'"),
            Self::InvalidPort(v) => write!(f, "invalid port '{v}'"),
            Self::InvalidWorkers(v) => write!(f, "invalid workers '{v}'"),
            Self::InvalidMode(v) => write!(f, "invalid mode '{v}'"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Dev,
    Staging,
    Prod,
}

#[derive(Debug)]
struct ServerConfig {
    host: String,
    port: u16,
    workers: usize,
    mode: Mode,
    allowed_origins: Vec<String>,
}

fn parse_kv_layer(src: &str) -> Result<HashMap<String, String>, ConfigError> {
    let mut map = HashMap::new();
    for (i, line) in src.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (k, v) = trimmed
            .split_once('=')
            .ok_or_else(|| ConfigError::Syntax(i + 1, trimmed.to_string()))?;
        map.insert(k.trim().to_string(), v.trim().to_string());
    }
    Ok(map)
}

fn load_config(layers: &[&str]) -> Result<ServerConfig, ConfigError> {
    let mut merged = HashMap::new();
    for layer in layers {
        for (k, v) in parse_kv_layer(layer)? {
            merged.insert(k, v);
        }
    }

    let host = merged.get("host").cloned().ok_or(ConfigError::Missing("host"))?;
    let port_raw = merged.get("port").ok_or(ConfigError::Missing("port"))?;
    let port: u16 = port_raw
        .parse()
        .ok()
        .filter(|&p| p >= 1024)
        .ok_or_else(|| ConfigError::InvalidPort(port_raw.clone()))?;

    let workers_raw = merged.get("workers").map(String::as_str).unwrap_or("4");
    let workers: usize = workers_raw
        .parse()
        .ok()
        .filter(|&w| (1..=64).contains(&w))
        .ok_or_else(|| ConfigError::InvalidWorkers(workers_raw.to_string()))?;

    let mode_raw = merged.get("mode").map(String::as_str).unwrap_or("dev");
    let mode = match mode_raw {
        "dev" => Mode::Dev,
        "staging" => Mode::Staging,
        "prod" => Mode::Prod,
        other => return Err(ConfigError::InvalidMode(other.to_string())),
    };

    let allowed_origins = merged
        .get("origins")
        .map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
        .unwrap_or_default();

    Ok(ServerConfig { host, port, workers, mode, allowed_origins })
}

fn main() {
    let base = "host=0.0.0.0\nport=8080\nworkers=4\nmode=dev\norigins=http://localhost";
    let override_prod = "port=9090\nmode=prod\nworkers=16\norigins=https://app.example, https://api.example";

    let cfg = load_config(&[base, override_prod]).expect("valid config");
    println!(
        "ok: host={} port={} workers={} mode={:?} origins={:?}",
        cfg.host, cfg.port, cfg.workers, cfg.mode, cfg.allowed_origins
    );

    for (name, layers) in [
        ("low_port", vec!["host=127.0.0.1\nport=80"]),
        ("bad_workers", vec![base, "workers=0"]),
        ("bad_mode", vec![base, "mode=qa"]),
        ("syntax", vec!["broken_line"]),
    ] {
        match load_config(&layers) {
            Ok(_) => println!("{name}: unexpected ok"),
            Err(e) => println!("{name}: {e}"),
        }
    }
}
