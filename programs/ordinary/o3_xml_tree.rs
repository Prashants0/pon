//! An XML reader that builds a tree with parent links (`Rc` and `Weak`), then queries,
//! changes and prints it again.
use std::cell::RefCell;
use std::fmt;
use std::rc::{Rc, Weak};

type Link = Rc<Element>;

struct Element {
    name: String,
    attributes: RefCell<Vec<(String, String)>>,
    children: RefCell<Vec<Node>>,
    parent: RefCell<Weak<Element>>,
}

enum Node {
    Element(Link),
    Text(String),
    Comment(String),
}

#[derive(Debug, PartialEq)]
struct XmlError {
    line: usize,
    column: usize,
    kind: ErrorKind,
}

#[derive(Debug, PartialEq)]
enum ErrorKind {
    UnexpectedEnd(&'static str),
    Expected(char, Option<char>),
    MismatchedTag { open: String, close: String },
    UnknownEntity(String),
    DuplicateAttribute(String),
    NoRoot,
    TextAfterRoot,
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: ", self.line, self.column)?;
        match &self.kind {
            ErrorKind::UnexpectedEnd(what) => write!(f, "the document ends inside {what}"),
            ErrorKind::Expected(want, Some(got)) => write!(f, "expected `{want}`, found `{got}`"),
            ErrorKind::Expected(want, None) => write!(f, "expected `{want}`, found the end"),
            ErrorKind::MismatchedTag { open, close } => write!(f, "<{open}> is closed by </{close}>"),
            ErrorKind::UnknownEntity(name) => write!(f, "unknown entity &{name};"),
            ErrorKind::DuplicateAttribute(name) => write!(f, "attribute {name} appears twice"),
            ErrorKind::NoRoot => f.write_str("there is no root element"),
            ErrorKind::TextAfterRoot => f.write_str("content after the root element"),
        }
    }
}

struct Reader<'a> {
    source: &'a str,
    pos: usize,
}

impl<'a> Reader<'a> {
    fn error(&self, kind: ErrorKind) -> XmlError {
        let before = &self.source[..self.pos];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        XmlError { line, column, kind }
    }

