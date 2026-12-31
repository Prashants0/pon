//! Turns a small Markdown document into HTML: headings, lists, code blocks,
//! quotes, paragraphs, and inline emphasis, code and links.
use std::borrow::Cow;
use std::fmt::Write as _;

#[derive(Debug, PartialEq)]
enum Block<'a> {
    Heading(u8, &'a str),
    Paragraph(Vec<&'a str>),
    Code { lang: Option<&'a str>, lines: Vec<&'a str> },
    List { ordered: bool, items: Vec<String> },
    Quote(Vec<&'a str>),
    Rule,
}

fn escape(text: &str) -> Cow<'_, str> {
    if !text.contains(['<', '>', '&', '"']) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    Cow::Owned(out)
}

fn list_marker(line: &str) -> Option<(bool, &str)> {
    let trimmed = line.trim_start();
    if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
        return Some((false, rest));
    }
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 {
        if let Some(rest) = trimmed[digits..].strip_prefix(". ") {
            return Some((true, rest));
        }
    }
    None
}

fn parse_blocks(source: &str) -> Vec<Block<'_>> {
    let mut blocks = Vec::new();
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(lang) = trimmed.strip_prefix("```") {
            let mut code = Vec::new();
            for inner in lines.by_ref() {
                if inner.trim_end() == "```" {
                    break;
                }
                code.push(inner);
            }
            blocks.push(Block::Code { lang: Some(lang).filter(|l| !l.is_empty()), lines: code });
        } else if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|&c| c == '#').count();
            if level <= 6 && trimmed[level..].starts_with(' ') {
                blocks.push(Block::Heading(level as u8, trimmed[level..].trim().trim_end_matches('#').trim_end()));
            } else {
                blocks.push(Block::Paragraph(vec![trimmed]));
            }
        } else if trimmed.len() >= 3 && trimmed.chars().all(|c| c == '-') {
            blocks.push(Block::Rule);
        } else if let Some(first) = trimmed.strip_prefix('>') {
            let mut quote = vec![first.trim_start()];
            while let Some(next) = lines.next_if(|l| l.trim_start().starts_with('>')) {
                quote.push(next.trim_start()[1..].trim_start());
            }
            blocks.push(Block::Quote(quote));
        } else if let Some((ordered, first)) = list_marker(line) {
            let mut items = vec![first.to_string()];
            loop {
                match lines.peek().copied() {
                    Some(next) if list_marker(next).is_some_and(|(o, _)| o == ordered) => {
                        items.push(list_marker(next).unwrap().1.to_string());
                    }
                    Some(next) if next.starts_with("  ") && !next.trim().is_empty() => {
                        let last = items.last_mut().unwrap();
                        last.push(' ');
                        last.push_str(next.trim());
                    }
                    _ => break,
                }
                lines.next();
            }
            blocks.push(Block::List { ordered, items });
        } else {
            let mut para = vec![trimmed];
            while let Some(next) = lines.peek() {
                let t = next.trim();
                if t.is_empty() || t.starts_with('#') || t.starts_with("```") || t.starts_with('>') || list_marker(next).is_some() {
                    break;
                }
                para.push(t);
                lines.next();
            }
            blocks.push(Block::Paragraph(para));
        }
    }
    blocks
}

/// Inline markup. Works on bytes because all markers are ASCII.
fn inline(text: &str) -> String {
    let mut out = String::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut plain_from = 0;
    let flush = |out: &mut String, from: usize, to: usize| out.push_str(&escape(&text[from..to]));
    while i < bytes.len() {
        let rest = &text[i..];
        let (consumed, html) = if let Some(body) = rest.strip_prefix("**").and_then(|r| r.find("**").map(|end| &r[..end])) {
            (body.len() + 4, format!("<strong>{}</strong>", inline(body)))
        } else if bytes[i] == b'`' {
            match rest[1..].find('`') {
                Some(end) => (end + 2, format!("<code>{}</code>", escape(&rest[1..=end]))),
                None => (0, String::new()),
            }
        } else if bytes[i] == b'*' || bytes[i] == b'_' {
            let marker = bytes[i] as char;
            match rest[1..].find(marker) {
                Some(end) if end > 0 => (end + 2, format!("<em>{}</em>", inline(&rest[1..=end]))),
                _ => (0, String::new()),
            }
        } else if bytes[i] == b'[' {
            let link = rest.find("](").and_then(|mid| {
                let close = rest[mid..].find(')')? + mid;
                Some((&rest[1..mid], &rest[mid + 2..close], close + 1))
            });
            match link {
                Some((label, url, len)) if !label.contains('[') => {
                    (len, format!("<a href=\"{}\">{}</a>", escape(url), inline(label)))
                }
                _ => (0, String::new()),
            }
        } else {
            (0, String::new())
        };
        if consumed == 0 {
            i += 1;
            while !text.is_char_boundary(i) {
                i += 1;
            }
            continue;
        }
        flush(&mut out, plain_from, i);
        out += &html;
        i += consumed;
        plain_from = i;
    }
    flush(&mut out, plain_from, bytes.len());
    out
}

