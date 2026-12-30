// UTF-16, control characters, and references to one thing as an array or a slice.
use std::char::{self, DecodeUtf16Error, REPLACEMENT_CHARACTER, decode_utf16};
use std::string::FromUtf16Error;
fn read(v: &[u16]) -> Result<String, FromUtf16Error> { let s = String::from_utf16(v)?; Ok(s + "!") }
fn main() {
    println!("{:?} {:?} {:?} {:?}", char::from_u32(0x41), std::char::from_u32(0xD800), char::from_digit(11, 16), std::char::from_digit(9, 8));
    println!("{:?} {:?} {}", char::MAX, std::char::MAX, REPLACEMENT_CHARACTER);
    for c in ['a', '\n', '\u{7f}', '\u{9f}', '\u{a0}', 'ß', '😀'] {
        let mut b = [0; 2];
        println!("{} {} {:?}", c.is_control(), c.len_utf16(), c.encode_utf16(&mut b));
        let mut d = c; d.make_ascii_uppercase(); print!("{d:?} "); d.make_ascii_lowercase(); println!("{d:?}");
    }
    let s = "aß😀z";
    let v: Vec<u16> = s.encode_utf16().collect();
    println!("{v:?} {:?} {:?}", s.encode_utf16().size_hint(), s.encode_utf16().count());
    let mut e = "😀a".encode_utf16(); e.next(); println!("{:?} {:?} {e:?}", e.size_hint(), e.clone().collect::<Vec<_>>());
    println!("{:?} {}", String::from_utf16(&v), String::from_utf16_lossy(&v));
    let bad = [0x61, 0xD83D, 0x62, 0xDC00, 0xD83D];
    println!("{:?} {}", String::from_utf16(&bad), String::from_utf16_lossy(&bad));
    match read(&bad) { Ok(s) => println!("{s}"), Err(e) => println!("{}", { let b: Box<dyn std::error::Error> = e.into(); b.to_string() }) }
    println!("{}", read(&v).unwrap());
    let all: Vec<Result<char, u16>> = decode_utf16(bad).map(|r| r.map_err(|e| e.unpaired_surrogate())).collect();
    println!("{all:?}");
    let e: DecodeUtf16Error = decode_utf16(vec![0xDC01]).next().unwrap().unwrap_err();
    println!("{e} {e:?}");
    let mut d = decode_utf16([0xD83D, 0x62, 0x63]); println!("{:?}", d.size_hint()); d.next(); println!("{:?}", d.size_hint());
    let mut t = String::from("héllo"); t.extend_from_within(1..3); t.extend_from_within(..=0); t.extend_from_within(5..); println!("{t}");
    println!("[{}] [{}] [{}] [{}]", " a ".trim_left(), " a ".trim_right(), "xxaxx".trim_left_matches('x'), "xxaxx".trim_right_matches("x"));
    let x = 5; let mut y = String::from("q");
    println!("{:?} {:?}", std::array::from_ref(&x), std::slice::from_ref(&y));
    std::slice::from_mut(&mut y)[0].push('w'); std::array::from_mut(&mut y)[0].push('e'); println!("{y}");
    println!("{:?} {:?}", std::array::repeat::<_, 3>(String::from("k")), std::array::repeat::<u8, 0>(1));
    std::hint::spin_loop(); println!("{}", std::hint::select_unpredictable(x > 3, "big", "small"));
}
