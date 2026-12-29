use std::collections::BTreeMap;
use std::env;
use std::io::{self, BufRead};

struct KvStore {
    prefix: String,
    data: BTreeMap<String, String>,
    ops: usize,
}

impl KvStore {
    fn new(prefix: String) -> Self {
        Self {
            prefix,
            data: BTreeMap::new(),
            ops: 0,
        }
    }

    fn full_key(&self, key: &str) -> String {
        if self.prefix.is_empty() {
            key.to_string()
        } else {
            format!("{}:{key}", self.prefix)
        }
    }

    fn exec(&mut self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return None;
        }
        self.ops += 1;
        let parts: Vec<&str> = trimmed.splitn(3, ' ').collect();
        match parts[0] {
            "SET" if parts.len() == 3 => {
                let k = self.full_key(parts[1]);
                self.data.insert(k, parts[2].to_string());
                Some("OK".to_string())
            }
            "GET" if parts.len() == 2 => {
                let k = self.full_key(parts[1]);
                Some(self.data.get(&k).cloned().unwrap_or_else(|| "(nil)".to_string()))
            }
            "DEL" if parts.len() == 2 => {
                let k = self.full_key(parts[1]);
                let removed = self.data.remove(&k).is_some();
                Some(if removed { "1" } else { "0" }.to_string())
            }
            "INCR" if parts.len() == 2 => {
                let k = self.full_key(parts[1]);
                let cur: i64 = self
                    .data
                    .get(&k)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let next = cur + 1;
                self.data.insert(k, next.to_string());
                Some(next.to_string())
            }
            "KEYS" => {
                let filter = parts.get(1).copied().unwrap_or("");
                let keys: Vec<&str> = self
                    .data
                    .keys()
                    .map(String::as_str)
                    .filter(|k| k.contains(filter))
                    .collect();
                Some(keys.join(","))
            }
            "STATS" => Some(format!("keys={} ops={}", self.data.len(), self.ops)),
            cmd => Some(format!("ERR unknown command '{cmd}'")),
        }
    }
}

fn main() {
    let prefix = env::args().nth(1).unwrap_or_default();
    let mut store = KvStore::new(prefix);
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let line = line.expect("stdin read failed");
        if let Some(resp) = store.exec(&line) {
            println!("{resp}");
        }
    }
}
