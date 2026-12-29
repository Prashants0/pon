//! A layout engine for text terminals: styled boxes, flex rows and columns, wrapped text, painting.


use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::{self, Debug};
use std::ops::AddAssign;
use std::rc::Rc;

// ------------------------------------------------------------- geometry ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Size<T> {
    pub w: T,
    pub h: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub size: Size<u16>,
}

impl Rect {
    fn new(x: u16, y: u16, w: u16, h: u16) -> Rect {
        Rect { x, y, size: Size { w, h } }
    }

    fn right(&self) -> u16 {
        self.x.saturating_add(self.size.w)
    }

    fn bottom(&self) -> u16 {
        self.y.saturating_add(self.size.h)
    }

    fn inset(self, e: Edges) -> Rect {
        Rect {
            x: self.x + e.left.min(self.size.w),
            y: self.y + e.top.min(self.size.h),
            size: Size {
                w: self.size.w.saturating_sub(e.left + e.right),
                h: self.size.h.saturating_sub(e.top + e.bottom),
            },
        }
    }

    fn intersect(self, o: Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let w = self.right().min(o.right()).checked_sub(x)?;
        let h = self.bottom().min(o.bottom()).checked_sub(y)?;
        if w == 0 || h == 0 { None } else { Some(Rect::new(x, y, w, h)) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edges {
    top: u16,
    right: u16,
    bottom: u16,
    left: u16,
}

impl Edges {
    fn all(n: u16) -> Edges {
        Edges { top: n, right: n, bottom: n, left: n }
    }
}

impl From<(u16, u16)> for Edges {
    fn from((v, h): (u16, u16)) -> Self {
        Edges { top: v, right: h, bottom: v, left: h }
    }
}

impl AddAssign for Edges {
    fn add_assign(&mut self, o: Edges) {
        self.top += o.top;
        self.right += o.right;
        self.bottom += o.bottom;
        self.left += o.left;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Axis {
    Row,
    #[default]
    Column,
}

/// Reads and writes a size along an axis.
trait Along {
    type Unit;

    fn main(&self, axis: Axis) -> Self::Unit;
    fn cross(&self, axis: Axis) -> Self::Unit;
    fn from_axes(axis: Axis, main: Self::Unit, cross: Self::Unit) -> Self;
}

impl<T: Copy> Along for Size<T> {
    type Unit = T;

    fn main(&self, axis: Axis) -> T {
        match axis {
            Axis::Row => self.w,
            Axis::Column => self.h,
        }
    }

    fn cross(&self, axis: Axis) -> T {
        match axis {
            Axis::Row => self.h,
            Axis::Column => self.w,
        }
    }

    fn from_axes(axis: Axis, main: T, cross: T) -> Self {
        match axis {
            Axis::Row => Size { w: main, h: cross },
            Axis::Column => Size { w: cross, h: main },
        }
    }
}

// ---------------------------------------------------------------- style ----

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Length {
    #[default]
    Auto,
    Cells(u16),
    Percent(Part),
    Fill(u16),
}

/// Parts of a hundred, checked when they are made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part(u8);

impl Part {
    pub fn new(n: u8) -> Option<Part> {
        if n <= 100 { Some(Part(n)) } else { None }
    }

    pub fn of(self, total: u16) -> u16 {
        (u32::from(total) * u32::from(self.0) / 100) as u16
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Border {
    #[default]
    None,
    Single,
    Double,
    Round,
}

impl Border {
    /// Corners clockwise from the top left, then horizontal and vertical.
    fn glyphs(self) -> Option<[char; 6]> {
        match self {
            Border::None => None,
            Border::Single => Some(['┌', '┐', '┘', '└', '─', '│']),
            Border::Double => Some(['╔', '╗', '╝', '╚', '═', '║']),
            Border::Round => Some(['╭', '╮', '╯', '╰', '─', '│']),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    axis: Axis,
    width: Length,
    height: Length,
    padding: Edges,
    border: Border,
    gap: u16,
    justify: Align,
    align: Align,
    title: Option<String>,
}

impl Style {
    fn frame(&self) -> Edges {
        let mut e = self.padding;
        if self.border != Border::None {
            e += Edges::all(1);
        }
        e
    }

    fn length(&self, axis: Axis) -> Length {
        match axis {
            Axis::Row => self.width,
            Axis::Column => self.height,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StyleError {
    UnknownProperty(String),
    BadValue { property: String, value: String },
    NoValue(String),
}

impl fmt::Display for StyleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StyleError::UnknownProperty(p) => write!(f, "unknown property {p}"),
            StyleError::BadValue { property, value } => write!(f, "{property} cannot be {value:?}"),
            StyleError::NoValue(p) => write!(f, "{p} has no value"),
        }
    }
}

impl std::str::FromStr for Style {
    type Err = StyleError;

    /// `row; width: 50%; padding: 1 2; border: round`
    fn from_str(text: &str) -> Result<Style, StyleError> {
        let mut style = Style::default();
        for rule in text.split(';').map(str::trim).filter(|r| !r.is_empty()) {
            let (property, value) = match rule.split_once(':') {
                Some((p, v)) => (p.trim(), v.trim()),
                None if rule == "row" => {
                    style.axis = Axis::Row;
                    continue;
                }
                None if rule == "column" => {
                    style.axis = Axis::Column;
                    continue;
                }
                None => return Err(StyleError::NoValue(rule.to_string())),
            };
            let bad = || StyleError::BadValue { property: property.to_string(), value: value.to_string() };
            match property {
                "width" => style.width = parse_length(value).ok_or_else(bad)?,
                "height" => style.height = parse_length(value).ok_or_else(bad)?,
                "gap" => style.gap = value.parse().map_err(|_| bad())?,
                "title" => style.title = Some(value.to_string()),
                "padding" => {
                    let numbers: Vec<u16> =
                        value.split(' ').map(|n| n.parse()).collect::<Result<_, _>>().map_err(|_| bad())?;
                    style.padding = match numbers[..] {
                        [n] => Edges::all(n),
                        [v, h] => (v, h).into(),
                        [top, right, bottom, left] => Edges { top, right, bottom, left },
                        _ => return Err(bad()),
                    };
                }
                "border" => {
                    style.border = match value {
                        "none" => Border::None,
                        "single" => Border::Single,
                        "double" => Border::Double,
                        "round" => Border::Round,
                        _ => return Err(bad()),
                    }
                }
                "justify" | "align" => {
                    let a = match value {
                        "start" => Align::Start,
                        "center" => Align::Center,
                        "end" => Align::End,
                        "stretch" => Align::Stretch,
                        _ => return Err(bad()),
                    };
                    if property == "align" { style.align = a } else { style.justify = a }
                }
                _ => return Err(StyleError::UnknownProperty(property.to_string())),
            }
        }
        Ok(style)
    }
}

fn parse_length(s: &str) -> Option<Length> {
    if s == "auto" {
        return Some(Length::Auto);
    }
    if let Some(p) = s.strip_suffix('%') {
        return p.parse().ok().and_then(Part::new).map(Length::Percent);
    }
    match s.strip_prefix("fill") {
        Some("") => Some(Length::Fill(1)),
        Some(n) => n.trim().parse().ok().map(Length::Fill),
        None => s.parse().ok().map(Length::Cells),
    }
}

// --------------------------------------------------------------- canvas ----

pub struct Canvas {
    size: Size<u16>,
    cells: Vec<char>,
    clip: Vec<Rect>,
}

impl Canvas {
    fn new(size: Size<u16>) -> Canvas {
        Canvas {
            size,
            cells: vec![' '; size.w as usize * size.h as usize],
            clip: vec![Rect { size, ..Rect::default() }],
        }
    }

    fn put(&mut self, x: u16, y: u16, c: char) {
        let r = self.clip.last().copied().unwrap_or_default();
        if x >= r.x && x < r.right() && y >= r.y && y < r.bottom() {
            self.cells[y as usize * self.size.w as usize + x as usize] = c;
        }
    }

    fn text(&mut self, x: u16, y: u16, s: &str) {
        for (i, c) in (0u16..).zip(s.chars()) {
            self.put(x + i, y, c);
        }
    }

    fn clipped<R>(&mut self, r: Rect, f: impl FnOnce(&mut Canvas) -> R) -> Option<R> {
        let top = *self.clip.last()?;
        let r = top.intersect(r)?;
        self.clip.push(r);
        let result = f(self);
        self.clip.pop();
        Some(result)
    }

    fn border(&mut self, r: Rect, border: Border, title: Option<&str>) {
        let Some([tl, tr, br, bl, h, v]) = border.glyphs() else { return };
        if r.size.w < 2 || r.size.h < 2 {
            return;
        }
        let (x2, y2) = (r.right() - 1, r.bottom() - 1);
        for x in r.x + 1..x2 {
            self.put(x, r.y, h);
            self.put(x, y2, h);
        }
        for y in r.y + 1..y2 {
            self.put(r.x, y, v);
            self.put(x2, y, v);
        }
        for (x, y, c) in [(r.x, r.y, tl), (x2, r.y, tr), (x2, y2, br), (r.x, y2, bl)] {
            self.put(x, y, c);
        }
        if let Some(t) = title {
            let room = r.size.w.saturating_sub(4) as usize;
            let short: String = t.chars().take(room).collect();
            self.text(r.x + 2, r.y, &short);
        }
    }
}

impl fmt::Display for Canvas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for row in self.cells.chunks_exact(self.size.w.max(1) as usize) {
            let line: String = row.iter().collect();
            writeln!(f, "{}", line.trim_end())?;
        }
        Ok(())
    }
}

// -------------------------------------------------------------- widgets ----

pub trait Widget: Debug {
    /// The size that the content wants when at most `width` columns are free.
    fn measure(&self, width: u16) -> Size<u16>;
    fn paint(&self, area: Rect, canvas: &mut Canvas);

    fn content_len(&self) -> Option<usize> {
        None
    }

    fn name(&self) -> String {
        let text = format!("{self:?}");
        text.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default().to_lowercase()
    }
}

#[derive(Debug, Default)]
pub struct Text {
    content: String,
    align: Align,
    cache: RefCell<HashMap<u16, Rc<Vec<String>>>>,
    longest: Cell<Option<usize>>,
}

impl Text {
    fn new(content: &str) -> Text {
        Text { content: content.to_string(), ..Text::default() }
    }

    fn aligned(mut self, align: Align) -> Text {
        self.align = align;
        self
    }

    fn longest(&self) -> usize {
        if let Some(n) = self.longest.get() {
            return n;
        }
        let n = self.content.lines().map(|l| l.chars().count()).max().unwrap_or(0);
        self.longest.set(Some(n));
        n
    }

    fn lines(&self, width: u16) -> Rc<Vec<String>> {
        if let Some(l) = self.cache.borrow().get(&width) {
            return Rc::clone(l);
        }
        let lines = Rc::new(wrap(&self.content, width as usize));
        self.cache.borrow_mut().insert(width, lines.clone());
        lines
    }
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    if width == 0 {
        return out;
    }
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split_whitespace() {
            let mut n = word.chars().count();
            if used > 0 && used + 1 + n > width {
                out.push(std::mem::take(&mut line));
                used = 0;
            }
            if used > 0 {
                line.push(' ');
                used += 1;
            }
            let mut word = word;
            while n > width {
                let cut = word.char_indices().nth(width).map(|(i, _)| i).unwrap_or(word.len());
                out.push(word[..cut].to_string());
                word = &word[cut..];
                n -= width;
            }
            line += word;
            used += n;
        }
        out.push(line);
    }
    out
}

impl Widget for Text {
    fn measure(&self, width: u16) -> Size<u16> {
        let w = (self.longest() as u16).min(width);
        Size { w, h: self.lines(w).len() as u16 }
    }

    fn paint(&self, area: Rect, canvas: &mut Canvas) {
        for (y, line) in (area.y..area.bottom()).zip(self.lines(area.size.w).iter()) {
            let free = area.size.w.saturating_sub(line.chars().count() as u16);
            canvas.text(area.x + shift(self.align, free), y, line);
        }
    }

    fn content_len(&self) -> Option<usize> {
        Some(self.content.len())
    }
}

fn shift(align: Align, free: u16) -> u16 {
    match align {
        Align::Start | Align::Stretch => 0,
        Align::Center => free / 2,
        Align::End => free,
    }
}

#[derive(Debug)]
pub struct Gauge {
    value: f64,
    label: &'static str,
}

impl Widget for Gauge {
    fn measure(&self, width: u16) -> Size<u16> {
        Size { w: width.min(20), h: 1 }
    }

    fn paint(&self, area: Rect, canvas: &mut Canvas) {
        let filled = (f64::from(area.size.w) * self.value.clamp(0.0, 1.0)).round() as u16;
        for x in 0..area.size.w {
            canvas.put(area.x + x, area.y, if x < filled { '█' } else { '░' });
        }
        let text = format!("{} {:.0}%", self.label, self.value * 100.0);
        canvas.text(area.x + 1, area.y, &text);
    }
}

#[derive(Debug)]
pub struct Table {
    rows: Vec<Vec<String>>,
}

impl Table {
    fn widths(&self) -> Vec<u16> {
        let columns = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        (0..columns)
            .map(|c| self.rows.iter().filter_map(|r| r.get(c)).map(|s| s.chars().count() as u16).max().unwrap_or(0))
            .collect()
    }
}

impl Widget for Table {
    fn measure(&self, width: u16) -> Size<u16> {
        let w = self.widths();
        let total = w.iter().sum::<u16>() + 2 * (w.len() as u16).saturating_sub(1);
        Size { w: total.min(width), h: self.rows.len() as u16 }
    }

    fn paint(&self, area: Rect, canvas: &mut Canvas) {
        let widths = self.widths();
        for (y, row) in (area.y..).zip(&self.rows) {
            let mut x = area.x;
            for (cell, w) in row.iter().zip(&widths) {
                let numeric = cell.parse::<f64>().is_ok();
                let pad = if numeric { *w - cell.chars().count() as u16 } else { 0 };
                canvas.text(x + pad, y, cell);
                x += w + 2;
            }
        }
    }
}

// ----------------------------------------------------------------- tree ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeId(usize);

#[derive(Debug, Default)]
struct Node {
    style: Style,
    children: Vec<NodeId>,
    widget: Option<Box<dyn Widget>>,
    area: Rect,
}

#[derive(Debug, Default)]
pub struct Tree {
    nodes: Vec<Node>,
    measured: RefCell<HashMap<(NodeId, u16), Size<u16>>>,
    hits: std::cell::Cell<u32>,
}

impl Tree {
    fn container(&mut self, style: &str, children: &[NodeId]) -> Result<NodeId, StyleError> {
        self.nodes.push(Node { style: style.parse()?, children: children.to_vec(), ..Node::default() });
        Ok(NodeId(self.nodes.len() - 1))
    }

    fn leaf<W: Widget + 'static>(&mut self, style: &str, widget: W) -> Result<NodeId, StyleError> {
        let id = self.container(style, &[])?;
        self.nodes[id.0].widget = Some(Box::new(widget));
        Ok(id)
    }

    /// Ends the validity of measured sizes, as the node may be changed.
    fn edit(&mut self, id: NodeId) -> &mut Node {
        self.measured.get_mut().clear();
        &mut self.nodes[id.0]
    }

    /// Outer size of a node that sizes itself.
    fn natural(&self, id: NodeId, width: u16) -> Size<u16> {
        if let Some(s) = self.measured.borrow().get(&(id, width)) {
            self.hits.set(self.hits.get() + 1);
            return *s;
        }
        let node = &self.nodes[id.0];
        let frame = node.style.frame();
        let (fw, fh) = (frame.left + frame.right, frame.top + frame.bottom);
        let limit = match node.style.width {
            Length::Cells(n) => n,
            Length::Percent(p) => p.of(width),
            _ => width,
        };
        let inner = limit.saturating_sub(fw);
        let content = match &node.widget {
            Some(w) => w.measure(inner),
            None => {
                let axis = node.style.axis;
                let sizes: Vec<Size<u16>> = node.children.iter().map(|c| self.natural(*c, inner)).collect();
                let gaps = node.style.gap * (sizes.len() as u16).saturating_sub(1);
                let main = sizes.iter().map(|s| s.main(axis)).fold(gaps, u16::saturating_add);
                let cross = sizes.iter().map(|s| s.cross(axis)).max().unwrap_or(0);
                Size::from_axes(axis, main, cross)
            }
        };
        let size = Size {
            w: if node.style.width == Length::Auto { content.w + fw } else { limit },
            h: match node.style.height {
                Length::Cells(n) => n,
                _ => content.h + fh,
            },
        };
        self.measured.borrow_mut().insert((id, width), size);
        size
    }

    fn layout(&mut self, id: NodeId, area: Rect) {
        self.nodes[id.0].area = area;
        let Node { style, children, .. } = &self.nodes[id.0];
        if children.is_empty() {
            return;
        }
        let axis = style.axis;
        let inner = area.inset(style.frame());
        let space = inner.size.main(axis).saturating_sub(style.gap * (children.len() as u16 - 1));
        let mut sizes = Vec::with_capacity(children.len());
        let (mut used, mut weights) = (0u16, 0u16);
        for &c in children {
            let main = match self.nodes[c.0].style.length(axis) {
                Length::Cells(n) => n,
                Length::Percent(p) => p.of(inner.size.main(axis)),
                Length::Fill(n) => {
                    weights += n;
                    0
                }
                Length::Auto => self.natural(c, inner.size.w).main(axis),
            };
            used += main;
            sizes.push(main);
        }
        // Spread what is left by weight; the first ones get the remainder.
        let mut free = space.saturating_sub(used);
        if weights > 0 {
            let unit = free / weights;
            let mut extra = free % weights;
            for (size, c) in sizes.iter_mut().zip(children) {
                if let Length::Fill(n) = self.nodes[c.0].style.length(axis) {
                    let bonus = extra.min(n);
                    extra -= bonus;
                    *size = unit * n + bonus;
                }
            }
            free = 0;
        } else if used > space {
            shrink(&mut sizes, used - space);
        }
        let mut at = shift(style.justify, free);
        let mut areas = Vec::new();
        for (&c, main) in children.iter().zip(sizes) {
            let child = &self.nodes[c.0].style;
            let room = inner.size.cross(axis);
            let cross_axis = if axis == Axis::Row { Axis::Column } else { Axis::Row };
            let cross = match child.length(cross_axis) {
                Length::Cells(n) => n.min(room),
                Length::Percent(p) => p.of(room),
                Length::Fill(_) => room,
                Length::Auto if style.align == Align::Stretch => room,
                Length::Auto => {
                    let width = if axis == Axis::Row { main } else { inner.size.w };
                    self.natural(c, width).cross(axis).min(room)
                }
            };
            let offset = shift(style.align, room - cross);
            let (x, y) = match axis {
                Axis::Row => (inner.x + at, inner.y + offset),
                Axis::Column => (inner.x + offset, inner.y + at),
            };
            areas.push((c, Rect { x, y, size: Size::from_axes(axis, main, cross) }));
            at += main + style.gap;
        }
        for (c, r) in areas {
            self.layout(c, r);
        }
    }

    fn paint(&self, id: NodeId, canvas: &mut Canvas) {
        let node = &self.nodes[id.0];
        canvas.clipped(node.area, |canvas| {
            canvas.border(node.area, node.style.border, node.style.title.as_deref());
            let inner = node.area.inset(node.style.frame());
            if let Some(w) = &node.widget {
                canvas.clipped(inner, |c| w.paint(inner, c));
            }
            for c in &node.children {
                self.paint(*c, canvas);
            }
        });
    }

    fn render(&mut self, root: NodeId, w: u16, h: u16) -> Canvas {
        let mut canvas = Canvas::new(Size { w, h });
        self.layout(root, Rect::new(0, 0, w, h));
        self.paint(root, &mut canvas);
        canvas
    }

    fn find(&self, name: &str) -> Vec<&dyn Widget> {
        self.nodes.iter().filter_map(|n| n.widget.as_deref()).filter(|w| w.name() == name).collect()
    }

    fn outline(&self, id: NodeId, depth: usize, out: &mut Vec<String>) {
        let n = &self.nodes[id.0];
        let name = match &n.widget {
            Some(w) => w.name(),
            None => format!("{:?}", n.style.axis).to_lowercase(),
        };
        let Rect { x, y, size: Size { w, h } } = n.area;
        out.push(format!("{:depth$}{name} {w}x{h}+{x}+{y}", "", depth = depth * 2));
        n.children.iter().for_each(|c| self.outline(*c, depth + 1, out));
    }
}

/// Takes `excess` cells away, always from the largest.
fn shrink(sizes: &mut [u16], mut excess: u16) {
    while excess > 0 {
        let Some(largest) = sizes.iter_mut().rev().max_by_key(|s| **s).filter(|s| **s > 0) else { return };
        *largest -= 1;
        excess -= 1;
    }
}

fn dashboard(tree: &mut Tree) -> Result<(NodeId, NodeId), StyleError> {
    let title = tree.leaf("height: 1; width: fill", Text::new("System overview").aligned(Align::Center))?;
    let about = tree.leaf(
        "border: round; title: About; padding: 0 1; width: 40%",
        Text::new("Every box is measured first, then placed. Long words like Donaudampfschifffahrt are cut.\n\nDone."),
    )?;
    let cpu = tree.leaf("width: fill", Gauge { value: 0.42, label: "cpu" })?;
    let mem = tree.leaf("width: fill", Gauge { value: 0.875, label: "mem" })?;
    let gauges = tree.container("border: single; title: Load; gap: 1; width: fill", &[cpu, mem])?;
    let rows = [["name", "pid", "cpu"], ["editor", "17", "3.5"], ["compiler", "4242", "88.25"]];
    let table = tree.leaf(
        "border: double; padding: 0 1",
        Table { rows: rows.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect() },
    )?;
    let right = tree.container("width: fill; gap: 0", &[gauges, table])?;
    let middle = tree.container("row; gap: 1; height: fill; width: fill", &[about, right])?;
    let root = tree.container("padding: 0 1; width: fill; height: fill", &[title, middle])?;
    Ok((root, about))
}

fn heavy(n: usize) -> Result<(usize, u32, u64), StyleError> {
    let mut tree = Tree::default();
    let mut rows = Vec::new();
    for r in 0..n {
        let mut cells = Vec::new();
        for c in 0..6 {
            let words = ["lorem", "ipsum", "dolor", "sit", "amet"].iter().cycle().skip(r + c).take(4 + (r * c) % 9);
            let text = words.copied().collect::<Vec<_>>().join(" ");
            let style = ["width: fill", "width: 20%", "width: fill 2; border: single"][(r + c) % 3];
            cells.push(tree.leaf(style, Text::new(&text))?);
        }
        rows.push(tree.container("row; gap: 1; align: center; width: fill", &cells)?);
    }
    let root = tree.container("gap: 0", &rows)?;
    let mut sum = 0u64;
    for w in [80, 100, 120, 90] {
        let canvas = tree.render(root, w, (n as u16).saturating_mul(4));
        sum = canvas.cells.iter().fold(sum, |s, c| s.rotate_left(5) ^ *c as u64);
    }
    Ok((tree.nodes.len(), tree.hits.get(), sum))
}

fn main() {
    let scale: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(12);
    let mut tree = Tree::default();
    let (root, about) = match dashboard(&mut tree) {
        Ok(ids) => ids,
        Err(e) => panic!("bad style: {e}"),
    };
    print!("{}", tree.render(root, 64, 14));
    let mut outline = Vec::new();
    tree.outline(root, 0, &mut outline);
    println!("{}", outline.join("\n"));

    let node = tree.edit(about);
    println!("about has {} children", node.children.len());
    node.style.width = Length::Cells(18);
    node.style.border = Border::Double;
    print!("{}", tree.render(root, 50, 16));
    let texts: Vec<usize> = tree.find("text").iter().filter_map(|t| t.content_len()).collect();
    println!("{} gauges, text lengths {texts:?}", tree.find("gauge").len());

    for (justify, align) in [("start", "start"), ("center", "end"), ("end", "center")] {
        let mut t = Tree::default();
        let kids: Vec<NodeId> = ["a", "bb\nbb", "ccc"].iter().filter_map(|s| t.leaf("", Text::new(s)).ok()).collect();
        let style = format!("row; justify: {justify}; align: {align}; border: single; gap: 2; title: {justify}/{align}");
        let root = t.container(&style, &kids).unwrap();
        print!("{}", t.render(root, 24, 5));
    }
    for bad in ["colour: red", "width: 120%", "row; padding: 1 2 3", "gap", "gap: -1", "border: dotted"] {
        match bad.parse::<Style>() {
            Ok(s) => println!("{bad}: {s:?}"),
            Err(e) => println!("{bad}: {e}"),
        }
    }
    println!("{:?}", heavy(scale));
}

#[test]
fn wraps_words() {
    assert_eq!(wrap("aa bb cc", 5), ["aa bb", "cc"]);
    assert_eq!(wrap("abcdefgh i", 3), ["abc", "def", "gh", "i"]);
    assert_eq!(wrap("a\n\nb", 9), ["a", "", "b"]);
    assert!(wrap("abc", 0).is_empty());
}

#[test]
fn rectangles() {
    let r = Rect::new(2, 2, 10, 4);
    assert_eq!(r.inset(Edges::all(1)), Rect::new(3, 3, 8, 2));
    assert_eq!(r.intersect(Rect::new(0, 0, 4, 9)), Some(Rect::new(2, 2, 2, 4)));
    assert_eq!(r.intersect(Rect::new(12, 2, 1, 1)), None);
}

#[test]
fn styles() {
    let s: Style = "row; padding: 1 2; width: fill 3".parse().unwrap();
    assert_eq!(s, Style { axis: Axis::Row, padding: Edges { top: 1, right: 2, bottom: 1, left: 2 }, width: Length::Fill(3), ..Default::default() });
    assert_eq!("x: 1".parse::<Style>(), Err(StyleError::UnknownProperty("x".into())));
}

#[test]
fn fill_shares_the_remainder() {
    let mut t = Tree::default();
    let kids: Vec<_> = (1..=3).map(|n| t.container(&format!("width: fill {n}"), &[]).unwrap()).collect();
    let root = t.container("row", &kids).unwrap();
    t.layout(root, Rect::new(0, 0, 20, 1));
    let widths: Vec<u16> = kids.iter().map(|k| t.nodes[k.0].area.size.w).collect();
    assert_eq!(widths, [4, 7, 9]);
    assert_eq!(widths.iter().sum::<u16>(), 20);
}

#[test]
fn shrinks_the_largest() {
    let mut v = [5, 9, 2];
    shrink(&mut v, 6);
    assert_eq!(v, [4, 4, 2]);
}