fn slug(title: &str) -> String {
    let mut out = String::new();
    for word in title.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push('-');
        }
        out.extend(word.chars().flat_map(char::to_lowercase));
    }
    out
}

fn render(blocks: &[Block<'_>]) -> String {
    let mut html = String::new();
    for block in blocks {
        match block {
            Block::Heading(level, text) => {
                writeln!(html, "<h{level} id=\"{}\">{}</h{level}>", slug(text), inline(text)).unwrap();
            }
            Block::Paragraph(lines) => {
                let joined = lines.join(" ");
                writeln!(html, "<p>{}</p>", inline(&joined)).unwrap();
            }
            Block::Code { lang, lines } => {
                match lang {
                    Some(lang) => write!(html, "<pre><code class=\"language-{lang}\">").unwrap(),
                    None => html.push_str("<pre><code>"),
                }
                for line in lines {
                    html.push_str(&escape(line));
                    html.push('\n');
                }
                html.push_str("</code></pre>\n");
            }
            Block::List { ordered, items } => {
                let tag = if *ordered { "ol" } else { "ul" };
                let _ = writeln!(html, "<{tag}>");
                for item in items {
                    let _ = writeln!(html, "  <li>{}</li>", inline(item));
                }
                let _ = writeln!(html, "</{tag}>");
            }
            Block::Quote(lines) => {
                let inner = render(&parse_blocks(&lines.join("\n")));
                html.push_str("<blockquote>\n");
                for line in inner.lines() {
                    html.push_str("  ");
                    html.push_str(line);
                    html.push('\n');
                }
                html.push_str("</blockquote>\n");
            }
            Block::Rule => html.push_str("<hr>\n"),
        }
    }
    html
}

fn outline(blocks: &[Block]) -> Vec<String> {
    let mut counters = [0u32; 6];
    blocks
        .iter()
        .filter_map(|b| match b {
            &Block::Heading(level, text) => Some((level as usize, text)),
            _ => None,
        })
        .map(|(level, text)| {
            counters[level - 1] += 1;
            counters[level..].fill(0);
            let number = counters[..level].iter().map(u32::to_string).collect::<Vec<_>>().join(".");
            format!("{}{number} {text}", "  ".repeat(level - 1))
        })
        .collect()
}

const DOC: &str = "\
# Release notes

Version **2.1** is out. It fixes the `parse<T>` bug & brings
_faster_ start-up, see [the guide](https://example.org/guide?a=1&b=2).

## What changed ##

- New `--fast` flag
- Paths with *spaces* work
  on every system
- Fixed: 1 < 2 was shown as \"true\"

1. Download it
2. Run `install.sh`
10. Enjoy

---

> A quote with **bold** words
> - and a list
> - inside

### Example

```rust
fn main() { println!(\"a < b && c > d\"); }
```

```
plain <text>
```

#NotAHeading and a [broken link](
Ünïcödé text with a * lone star and `open code
";

fn main() {
    let blocks = parse_blocks(DOC);
    let html = render(&blocks);
    print!("{html}");
    println!("-- outline");
    for line in outline(&blocks) {
        println!("{line}");
    }
    let (mut words, mut code_lines) = (0, 0);
    for block in &blocks {
        match block {
            Block::Paragraph(lines) | Block::Quote(lines) => words += lines.iter().map(|l| l.split_whitespace().count()).sum::<usize>(),
            Block::List { items, .. } => words += items.iter().map(|l| l.split_whitespace().count()).sum::<usize>(),
            Block::Code { lines, .. } => code_lines += lines.len(),
            Block::Heading(..) | Block::Rule => {}
        }
    }
    println!("{} blocks, {words} words, {code_lines} code lines, {} bytes of html", blocks.len(), html.len());
    assert_eq!(blocks.first(), Some(&Block::Heading(1, "Release notes")));
    assert!(matches!(escape("plain"), Cow::Borrowed(_)));
}
