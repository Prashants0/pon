//! Cutting a text into tokens and sentences; nothing is copied.
mod token;

pub use token::{Token, Tokens};

pub fn tokens(text: &str) -> Tokens<'_> {
    Tokens::new(text)
}

/// Sentences end at `.`, `!` or `?` followed by white space or the end; several marks stay together.
pub fn sentences(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text.trim_start();
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let mut end = rest.len();
        let mut chars = rest.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            let closes = matches!(c, '.' | '!' | '?');
            if closes && chars.peek().is_none_or(|(_, next)| next.is_whitespace()) {
                end = i + c.len_utf8();
                break;
            }
        }
        let (sentence, after) = rest.split_at(end);
        rest = after.trim_start();
        Some(sentence)
    })
}
