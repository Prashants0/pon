
fn main(){
let mut a=std::char::decode_utf16([0xd800u16,0xd801,0xd802,0xdc01,0xd800]);while let Some(x)=a.next(){println!("{:?} {:?} {:?}",x,a.size_hint(),a);}
}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Needless refusal: Rust prints decoded results and iterator state; Tovi
// not-printable for DecodeUtf16<array::IntoIter<u16, 5>>. std.tovi:1189
// already supplies Debug. Resolve that impl with the array iterator Debug bound
// before structural format checks in the front end.
