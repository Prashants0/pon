// Values that are only made and thrown away, with borrowed parts that a function returns: all of it runs, nothing is stored.
use std::fmt::Debug;
#[derive(Debug, Clone, Copy)]
struct Name<'a> { text: &'a str, list: &'a [i32], n: u8 }
enum Way<'a> { Text(&'a str), Pair { a: &'a str, b: &'a dyn Debug }, No }
fn s(n: u32) -> &'static str { println!("s {n}"); "xyz" }
fn list(n: u32) -> &'static [i32] { println!("list {n}"); &[1, 2, 3] }
fn shown(n: u32) -> &'static dyn Debug { println!("shown {n}"); &7 }
fn one(n: u32) -> &'static i32 { println!("one {n}"); &5 }
fn name(n: u32) -> Name<'static> { println!("name {n}"); Name { text: s(n), list: list(n), n: 1 } }
fn main() {
    let v = std::env::args().count() as u32;
    println!("{}", ["", "", "", s(1)].is_empty());
    println!("{}", [s(2), ""].len());
    println!("{}", (&["", s(3)]).len());
    println!("{}", [(1, s(4)); 3].len());
    println!("{}", [Some(s(5)), None].len());
    println!("{}", ["a", if v > 0 { s(6) } else { "b" }].len());
    println!("{}", [list(7), &[4]].len());
    println!("{}", [shown(8), &"b"].len());
    println!("{}", [one(9), &3].len());
    println!("{}", [name(10), Name { text: s(11), ..name(12) }].len());
    ["", s(13)];
    ("", s(14), list(15), shown(16), one(17), v);
    let _ = ("", s(18));
    let _ = Some(list(19));
    let _ = Name { text: s(20), list: list(21), n: 3 };
    let _ = [Way::Text(s(22)), Way::Pair { a: s(23), b: shown(24) }, Way::No];
    let _ = [[s(25); 2]; 2];
    let _ = (match v { 0 => "", _ => s(26) }, { let t = s(27); &t[1..] });
    for i in 0..2 { ("", if i == 0 { continue } else { s(28) }); }
    println!("{:?}", (|| { ("", s(29)); Some(("", None::<&str>?)) })());
}
