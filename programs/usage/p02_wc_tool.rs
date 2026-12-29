use std::env;
use std::io::{self, Read};

#[derive(Default)]
struct Counts {
    lines: usize,
    words: usize,
    bytes: usize,
    chars: usize,
    max_line_len: usize,
}

impl Counts {
    fn from_text(text: &str) -> Self {
        let mut c = Counts {
            bytes: text.len(),
            chars: text.chars().count(),
            ..Default::default()
        };
        let mut in_word = false;
        let mut cur_line_chars = 0usize;

        for ch in text.chars() {
            if ch == '\n' {
                c.lines += 1;
                if cur_line_chars > c.max_line_len {
                    c.max_line_len = cur_line_chars;
                }
                cur_line_chars = 0;
            } else {
                cur_line_chars += 1;
            }
            if ch.is_whitespace() {
                in_word = false;
            } else if !in_word {
                in_word = true;
                c.words += 1;
            }
        }
        if cur_line_chars > c.max_line_len {
            c.max_line_len = cur_line_chars;
        }
        c
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut show_l = false;
    let mut show_w = false;
    let mut show_c = false;
    let mut show_m = false;
    let mut show_max = false;

    for a in &args {
        match a.as_str() {
            "-l" | "--lines" => show_l = true,
            "-w" | "--words" => show_w = true,
            "-c" | "--bytes" => show_c = true,
            "-m" | "--chars" => show_m = true,
            "-L" | "--max-line-length" => show_max = true,
            other => {
                eprintln!("unknown option: {other}");
                std::process::exit(2);
            }
        }
    }

    if !(show_l || show_w || show_c || show_m || show_max) {
        show_l = true;
        show_w = true;
        show_c = true;
    }

    let mut input = String::new();
    io::stdin().read_to_string(&mut input).expect("failed to read stdin");
    let counts = Counts::from_text(&input);

    let mut fields = Vec::new();
    if show_l {
        fields.push(format!("lines={:>4}", counts.lines));
    }
    if show_w {
        fields.push(format!("words={:>4}", counts.words));
    }
    if show_c {
        fields.push(format!("bytes={:>4}", counts.bytes));
    }
    if show_m {
        fields.push(format!("chars={:>4}", counts.chars));
    }
    if show_max {
        fields.push(format!("max={:>4}", counts.max_line_len));
    }
    println!("{}", fields.join(" "));
}
