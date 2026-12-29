//! A text editor whose commands can be undone and redone.

use std::collections::BTreeMap;

/// A change to the text. `apply` returns the command that reverts it.
trait Command {
    fn name(&self) -> &'static str;
    fn apply(&self, text: &mut String) -> Result<Box<dyn Command>, String>;
}

struct Insert {
    at: usize,
    text: String,
}

struct Delete {
    at: usize,
    length: usize,
}

/// Several commands that count as one; when one of them fails, none takes effect.
struct Group(Vec<Box<dyn Command>>);

impl Command for Insert {
    fn name(&self) -> &'static str {
        "insert"
    }

    fn apply(&self, text: &mut String) -> Result<Box<dyn Command>, String> {
        if !text.is_char_boundary(self.at) {
            return Err(format!("cannot insert at {}", self.at));
        }
        text.insert_str(self.at, &self.text);
        Ok(Box::new(Delete { at: self.at, length: self.text.len() }))
    }
}

impl Command for Delete {
    fn name(&self) -> &'static str {
        "delete"
    }

    fn apply(&self, text: &mut String) -> Result<Box<dyn Command>, String> {
        let range = self.at..self.at + self.length;
        let removed = text.get(range.clone()).ok_or_else(|| format!("cannot delete {range:?}"))?.to_string();
        text.replace_range(range, "");
        Ok(Box::new(Insert { at: self.at, text: removed }))
    }
}

impl Command for Group {
    fn name(&self) -> &'static str {
        "group"
    }

    fn apply(&self, text: &mut String) -> Result<Box<dyn Command>, String> {
        let mut draft = text.clone();
        let mut reverts = self.0.iter().map(|command| command.apply(&mut draft)).collect::<Result<Vec<_>, _>>()?;
        reverts.reverse();
        *text = draft;
        Ok(Box::new(Group(reverts)))
    }
}

/// A command that took effect, with its reverse.
struct Step {
    command: Box<dyn Command>,
    revert: Box<dyn Command>,
}

#[derive(Default)]
struct Editor {
    text: String,
    done: Vec<Step>,
    undone: Vec<Box<dyn Command>>,
    counts: BTreeMap<&'static str, usize>,
}

impl Editor {
    fn run(&mut self, command: Box<dyn Command>) -> Result<(), String> {
        self.execute(command)?;
        self.undone.clear();
        Ok(())
    }

    fn execute(&mut self, command: Box<dyn Command>) -> Result<(), String> {
        let revert = command.apply(&mut self.text)?;
        *self.counts.entry(command.name()).or_default() += 1;
        self.done.push(Step { command, revert });
        Ok(())
    }

    fn undo(&mut self) -> Result<(), String> {
        let step = self.done.pop().ok_or("nothing to undo")?;
        step.revert.apply(&mut self.text)?;
        *self.counts.entry("undo").or_default() += 1;
        self.undone.push(step.command);
        Ok(())
    }

    fn redo(&mut self) -> Result<(), String> {
        let command = self.undone.pop().ok_or("nothing to redo")?;
        *self.counts.entry("redo").or_default() += 1;
        self.execute(command)
    }
}

fn insert(at: usize, text: &str) -> Box<dyn Command> {
    Box::new(Insert { at, text: text.to_string() })
}

fn delete(at: usize, length: usize) -> Box<dyn Command> {
    Box::new(Delete { at, length })
}

fn replace(at: usize, length: usize, text: &str) -> Box<dyn Command> {
    Box::new(Group(vec![delete(at, length), insert(at, text)]))
}

enum Action {
    Run(Box<dyn Command>),
    Undo,
    Redo,
}

fn main() {
    use Action::*;

    let session = [
        ("type a sentence", Run(insert(0, "the cat saw the dog"))),
        ("add a word", Run(insert(4, "old "))),
        ("cat -> tiger", Run(replace(8, 3, "tiger"))),
        ("undo", Undo),
        ("undo", Undo),
        ("redo", Redo),
        ("delete too much", Run(delete(15, 50))),
        ("redo", Redo),
        ("redo", Redo),
        ("undo", Undo),
        ("delete first word", Run(delete(0, 4))),
        ("redo", Redo),
        ("quote it", Run(Box::new(Group(vec![insert(0, "\""), insert(20, "!\"")])))),
        ("broken group", Run(Box::new(Group(vec![insert(0, "x"), delete(90, 1)])))),
        ("undo", Undo),
        ("redo", Redo),
    ];

    let mut editor = Editor::default();
    for (label, action) in session {
        let result = match action {
            Run(command) => editor.run(command),
            Undo => editor.undo(),
            Redo => editor.redo(),
        };
        let note = result.map_or_else(|error| format!("  ({error})"), |()| String::new());
        println!("{label:<18} [{}|{}] {}{note}", editor.done.len(), editor.undone.len(), editor.text);
    }

    let finished = editor.text.clone();
    while editor.undo().is_ok() {}
    println!("everything undone: {:?}", editor.text);
    while editor.redo().is_ok() {}
    println!("everything redone: same text {}", editor.text == finished);

    println!("Summary:");
    for (name, count) in &editor.counts {
        println!("  {name:<8}{count:>3}");
    }
}
