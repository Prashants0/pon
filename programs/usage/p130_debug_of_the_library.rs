// What the library writes for its own types: as one line, on several lines, and in which pieces.
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::{self, Debug, Write};
use std::hash::{BuildHasherDefault, DefaultHasher};
use std::io::{self, BufReader, BufWriter, Error, ErrorKind, Write as _};

struct Pieces(Vec<String>, usize);
impl Write for Pieces {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.1 == 0 { return Err(fmt::Error) }
        self.1 -= 1;
        self.0.push(s.to_string());
        Ok(())
    }
}
fn show(x: &dyn Debug) {
    println!("{x:?}");
    println!("{x:#?}");
    println!("{:#?}", Some((1, x)));
    let mut p = Pieces(vec![], 1000);
    let _ = write!(p, "{x:?}");
    println!("{:?}", p.0);
    let mut p = Pieces(vec![], 1000);
    let _ = write!(p, "{x:#?}");
    println!("{:?}", p.0);
    let mut p = Pieces(vec![], 3);
    println!("{:?} {:?}", write!(p, "{x:?}"), p.0);
}
enum E { A, B(#[allow(dead_code)] i32) }
#[derive(Debug)]
struct Fails;
impl io::Write for Fails {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> { Err(Error::from(ErrorKind::BrokenPipe)) }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
fn main() {
    // A `'` stands in a text as it is, but not alone.
    println!("{:?} {:?} {:?}", std::ffi::OsString::from("it's \"x\""), std::path::Path::new("'"), b"'\xff'".utf8_chunks());
    show(&Error::other("bad"));
    show(&Error::new(ErrorKind::InvalidData, Error::from(ErrorKind::NotFound)));
    show(&Error::from(ErrorKind::PermissionDenied));
    show(&io::Read::read_exact(&mut &b"ab"[..], &mut [0; 3]).unwrap_err());
    show(&io::stdin());
    show(&io::stderr());
    show(&io::stdout().lock());
    show(&BufReader::with_capacity(16, &b"abc"[..]));
    let mut w = BufWriter::with_capacity(8, Fails);
    let _ = w.write(b"xyz");
    show(&w);
    show(&w.into_inner().unwrap_err());
    let r = RefCell::new(vec![1, 2]);
    show(&r);
    { let _b = r.borrow_mut(); show(&r); }
    show(&std::mem::discriminant(&E::B(1)));
    show(&std::mem::discriminant(&E::A));
    show(&"aé".encode_utf16());
    show(&b'\n'.escape_ascii());
    show(&std::iter::repeat_with(|| 1));
    show(&BuildHasherDefault::<DefaultHasher>::new());

    let mut m: HashMap<u8, u8, BuildHasherDefault<DefaultHasher>> = (0..20).map(|x| (x, x)).collect();
    m.shrink_to(usize::MAX);
    let mut left = 20;
    let mut it = m.extract_if(|k, _| k % 5 == 0);
    while let Some((k, _)) = it.next() { left -= 1; assert!(k % 5 == 0 && it.size_hint().1.unwrap() <= left); }
    println!("{:?}", it.size_hint());
    println!("{}", m.len());
    m.shrink_to(17);
    m.shrink_to(0);
    m.clear();
    m.shrink_to(usize::MAX);
    m.shrink_to_fit();
    let mut s: std::collections::HashSet<u8> = (0..9).collect();
    s.shrink_to(usize::MAX);
    let mut it = s.extract_if(|_| false);
    println!("{:?} {:?} {:?}", it.size_hint(), it.next(), it.size_hint());
    let mut all = m.extract_if(|_, _| true);
    println!("{:?} {:?}", all.next(), all.size_hint());
}
