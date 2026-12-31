// Wraps, justifies and aligns paragraphs; widths count characters, not bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Align {
    Left,
    Right,
    Center,
    Justify,
}

struct Layout {
    width: usize,
    align: Align,
    indent: usize,
    hanging: usize,
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// Breaks a word that is longer than a line into pieces.
fn pieces(word: &str, width: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = word;
    while char_len(rest) > width {
        let cut = rest.char_indices().nth(width).map_or(rest.len(), |(i, _)| i);
        out.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    out.push(rest);
    out
}

impl Layout {
    fn lines<'t>(&self, text: &'t str) -> Vec<Vec<&'t str>> {
        let mut lines: Vec<Vec<&'t str>> = Vec::new();
        let mut current: Vec<&'t str> = Vec::new();
        let mut used = 0;
        let room = |n: usize| self.width - if n == 0 { self.indent } else { self.hanging };
        for word in text.split_whitespace() {
            for piece in pieces(word, room(lines.len())) {
                let len = char_len(piece);
                let needed = if current.is_empty() { len } else { used + 1 + len };
                if needed > room(lines.len()) && !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                    used = len;
                } else {
                    used = needed;
                }
                current.push(piece);
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
        lines
    }

    fn render(&self, text: &str) -> Vec<String> {
        let lines = self.lines(text);
        let last = lines.len().saturating_sub(1);
        lines
            .iter()
            .enumerate()
            .map(|(n, words)| {
                let margin = if n == 0 { self.indent } else { self.hanging };
                let room = self.width - margin;
                let body = match self.align {
                    Align::Justify if n != last && words.len() > 1 => justify(words, room),
                    Align::Left | Align::Justify => words.join(" "),
                    Align::Right => format!("{:>room$}", words.join(" ")),
                    Align::Center => format!("{:^room$}", words.join(" ")),
                };
                format!("{}{}", " ".repeat(margin), body.trim_end())
            })
            .collect()
    }
}

fn justify(words: &[&str], room: usize) -> String {
    let letters: usize = words.iter().map(|w| char_len(w)).sum();
    let gaps = words.len() - 1;
    let spaces = room.saturating_sub(letters);
    let (each, extra) = (spaces / gaps, spaces % gaps);
    let mut line = String::with_capacity(room);
    for (i, word) in words.iter().enumerate() {
        line.push_str(word);
        if i < gaps {
            line.extend(std::iter::repeat_n(' ', each + usize::from(i < extra)));
        }
    }
    line
}

fn boxed(lines: &[String], width: usize, title: &str) -> String {
    let mut out = format!("+{:-^w$}+\n", format!(" {title} "), w = width + 2);
    for line in lines {
        out += &format!("| {}{} |\n", line, " ".repeat(width - char_len(line)));
    }
    out + &format!("+{}+", "-".repeat(width + 2))
}

fn columns(left: &[String], right: &[String], width: usize) -> Vec<String> {
    let rows = left.len().max(right.len());
    (0..rows)
        .map(|i| {
            let l = left.get(i).map_or("", String::as_str);
            let r = right.get(i).map_or("", String::as_str);
            format!("{l}{} | {r}", " ".repeat(width - char_len(l))).trim_end().to_string()
        })
        .collect()
}

const TEXT: &str = "Typography is the art and technique of arranging type to make written language legible, readable and appealing when displayed. \
The arrangement of type involves selecting typefaces, point sizes, line lengths, line-spacing (leading), and letter-spacing.";
const GERMAN: &str = "Die Donaudampfschifffahrtsgesellschaftskapitänsmütze lag über dem Stuhl; daneben eine Tüte Äpfel, größer als üblich.";

fn main() {
    for (align, width) in [(Align::Left, 40), (Align::Right, 40), (Align::Center, 36), (Align::Justify, 44)] {
        let layout = Layout { width, align, indent: 0, hanging: 0 };
        println!("{}", boxed(&layout.render(TEXT), width, &format!("{align:?} {width}")));
    }
    let list = Layout { width: 34, align: Align::Left, indent: 0, hanging: 3 };
    println!("hanging indent:");
    for item in ["1. selecting typefaces and point sizes for the body", "2. line lengths", "3. the spacing between letters, between words and between lines of the text"] {
        for line in list.render(item) {
            println!("  {line}");
        }
    }
    let first = Layout { width: 30, align: Align::Justify, indent: 4, hanging: 0 };
    let narrow = Layout { width: 24, align: Align::Left, indent: 0, hanging: 0 };
    println!("two columns:");
    for line in columns(&first.render(GERMAN), &narrow.render(TEXT), 30) {
        println!("{line}");
    }
    let tiny = Layout { width: 9, align: Align::Center, indent: 0, hanging: 0 };
    println!("{}", boxed(&tiny.render("supercalifragilistic ok é ünïcödé-wörter"), 9, "tiny"));
    let stats: Vec<(usize, usize)> = [20, 30, 50, 80].iter().map(|&w| {
        let lines = Layout { width: w, align: Align::Left, indent: 0, hanging: 0 }.render(TEXT);
        (w, lines.len())
    }).collect();
    println!("lines by width: {stats:?}");
    println!("{:?}", Layout { width: 10, align: Align::Justify, indent: 2, hanging: 0 }.render("   "));
    println!("{:?}", justify(&["a", "b", "c"], 10));
}
