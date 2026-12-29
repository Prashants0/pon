use std::collections::BTreeMap;

#[derive(Debug)]
struct IniDoc {
    sections: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Debug)]
struct IniError {
    line: usize,
    msg: String,
}

impl IniDoc {
    fn parse(input: &str) -> Result<Self, IniError> {
        let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut current = String::from("default");
        sections.entry(current.clone()).or_default();

        for (idx, raw) in input.lines().enumerate() {
            let line_no = idx + 1;
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[') {
                let Some(name) = rest.strip_suffix(']') else {
                    return Err(IniError {
                        line: line_no,
                        msg: "unclosed section header".to_string(),
                    });
                };
                let name = name.trim();
                if name.is_empty() {
                    return Err(IniError {
                        line: line_no,
                        msg: "empty section name".to_string(),
                    });
                }
                current = name.to_string();
                sections.entry(current.clone()).or_default();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                return Err(IniError {
                    line: line_no,
                    msg: format!("missing '=' in '{line}'"),
                });
            };
            let key = k.trim();
            let val = v.trim().trim_matches('"');
            if key.is_empty() {
                return Err(IniError {
                    line: line_no,
                    msg: "empty key".to_string(),
                });
            }
            sections
                .entry(current.clone())
                .or_default()
                .insert(key.to_string(), val.to_string());
        }
        Ok(Self { sections })
    }

    fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections.get(section)?.get(key).map(String::as_str)
    }

    fn get_i64(&self, section: &str, key: &str) -> Result<i64, String> {
        let raw = self
            .get(section, key)
            .ok_or_else(|| format!("missing {section}.{key}"))?;
        raw.parse::<i64>()
            .map_err(|_| format!("invalid int for {section}.{key}: {raw}"))
    }

    fn get_bool(&self, section: &str, key: &str) -> Result<bool, String> {
        let raw = self
            .get(section, key)
            .ok_or_else(|| format!("missing {section}.{key}"))?;
        match raw.to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" | "on" => Ok(true),
            "false" | "no" | "0" | "off" => Ok(false),
            _ => Err(format!("invalid bool for {section}.{key}: {raw}")),
        }
    }
}

fn main() {
    let sample = r#"
# Global settings
app = "demo-server"

[server]
host = 127.0.0.1
port = 8080
tls = yes

[database]
pool_size = 16
timeout_ms = 2500
read_only = off
"#;
    let doc = IniDoc::parse(sample).expect("parse ini");
    println!("app={}", doc.get("default", "app").unwrap());
    println!("host={}", doc.get("server", "host").unwrap());
    println!("port={}", doc.get_i64("server", "port").unwrap());
    println!("tls={}", doc.get_bool("server", "tls").unwrap());
    println!("pool={}", doc.get_i64("database", "pool_size").unwrap());
    println!("ro={}", doc.get_bool("database", "read_only").unwrap());

    let bad = "[broken\nkey=1";
    if let Err(e) = IniDoc::parse(bad) {
        println!("err line {}: {}", e.line, e.msg);
    }
}
