//! A lexer whose symbols, words and match arms come from one table.
macro_rules! tokens {
    (
        symbols { $($sym:literal => $sym_name:ident),* $(,)? }
        words { $($word:literal => $word_name:ident),* $(,)? }
    ) => {
        #[derive(Debug, Clone, PartialEq)]
        enum Token<'a> {
            $($sym_name,)*
            $($word_name,)*
            Name(&'a str),
            Number(u64),
        }

        impl Token<'_> {
            fn symbol(c: char) -> Option<Self> {
                match c {
                    $($sym => Some(Token::$sym_name),)*
                    _ => None,
                }
            }
            fn text(&self) -> String {
                match self {
                    $(Token::$sym_name => $sym.to_string(),)*
                    $(Token::$word_name => $word.to_string(),)*
                    Token::Name(n) => n.to_string(),
                    Token::Number(n) => n.to_string(),
                }
            }
        }

        fn word(text: &str) -> Token<'_> {
            match text {
                $($word => Token::$word_name,)*
                _ => Token::Name(text),
            }
        }
    };
}

tokens! {
    symbols {
        '(' => Open,
        ')' => Close,
        '+' => Plus,
        '*' => Star,
        '=' => Equal,
        ';' => Semicolon,
    }
    words {
        "let" => Let,
        "print" => Print,
    }
}

macro_rules! digit {
    () => { '0'..='9' };
}
macro_rules! letter {
    () => { 'a'..='z' | 'A'..='Z' | '_' };
}

macro_rules! bad {
    ($at:expr, $($what:tt)*) => { return Err((($at) + 1, format!($($what)*))) };
}

fn lex(src: &str) -> Result<Vec<Token<'_>>, (usize, String)> {
    let mut out = vec![];
    let mut chars = src.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let mut end = at + c.len_utf8();
        match c {
            ' ' | '\n' => {}
            digit!() => {
                while let Some((i, digit!())) = chars.peek() {
                    end = i + 1;
                    chars.next();
                }
                match src[at..end].parse() {
                    Ok(n) => out.push(Token::Number(n)),
                    Err(_) => bad!(at, "{} is too large", &src[at..end]),
                }
            }
            letter!() => {
                while let Some((i, letter!() | digit!())) = chars.peek() {
                    end = i + 1;
                    chars.next();
                }
                out.push(word(&src[at..end]));
            }
            _ => match Token::symbol(c) {
                Some(t) => out.push(t),
                None => bad!(at, "unknown character {c:?}"),
            },
        }
    }
    Ok(out)
}

fn main() {
    let tokens = lex("let total_1 = (12 + x) * 3;\nprint total_1;").unwrap();
    for t in &tokens {
        println!("{t:?}");
    }
    println!("{}", tokens.iter().map(|t| t.text()).collect::<Vec<_>>().join(" "));
    println!("{:?}", lex("let a ? 1"));
    println!("{:?}", lex("x = 99999999999999999999999"));
    println!("{}", tokens.iter().filter(|t| matches!(t, Token::Name(_) | Token::Number(1..))).count());
}
