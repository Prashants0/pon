fn main() { println!("{} {:?}", Some('ä').map_or(0, char::len_utf8), "a b".chars().map(char::is_whitespace).collect::<Vec<bool>>()); }
