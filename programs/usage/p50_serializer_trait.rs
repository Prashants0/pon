trait Formatter {
    fn write_null(&mut self);
    fn write_bool(&mut self, v: bool);
    fn write_i64(&mut self, v: i64);
    fn write_str(&mut self, v: &str);
    fn begin_seq(&mut self);
    fn seq_sep(&mut self, first: bool);
    fn end_seq(&mut self);
    fn begin_map(&mut self);
    fn map_key(&mut self, key: &str, first: bool);
    fn end_map(&mut self);
}

trait Serialize {
    fn serialize<F: Formatter>(&self, fmt: &mut F);
}

impl Serialize for bool {
    fn serialize<F: Formatter>(&self, fmt: &mut F) { fmt.write_bool(*self); }
}

impl Serialize for i64 {
    fn serialize<F: Formatter>(&self, fmt: &mut F) { fmt.write_i64(*self); }
}

impl Serialize for String {
    fn serialize<F: Formatter>(&self, fmt: &mut F) { fmt.write_str(self); }
}

impl<T: Serialize> Serialize for Option<T> {
    fn serialize<F: Formatter>(&self, fmt: &mut F) {
        match self {
            Some(v) => v.serialize(fmt),
            None => fmt.write_null(),
        }
    }
}

impl<T: Serialize> Serialize for Vec<T> {
    fn serialize<F: Formatter>(&self, fmt: &mut F) {
        fmt.begin_seq();
        for (i, item) in self.iter().enumerate() {
            fmt.seq_sep(i == 0);
            item.serialize(fmt);
        }
        fmt.end_seq();
    }
}

struct JsonFmt {
    out: String,
}

impl Formatter for JsonFmt {
    fn write_null(&mut self) { self.out.push_str("null"); }
    fn write_bool(&mut self, v: bool) { self.out.push_str(if v { "true" } else { "false" }); }
    fn write_i64(&mut self, v: i64) { self.out.push_str(&v.to_string()); }
    fn write_str(&mut self, v: &str) {
        self.out.push('"');
        self.out.push_str(v);
        self.out.push('"');
    }
    fn begin_seq(&mut self) { self.out.push('['); }
    fn seq_sep(&mut self, first: bool) { if !first { self.out.push(','); } }
    fn end_seq(&mut self) { self.out.push(']'); }
    fn begin_map(&mut self) { self.out.push('{'); }
    fn map_key(&mut self, key: &str, first: bool) {
        if !first { self.out.push(','); }
        self.write_str(key);
        self.out.push(':');
    }
    fn end_map(&mut self) { self.out.push('}'); }
}

struct CompactKvFmt {
    out: String,
}

impl Formatter for CompactKvFmt {
    fn write_null(&mut self) { self.out.push_str("~"); }
    fn write_bool(&mut self, v: bool) { self.out.push_str(if v { "T" } else { "F" }); }
    fn write_i64(&mut self, v: i64) { self.out.push_str(&v.to_string()); }
    fn write_str(&mut self, v: &str) { self.out.push_str(v); }
    fn begin_seq(&mut self) { self.out.push('('); }
    fn seq_sep(&mut self, first: bool) { if !first { self.out.push('|'); } }
    fn end_seq(&mut self) { self.out.push(')'); }
    fn begin_map(&mut self) { self.out.push('<'); }
    fn map_key(&mut self, key: &str, first: bool) {
        if !first { self.out.push(';'); }
        self.out.push_str(key);
        self.out.push('=');
    }
    fn end_map(&mut self) { self.out.push('>'); }
}

struct UserRecord {
    id: i64,
    name: String,
    active: bool,
    nick: Option<String>,
    scores: Vec<i64>,
}

impl Serialize for UserRecord {
    fn serialize<F: Formatter>(&self, fmt: &mut F) {
        fmt.begin_map();
        fmt.map_key("id", true);
        self.id.serialize(fmt);
        fmt.map_key("name", false);
        self.name.serialize(fmt);
        fmt.map_key("active", false);
        self.active.serialize(fmt);
        fmt.map_key("nick", false);
        self.nick.serialize(fmt);
        fmt.map_key("scores", false);
        self.scores.serialize(fmt);
        fmt.end_map();
    }
}

fn main() {
    let rec = UserRecord {
        id: 42,
        name: "Grace".into(),
        active: true,
        nick: None,
        scores: vec![10, 20, 35],
    };
    let mut jf = JsonFmt { out: String::new() };
    rec.serialize(&mut jf);
    println!("JSON: {}", jf.out);

    let mut kv = CompactKvFmt { out: String::new() };
    rec.serialize(&mut kv);
    println!("KV:   {}", kv.out);
}
