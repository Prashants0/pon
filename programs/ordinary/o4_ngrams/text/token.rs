use std::iter::Peekable;
use std::str::CharIndices;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token<'a> {
    Word(&'a str),
    Number(u64),
    Mark(char),
}

impl<'a> Token<'a> {
    pub fn word(&self) -> Option<&'a str> {
        match *self {
            Token::Word(w) => Some(w),
            _ => None,
        }
    }
}

pub struct Tokens<'a> {
    text: &'a str,
    chars: Peekable<CharIndices<'a>>,
}

impl<'a> Tokens<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Tokens { text, chars: text.char_indices().peekable() }
    }

    /// Takes characters while `keep` says so; gives the end.
    fn run(&mut self, start: usize, keep: impl Fn(char, Option<char>) -> bool) -> usize {
        let mut end = start;
        while let Some(&(i, c)) = self.chars.peek() {
            let after = self.text[i + c.len_utf8()..].chars().next();
            if !keep(c, after) {
                return i;
            }
            end = i + c.len_utf8();
            self.chars.next();
        }
        end
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        let (start, first) = loop {
            let (i, c) = self.chars.next()?;
            if !c.is_whitespace() {
                break (i, c);
            }
        };
        let from = start + first.len_utf8();
        Some(if first.is_ascii_digit() {
            let end = self.run(from, |c, _| c.is_ascii_digit());
            match self.text[start..end].parse() {
                Ok(n) => Token::Number(n),
                Err(_) => Token::Word(&self.text[start..end]),
            }
        } else if first.is_alphabetic() {
            // An apostrophe or a hyphen belongs to the word when a letter follows it.
            let end = self.run(from, |c, after| c.is_alphabetic() || (matches!(c, '\'' | '-') && after.is_some_and(char::is_alphabetic)));
            Token::Word(&self.text[start..end])
        } else {
            Token::Mark(first)
        })
    }
}
