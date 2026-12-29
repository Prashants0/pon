trait Transform {
    fn name(&self) -> &str;
    fn apply(&self, input: &str) -> String;
}

struct TrimPlugin;
impl Transform for TrimPlugin {
    fn name(&self) -> &str { "trim" }
    fn apply(&self, input: &str) -> String {
        input.trim().to_string()
    }
}

struct CollapseWhitespace;
impl Transform for CollapseWhitespace {
    fn name(&self) -> &str { "collapse_ws" }
    fn apply(&self, input: &str) -> String {
        input.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

struct RedactPlugin {
    banned: Vec<String>,
}
impl Transform for RedactPlugin {
    fn name(&self) -> &str { "redact" }
    fn apply(&self, input: &str) -> String {
        let mut s = input.to_string();
        for word in &self.banned {
            s = s.replace(word, "[REDACTED]");
        }
        s
    }
}

struct PrefixPlugin {
    prefix: String,
}
impl Transform for PrefixPlugin {
    fn name(&self) -> &str { "prefix" }
    fn apply(&self, input: &str) -> String {
        format!("{}{}", self.prefix, input)
    }
}

struct Pipeline {
    stages: Vec<Box<dyn Transform>>,
}

impl Pipeline {
    fn new() -> Self {
        Self { stages: Vec::new() }
    }

    fn add<T: Transform + 'static>(&mut self, stage: T) {
        self.stages.push(Box::new(stage));
    }

    fn run(&self, input: &str) -> (String, Vec<String>) {
        let mut cur = input.to_string();
        let mut trace = Vec::new();
        for stage in &self.stages {
            cur = stage.apply(&cur);
            trace.push(format!("{} -> {}", stage.name(), cur));
        }
        (cur, trace)
    }
}

fn main() {
    let mut pipe = Pipeline::new();
    pipe.add(TrimPlugin);
    pipe.add(CollapseWhitespace);
    pipe.add(RedactPlugin {
        banned: vec!["secret123".into(), "token_xyz".into()],
    });
    pipe.add(PrefixPlugin { prefix: "[LOG] ".into() });

    let raw = "   user=alice   pass=secret123   key=token_xyz   status=ok   ";
    let (final_out, trace) = pipe.run(raw);
    for line in trace {
        println!("{line}");
    }
    println!("FINAL: {final_out}");
}
