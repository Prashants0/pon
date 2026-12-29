trait Command {
    fn execute(&mut self, doc: &mut String);
    fn undo(&mut self, doc: &mut String);
    fn describe(&self) -> String;
}

struct Insert { pos: usize, text: String }
impl Command for Insert {
    fn execute(&mut self, doc: &mut String) { doc.insert_str(self.pos, &self.text); }
    fn undo(&mut self, doc: &mut String) { doc.drain(self.pos..self.pos + self.text.len()); }
    fn describe(&self) -> String { format!("insert {:?} @{}", self.text, self.pos) }
}

struct Delete { pos: usize, len: usize, removed: String }
impl Command for Delete {
    fn execute(&mut self, doc: &mut String) {
        self.removed = doc.drain(self.pos..self.pos + self.len).collect();
    }
    fn undo(&mut self, doc: &mut String) { doc.insert_str(self.pos, &self.removed); }
    fn describe(&self) -> String { format!("delete {}B @{} ({:?})", self.len, self.pos, self.removed) }
}

struct Replace { pos: usize, old: String, new: String }
impl Command for Replace {
    fn execute(&mut self, doc: &mut String) {
        doc.replace_range(self.pos..self.pos + self.old.len(), &self.new);
    }
    fn undo(&mut self, doc: &mut String) {
        doc.replace_range(self.pos..self.pos + self.new.len(), &self.old);
    }
    fn describe(&self) -> String { format!("replace {:?} -> {:?} @{}", self.old, self.new, self.pos) }
}

struct Editor {
    doc: String,
    undo_stack: Vec<Box<dyn Command>>,
    redo_stack: Vec<Box<dyn Command>>,
    executed: usize,
    undone: usize,
    redone: usize,
    discarded_redo: usize,
}

impl Editor {
    fn new() -> Self {
        Self {
            doc: String::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            executed: 0, undone: 0, redone: 0, discarded_redo: 0,
        }
    }

    fn apply(&mut self, mut cmd: Box<dyn Command>) -> String {
        cmd.execute(&mut self.doc);
        let desc = cmd.describe();
        self.discarded_redo += self.redo_stack.len();
        self.redo_stack.clear();
        self.undo_stack.push(cmd);
        self.executed += 1;
        format!("DO   {desc}")
    }

    fn undo(&mut self) -> String {
        match self.undo_stack.pop() {
            Some(mut cmd) => {
                cmd.undo(&mut self.doc);
                let desc = cmd.describe();
                self.redo_stack.push(cmd);
                self.undone += 1;
                format!("UNDO {desc}")
            }
            None => "UNDO (empty)".into(),
        }
    }

    fn redo(&mut self) -> String {
        match self.redo_stack.pop() {
            Some(mut cmd) => {
                cmd.execute(&mut self.doc);
                let desc = cmd.describe();
                self.undo_stack.push(cmd);
                self.redone += 1;
                format!("REDO {desc}")
            }
            None => "REDO (empty)".into(),
        }
    }
}

fn main() {
    let mut ed = Editor::new();
    let ops: Vec<Box<dyn FnOnce(&mut Editor) -> String>> = vec![
        Box::new(|e| e.apply(Box::new(Insert { pos: 0, text: "Hello world".into() }))),
        Box::new(|e| e.apply(Box::new(Insert { pos: 11, text: "!".into() }))),
        Box::new(|e| e.apply(Box::new(Replace { pos: 6, old: "world".into(), new: "Rust".into() }))),
        Box::new(|e| e.apply(Box::new(Insert { pos: 6, text: "safe ".into() }))),
        Box::new(|e| e.undo()),
        Box::new(|e| e.undo()),
        Box::new(|e| e.redo()),
        Box::new(|e| e.apply(Box::new(Insert { pos: 10, text: " 2024".into() }))),
        Box::new(|e| e.apply(Box::new(Delete { pos: 0, len: 6, removed: String::new() }))),
        Box::new(|e| e.undo()),
        Box::new(|e| e.redo()),
        Box::new(|e| e.undo()),
    ];

    println!("=== Text Editor Undo/Redo History ===");
    for (i, op) in ops.into_iter().enumerate() {
        let log = op(&mut ed);
        println!("{:>2}. {:<44} => {:?}", i + 1, log, ed.doc);
    }
    println!("--- History Summary ---");
    println!("Final text     : {:?}", ed.doc);
    println!("Applied/Undo/Redo: {} / {} / {} (discarded redo branch: {})", ed.executed, ed.undone, ed.redone, ed.discarded_redo);
    println!("Undo stack ({}) : {:?}", ed.undo_stack.len(), ed.undo_stack.iter().map(|c| c.describe()).collect::<Vec<_>>());
    println!("Redo stack ({}) : {:?}", ed.redo_stack.len(), ed.redo_stack.iter().map(|c| c.describe()).collect::<Vec<_>>());
}