    fn rest(&self) -> &'a str {
        &self.source[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn eat(&mut self, prefix: &str) -> bool {
        let found = self.rest().starts_with(prefix);
        if found {
            self.pos += prefix.len();
        }
        found
    }

    fn expect(&mut self, c: char) -> Result<(), XmlError> {
        if self.eat(c.encode_utf8(&mut [0; 4])) { Ok(()) } else { Err(self.error(ErrorKind::Expected(c, self.peek()))) }
    }

    fn skip_whitespace(&mut self) {
        self.pos += self.rest().len() - self.rest().trim_start().len();
    }

    fn take_until(&mut self, end: &str, inside: &'static str) -> Result<&'a str, XmlError> {
        let rest = self.rest();
        let at = rest.find(end).ok_or_else(|| self.error(ErrorKind::UnexpectedEnd(inside)))?;
        self.pos += at + end.len();
        Ok(&rest[..at])
    }

    fn name(&mut self) -> Result<&'a str, XmlError> {
        let rest = self.rest();
        let end = rest.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'))).unwrap_or(rest.len());
        if end == 0 {
            return Err(self.error(ErrorKind::Expected('a', self.peek())));
        }
        self.pos += end;
        Ok(&rest[..end])
    }

    fn unescape(&self, raw: &str) -> Result<String, XmlError> {
        let mut out = String::with_capacity(raw.len());
        let mut rest = raw;
        while let Some(amp) = rest.find('&') {
            out.push_str(&rest[..amp]);
            let after = &rest[amp + 1..];
            let semi = after.find(';').ok_or_else(|| self.error(ErrorKind::UnknownEntity(after.chars().take(8).collect())))?;
            let entity = &after[..semi];
            let replacement = match entity {
                "lt" => '<',
                "gt" => '>',
                "amp" => '&',
                "quot" => '"',
                "apos" => '\'',
                _ => entity
                    .strip_prefix("#x")
                    .map(|hex| u32::from_str_radix(hex, 16))
                    .or_else(|| entity.strip_prefix('#').map(str::parse))
                    .and_then(Result::ok)
                    .and_then(char::from_u32)
                    .ok_or_else(|| self.error(ErrorKind::UnknownEntity(entity.to_string())))?,
            };
            out.push(replacement);
            rest = &after[semi + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    fn element(&mut self) -> Result<Link, XmlError> {
        self.expect('<')?;
        let name = self.name()?;
        let element = Rc::new(Element { name: name.to_string(), attributes: RefCell::default(), children: RefCell::default(), parent: RefCell::new(Weak::new()) });
        loop {
            self.skip_whitespace();
            if self.eat("/>") {
                return Ok(element);
            }
            if self.eat(">") {
                break;
            }
            let key = self.name()?;
            self.skip_whitespace();
            self.expect('=')?;
            self.skip_whitespace();
            let quote = if self.eat("'") { "'" } else { self.expect('"').map(|()| "\"")? };
            let raw = self.take_until(quote, "an attribute value")?;
            let value = self.unescape(raw)?;
            let mut attributes = element.attributes.borrow_mut();
            if attributes.iter().any(|(k, _)| k == key) {
                return Err(self.error(ErrorKind::DuplicateAttribute(key.to_string())));
            }
            attributes.push((key.to_string(), value));
        }
        loop {
            if self.eat("<!--") {
                let comment = self.take_until("-->", "a comment")?;
                element.children.borrow_mut().push(Node::Comment(comment.trim().to_string()));
            } else if self.eat("<![CDATA[") {
                let raw = self.take_until("]]>", "a CDATA section")?;
                element.children.borrow_mut().push(Node::Text(raw.to_string()));
            } else if self.eat("</") {
                let close = self.name()?;
                if close != name {
                    return Err(self.error(ErrorKind::MismatchedTag { open: name.to_string(), close: close.to_string() }));
                }
                self.skip_whitespace();
                self.expect('>')?;
                return Ok(element);
            } else if self.rest().starts_with('<') {
                let child = self.element()?;
                *child.parent.borrow_mut() = Rc::downgrade(&element);
                element.children.borrow_mut().push(Node::Element(child));
            } else if self.rest().is_empty() {
                return Err(self.error(ErrorKind::UnexpectedEnd("an element")));
            } else {
                let end = self.rest().find('<').unwrap_or(self.rest().len());
                let raw = &self.rest()[..end];
                let text = self.unescape(raw)?;
                self.pos += end;
                if !text.trim().is_empty() {
                    element.children.borrow_mut().push(Node::Text(text.split_whitespace().collect::<Vec<_>>().join(" ")));
                }
            }
        }
    }
}

fn parse(source: &str) -> Result<Link, XmlError> {
    let mut reader = Reader { source, pos: 0 };
    reader.skip_whitespace();
    if reader.eat("<?") {
        reader.take_until("?>", "the declaration")?;
        reader.skip_whitespace();
    }
    while reader.eat("<!--") {
        reader.take_until("-->", "a comment")?;
        reader.skip_whitespace();
    }
    if reader.rest().is_empty() {
        return Err(reader.error(ErrorKind::NoRoot));
    }
    let root = reader.element()?;
    reader.skip_whitespace();
    if !reader.rest().is_empty() {
        return Err(reader.error(ErrorKind::TextAfterRoot));
    }
    Ok(root)
}

impl Element {
    fn attribute(&self, name: &str) -> Option<String> {
        self.attributes.borrow().iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }

    fn child_elements(&self) -> Vec<Link> {
        self.children.borrow().iter().filter_map(|n| if let Node::Element(e) = n { Some(Rc::clone(e)) } else { None }).collect()
    }

    fn text(&self) -> String {
        let mut out = String::new();
        for child in self.children.borrow().iter() {
            match child {
                Node::Text(t) => out.push_str(t),
                Node::Element(e) => out.push_str(&e.text()),
                Node::Comment(_) => {}
            }
        }
        out
    }

    /// All elements below this one with the given name, in document order.
    fn descendants(&self, name: &str, out: &mut Vec<Link>) {
        for child in self.child_elements() {
            if child.name == name {
                out.push(Rc::clone(&child));
            }
            child.descendants(name, out);
        }
    }

    fn path(self: &Rc<Self>) -> String {
        let mut names = vec![self.name.clone()];
        let mut current = self.parent.borrow().upgrade();
        while let Some(parent) = current {
            names.push(parent.name.clone());
            current = parent.parent.borrow().upgrade();
        }
        names.reverse();
        format!("/{}", names.join("/"))
    }

    fn depth(&self) -> usize {
        1 + self.child_elements().iter().map(|c| c.depth()).max().unwrap_or(0)
    }

    fn write(&self, out: &mut String, indent: usize) {
        let pad = "  ".repeat(indent);
        out.push_str(&format!("{pad}<{}", self.name));
        for (key, value) in self.attributes.borrow().iter() {
            out.push_str(&format!(" {key}=\"{}\"", escape(value)));
        }
        let children = self.children.borrow();
        match children.as_slice() {
            [] => out.push_str("/>\n"),
            [Node::Text(text)] => out.push_str(&format!(">{}</{}>\n", escape(text), self.name)),
            many => {
                out.push_str(">\n");
                for child in many {
                    match child {
                        Node::Element(e) => e.write(out, indent + 1),
                        Node::Text(t) => out.push_str(&format!("{pad}  {}\n", escape(t))),
                        Node::Comment(c) => out.push_str(&format!("{pad}  <!-- {c} -->\n")),
                    }
                }
                out.push_str(&format!("{pad}</{}>\n", self.name));
            }
        }
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- stock of a small library -->
<library name="City &amp; County" open='yes'>
  <shelf id="s1" topic="science">
    <book isbn="978-0" year="1988"><title>A Brief History of Time</title><author>Hawking</author></book>
    <book isbn="978-1" year="1859" lent="true">
      <title>On the Origin of &quot;Species&quot;</title>
      <author>Darwin</author>
      <note><![CDATA[First edition <rare> & fragile]]></note>
    </book>
  </shelf>
  <shelf id="s2" topic="fiction">
    <!-- sorted by year -->
    <book isbn="978-2" year="1851"><title>Moby-Dick</title><author>Melville</author></book>
    <book isbn="978-3" year="1925" lent="true"><title>Der Proze&#xDF;</title><author>Kafka</author></book>
    <book isbn="978-4" year="1967"><title>Cien a&#241;os de soledad</title><author>Garc&#237;a M&#225;rquez</author></book>
    <empty-box/>
  </shelf>
  Some loose   text
  at the end.
</library>
"#;

fn main() {
    let root = match parse(DOCUMENT) {
        Ok(root) => root,
        Err(e) => {
            println!("error: {e}");
            return;
        }
    };
    println!("root <{}> name={:?} open={:?} missing={:?}, depth {}", root.name, root.attribute("name"), root.attribute("open"), root.attribute("x"), root.depth());
    let mut books = Vec::new();
    root.descendants("book", &mut books);
    println!("{} books:", books.len());
    for book in &books {
        let field = |name: &str| book.child_elements().iter().find(|e| e.name == name).map(|e| e.text()).unwrap_or_default();
        let shelf = book.parent.borrow().upgrade().and_then(|shelf| shelf.attribute("topic")).unwrap_or_default();
        let year: u32 = book.attribute("year").and_then(|y| y.parse().ok()).unwrap_or(0);
        println!("  {year} {:<32} {:<16} {shelf}{}", field("title"), field("author"), if book.attribute("lent").is_some() { " (lent)" } else { "" });
    }
    let mut titles = Vec::new();
    root.descendants("title", &mut titles);
    println!("path of the last title: {}", titles.last().unwrap().path());
    let oldest = books.iter().min_by_key(|b| b.attribute("year").and_then(|y| y.parse::<u32>().ok())).unwrap();
    println!("oldest: {} ({})", oldest.text(), oldest.path());
    let mut notes = Vec::new();
    root.descendants("note", &mut notes);
    println!("note: {:?}; loose text: {:?}", notes[0].text(), root.children.borrow().iter().filter_map(|n| if let Node::Text(t) = n { Some(t.as_str()) } else { None }).collect::<Vec<_>>());

    // Change the tree: return the lent books and move the oldest book to a new shelf.
    for book in &books {
        book.attributes.borrow_mut().retain(|(key, _)| key != "lent");
    }
    let archive = Rc::new(Element { name: "shelf".into(), attributes: RefCell::new(vec![("id".into(), "s3".into()), ("topic".into(), "<archive>".into())]), children: RefCell::default(), parent: RefCell::new(Rc::downgrade(&root)) });
    let old_shelf = oldest.parent.borrow().upgrade().unwrap();
    old_shelf.children.borrow_mut().retain(|n| !matches!(n, Node::Element(e) if Rc::ptr_eq(e, oldest)));
    *oldest.parent.borrow_mut() = Rc::downgrade(&archive);
    archive.children.borrow_mut().push(Node::Element(Rc::clone(oldest)));
    root.children.borrow_mut().insert(2, Node::Element(Rc::clone(&archive)));
    println!("oldest is now at {}; strong {} weak {}", oldest.path(), Rc::strong_count(oldest), Rc::weak_count(&archive));
    let mut printed = String::new();
    root.write(&mut printed, 0);
    print!("{printed}");
    let again = parse(&printed).expect("what was printed can be read again");
    let mut reprinted = String::new();
    again.write(&mut reprinted, 0);
    println!("printing is stable: {}", printed == reprinted);
    drop(root);
    println!("after the root is dropped the archive has a parent: {}", archive.parent.borrow().upgrade().is_some());

    let broken = [
        "", "<a><b></a></b>", "<a", "<a x=1/>", "<a x='1' x='2'/>", "<a>&nbsp;</a>", "<a>text", "<a/><b/>",
        "<a><!-- open</a>", "<a>\n  <b>\n    <c></d>\n  </b>\n</a>", "<a b='&#xZZ;'/>", "<1a/>", "just text", "<a>&#65;&#x42;&amp;</a>",
    ];
    for source in broken {
        match parse(source) {
            Ok(root) => println!("{source:?}: <{}> with text {:?}", root.name, root.text()),
            Err(e) => println!("{source:?}: {e}"),
        }
    }
    assert_eq!(parse("<a></b>").err().map(|e| e.kind), Some(ErrorKind::MismatchedTag { open: "a".into(), close: "b".into() }));
}
