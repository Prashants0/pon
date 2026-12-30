//! A document tree with parents (Weak), observers and undo.
use std::cell::{Cell, OnceCell, Ref, RefCell};
use std::collections::VecDeque;
use std::fmt;
use std::rc::{Rc, Weak};

type Link = Rc<Element>;
struct Element { id: u32, name: String, text: RefCell<String>, parent: RefCell<Weak<Element>>, children: RefCell<Vec<Link>>, visits: Cell<u32>, path: OnceCell<String> }

impl Element {
    fn parent(&self) -> Option<Link> { self.parent.borrow().upgrade() }
    fn children(&self) -> Ref<'_, [Link]> { Ref::map(self.children.borrow(), Vec::as_slice) }
    fn append(self: &Rc<Self>, child: Link) -> &Rc<Self> {
        if let Some(old) = child.parent() { old.children.borrow_mut().retain(|c| !Rc::ptr_eq(c, &child)); }
        *child.parent.borrow_mut() = Rc::downgrade(self);
        self.children.borrow_mut().push(child);
        self
    }
    fn ancestors(self: &Rc<Self>) -> impl Iterator<Item = Link> { std::iter::successors(self.parent(), |e| e.parent()) }
    fn path(self: &Rc<Self>) -> &str {
        self.path.get_or_init(|| { let mut names: Vec<String> = self.ancestors().map(|a| a.name.clone()).collect(); names.reverse(); names.push(self.name.clone()); names.join("/") })
    }
    fn descendants(self: &Rc<Self>) -> Descendants { Descendants { queue: VecDeque::from([self.clone()]) } }
}
struct Descendants { queue: VecDeque<Link> }
impl Iterator for Descendants {
    type Item = Link;
    fn next(&mut self) -> Option<Link> {
        let e = self.queue.pop_front()?;
        for c in e.children().iter().rev() { self.queue.push_front(Rc::clone(c)); }
        e.visits.set(e.visits.get() + 1);
        Some(e)
    }
}
impl fmt::Display for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = self.text.borrow();
        if self.children().is_empty() && text.is_empty() { return write!(f, "<{}/>", self.name) }
        write!(f, "<{}>{}", self.name, text)?;
        self.children().iter().try_for_each(|c| c.fmt(f))?;
        write!(f, "</{}>", self.name)
    }
}
impl Drop for Element { fn drop(&mut self) { DROPPED.with_borrow_mut(|d| d.push(self.id)); } }
thread_local! { static DROPPED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) }; }

enum Edit { Text { target: Weak<Element>, before: String }, Add { child: Weak<Element> } }
type Listener<'a> = Box<dyn Fn(&str, &Element) + 'a>;
struct Document<'a> { root: Link, next: Cell<u32>, undo: Vec<Edit>, listeners: Vec<Listener<'a>> }
impl<'a> Document<'a> {
    fn new() -> Self { let d = Document { root: Self::make(0, "doc"), next: Cell::new(1), undo: vec![], listeners: vec![] }; debug_assert!(d.root.parent().is_none()); d }
    fn make(id: u32, name: &str) -> Link { Rc::new(Element { id, name: name.to_string(), text: Default::default(), parent: Default::default(), children: Default::default(), visits: Cell::default(), path: OnceCell::new() }) }
    fn listen(&mut self, f: impl Fn(&str, &Element) + 'a) { self.listeners.push(Box::new(f)); }
    fn tell(&self, what: &str, e: &Element) { self.listeners.iter().for_each(|l| l(what, e)); }
    fn add(&mut self, to: &Link, name: &str) -> Link {
        let e = Self::make(self.next.replace(self.next.get() + 1), name);
        to.append(e.clone());
        self.undo.push(Edit::Add { child: Rc::downgrade(&e) });
        self.tell("add", &e);
        e
    }
    fn write(&mut self, e: &Link, text: &str) {
        let before = e.text.replace(text.to_owned());
        self.undo.push(Edit::Text { target: Rc::downgrade(e), before });
        self.tell("text", e);
    }
    fn undo(&mut self) -> bool {
        match self.undo.pop() {
            None => false,
            Some(Edit::Text { target, before }) => { if let Some(t) = target.upgrade() { t.text.swap(&RefCell::new(before)); self.tell("undo text", &t); } true }
            Some(Edit::Add { child }) => {
                if let Some(c) = child.upgrade() { if let Some(p) = c.parent() { p.children.borrow_mut().retain(|x| x.id != c.id); } self.tell("undo add", &c); }
                true
            }
        }
    }
}

fn main() {
    let log = RefCell::new(Vec::<String>::new());
    {
        let mut doc = Document::new();
        doc.listen(|what, e| log.borrow_mut().push(format!("{what} {}", e.name)));
        let changes = Rc::new(Cell::new(0));
        let c = Rc::clone(&changes);
        doc.listen(move |_, _| c.set(c.get() + 1));
        let root = doc.root.clone();
        let list = doc.add(&root, "list");
        for word in ["one", "two", "three"] { let item = doc.add(&list, "item"); doc.write(&item, word); }
        let bold = { let second = list.children()[1].clone(); doc.add(&second, "b") };
        println!("{}\n{}", doc.root, bold.path());
        println!("{:?}", bold.ancestors().map(|a| a.id).collect::<Vec<_>>());
        println!("{:?}", root.descendants().map(|e| format!("{}{}", e.name, e.id)).collect::<Vec<_>>());
        let first = list.children()[0].clone();
        root.append(first);
        println!("{} {}", doc.root, Rc::strong_count(&list));
        for _ in 0..3 { doc.undo(); }
        println!("{} visits {}", doc.root, root.visits.get());
        drop(bold);
        while doc.undo() {}
        println!("{} {} {:?}", doc.root, changes.get(), DROPPED.with_borrow(|d| d.clone()));
    }
    println!("{}", log.borrow().join(", "));
    println!("{:?}", DROPPED.take());
}
