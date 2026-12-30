use std::fmt::{self, Binary, Debug, Display, LowerExp, LowerHex, Octal, UpperExp, UpperHex};
use std::num::{NonZero, NonZeroU8, Saturating, Wrapping};
#[derive(Debug, Clone, Copy)]
struct Color(u8, u8, u8);
impl LowerHex for Color { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { if f.alternate() { f.write_str("#")? } write!(f, "{:02x}{:02x}{:02x}", self.0, self.1, self.2) } }
impl UpperHex for Color { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { let n = (self.0 as u32) << 16 | (self.1 as u32) << 8 | self.2 as u32; UpperHex::fmt(&n, f) } }
struct Flags(u32);
impl Binary for Flags { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { Binary::fmt(&self.0, f) } }
impl Octal for Flags { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Octal::fmt(&self.0, f) } }
impl LowerHex for Flags { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { let v = self.0; LowerHex::fmt(&v, f) } }
impl Display for Flags { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "Flags({:#b} {self:x})", self.0) } }
struct Sci<T>(T);
impl<T: LowerExp> LowerExp for Sci<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("~")?; self.0.fmt(f) } }
impl<T: UpperExp> UpperExp for Sci<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { UpperExp::fmt(&self.0, f) } }
struct Bytes<'a>(&'a [u8]);
impl LowerHex for Bytes<'_> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { for (i, b) in self.0.iter().enumerate() { if i > 0 && f.alternate() { f.write_str(":")? } write!(f, "{b:02x}")? } Ok(()) } }
fn hex<T: LowerHex>(t: T) -> String { format!("{t:x} {t:#x} {t:#010x} {:>12x}|{:<9x}|{:^+9x}", t, &t, &&t) }
fn all<T: LowerHex + UpperHex + Octal + Binary + LowerExp + UpperExp + Display + ?Sized>(t: &T) { println!("{t} {t:x} {t:X} {t:o} {t:b} {t:e} {t:E} {t:#012X} {t:#o} {t:+e} {t:.2e} {t:12.1E}|"); }
fn dump(items: &[impl LowerHex]) -> String { items.iter().map(|i| format!("{i:02x}")).collect::<Vec<_>>().join(" ") }
struct Bad; impl LowerHex for Bad { fn fmt(&self, _: &mut fmt::Formatter) -> fmt::Result { Err(fmt::Error) } }
fn main() {
    let c = Color(255, 128, 7);
    println!("{c:x} {c:#x} {c:X} {c:#X} {c:#012X} {c:?} {:x} {:X}", &c, &&c);
    let f = Flags(10); println!("{f:b} {f:#b} {f:#010b} {f:o} {f:x} {f} [{f:>8b}] [{f:<8b}] [{f:*^8b}] [{f:+b}]");
    let w = 12; println!("[{f:w$b}] [{:1$o}] [{:.*x}]", f, 6, 3);
    println!("{:e} {:E} {:.3e} {:e}", Sci(1234.5), Sci(1500), Sci(2.0f32), Sci(0.00012));
    println!("{:x} {:#x} {:x}", Bytes(b"hello"), Bytes(b"abc"), Bytes(&[]));
    println!("{}", hex(255u8)); println!("{}", hex(-1i8)); println!("{}", hex(77u128)); println!("{}", hex(&c)); println!("{}", hex(usize::MAX)); println!("{}", hex(&mut 9i64));
    all(&42u8); all(&-7i32); all(&0u64); all(&i128::MIN); all(&u128::MAX); all(&NonZeroU8::new(200).unwrap()); all(&NonZero::new(-5i16).unwrap());
    println!("{:x} {:#b} {:X} {:o}", Wrapping(200u8), Saturating(5i8), Wrapping(-1i16), Saturating(8));
    println!("{} {}", dump(&[1u8, 171, 9]), dump(&[c, c]));
    println!("{:e} {:E} {:e} {:.0e} {:e}", 1e300, f64::MIN_POSITIVE, 1.5f32, 2.5, f64::NAN); let g = |b: u8| format!("{b:x}"); let v: Vec<&dyn Fn(u8) -> String> = vec![&g]; println!("{}", v[0](17));
    use std::fmt::Write; let mut s = String::new(); println!("{:?} {s:?}", write!(s, "a{:x}b", Bad)); write!(s, "{:x}{:#b}", c, f).unwrap(); println!("{s}");
    use std::io::Write as _; let mut o = std::io::BufWriter::new(std::io::stdout()); writeln!(o, "{c:x} {:#x}", c).unwrap(); let mut b = vec![]; write!(b, "{c:x}{f:b}").unwrap(); writeln!(o, "{b:?}").unwrap(); drop(o); eprintln!("{c:x}");
    println!("{}", format_args!("{c:x} {f:#b}")); assert_eq!(format!("{:x}", c), "ff8007", "{:x}", c);
    println!("{}", fmt::from_fn(|f| { LowerHex::fmt(&c, f)?; Binary::fmt(&3, f) }));
    panic!("{c:#x} {f:b}");
}
