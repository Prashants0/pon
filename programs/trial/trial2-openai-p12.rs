#[derive(Debug)]
struct Edit {
    start: usize,
    before: String,
    after: String,
}

impl Edit {
    fn apply(&self, text: &mut String, forward: bool) {
        let (old, new) = if forward {
            (&self.before, &self.after)
        } else {
            (&self.after, &self.before)
        };
        let range = self.start..self.start + old.len();
        assert_eq!(&text[range.clone()], old);
        text.replace_range(range, new);
    }
}

#[derive(Default)]
struct Editor {
    text: String,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    discarded: usize,
}

impl Editor {
    fn replace(&mut self, range: std::ops::Range<usize>, replacement: &str) {
        let edit = Edit {
            start: range.start,
            before: self.text[range].to_owned(),
            after: replacement.to_owned(),
        };
        edit.apply(&mut self.text, true);
        self.discarded += self.redo.len();
        self.redo.clear();
        self.undo.push(edit);
        self.report("edit");
    }

    fn append(&mut self, suffix: &str) {
        let end = self.text.len();
        self.replace(end..end, suffix);
    }

    fn undo(&mut self) -> bool {
        let Some(edit) = self.undo.pop() else {
            return false;
        };
        edit.apply(&mut self.text, false);
        self.redo.push(edit);
        self.report("undo");
        true
    }

    fn redo(&mut self) -> bool {
        let Some(edit) = self.redo.pop() else {
            return false;
        };
        edit.apply(&mut self.text, true);
        self.undo.push(edit);
        self.report("redo");
        true
    }

    fn report(&self, action: &str) {
        println!(
            "{action} | undo {} redo {} | {:?}",
            self.undo.len(),
            self.redo.len(),
            self.text
        );
    }
}

fn main() {
    let mut editor = Editor::default();
    editor.append("A quiet");
    editor.append(" harbor");
    editor.append(".");
    editor.replace(2..7, "busy");
    editor.replace(0..2, "");
    assert!(editor.undo());
    assert!(editor.undo());
    assert!(editor.redo());
    editor.replace(0..1, "The");
    assert!(!editor.redo());
    editor.append(" ⚓");
    let saved = editor.text.clone();
    while editor.undo() {}
    assert!(editor.text.is_empty());
    while editor.redo() {}
    assert_eq!(editor.text, saved);
    println!("Final text: {}", editor.text);
    println!(
        "{} characters, {} edits, {} discarded",
        editor.text.chars().count(),
        editor.undo.len(),
        editor.discarded
    );
}
