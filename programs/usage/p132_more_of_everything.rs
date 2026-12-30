// Tuples of lists, lists from slices, texts cut at both ends, and other small functions.
// `?` on ControlFlow, products of what may be missing, several collections at once, and small functions of texts,
// slices, paths and commands.
use std::borrow::Cow;
use std::cell::{Cell, LazyCell};
use std::collections::{BTreeMap, HashSet, LinkedList, VecDeque};
use std::ffi::{OsStr, OsString};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

struct Noisy(&'static str);
impl Drop for Noisy { fn drop(&mut self) { println!("  drop {}", self.0); } }

struct Tree { value: i32, left: Option<Box<Tree>>, right: Option<Box<Tree>> }
impl Tree {
    fn walk<B>(&self, f: &mut impl FnMut(i32) -> ControlFlow<B>) -> ControlFlow<B> {
        if let Some(l) = &self.left { l.walk(f)?; }
        f(self.value)?;
        if let Some(r) = &self.right { r.walk(f)?; }
        ControlFlow::Continue(())
    }
}
fn leaf(value: i32) -> Option<Box<Tree>> { Some(Box::new(Tree { value, left: None, right: None })) }

fn step(n: i32) -> ControlFlow<String, i32> {
    if n > 3 { ControlFlow::Break(format!("{n} is too large")) } else { ControlFlow::Continue(n * 2) }
}
fn steps(n: i32) -> ControlFlow<String, u8> {
    let _keep = Noisy("keep");
    let a = step(n)? + 1;
    println!("  a = {a}");
    let b = step(a)?;
    ControlFlow::Continue(b as u8)
}
fn noisy(stop: bool) -> ControlFlow<Noisy, Noisy> { if stop { ControlFlow::Break(Noisy("break")) } else { ControlFlow::Continue(Noisy("continue")) } }
fn both(stop: bool) -> ControlFlow<Noisy> {
    let _x = Noisy("x");
    let y = noisy(stop)?;
    println!("  got {}", y.0);
    ControlFlow::Continue(())
}

fn main() {
    let tree = Tree { value: 4, left: leaf(1), right: Some(Box::new(Tree { value: 9, left: leaf(7), right: None })) };
    let mut seen = vec![];
    let r = tree.walk(&mut |x| { seen.push(x); if x > 5 { ControlFlow::Break(x) } else { ControlFlow::Continue(()) } });
    println!("{r:?} {seen:?}");
    println!("{:?} {:?}", tree.walk(&mut |_| ControlFlow::<()>::Continue(())), r.break_ok());
    for n in [0, 1, 2, 9] { println!("{n}: {:?}", steps(n)); }
    for stop in [false, true] { let r = both(stop); println!("  {}", r.is_break()); }
    let c = |n: i32| { let x = step(n)?; ControlFlow::Continue(x + 100) };
    println!("{:?} {:?} {:?}", c(1), c(5), step(2).continue_ok());

    let p = |s: &str| s.split(' ').map(|w| w.parse::<i64>()).product::<Result<i64, _>>();
    println!("{:?} {:?}", p("2 3 7"), p("2 x 7"));
    let v = [Some(2.5), Some(4.0)];
    println!("{:?} {:?}", v.into_iter().product::<Option<f64>>(), [Some(1), None].into_iter().product::<Option<i32>>());

    let (names, lengths): (Vec<_>, HashSet<usize>) = "a bcd ef".split(' ').map(|w| (w, w.len())).collect();
    println!("{names:?} {}", lengths.len());
    let r: Result<(Vec<i32>, String), std::num::ParseIntError> = ["1", "22"].iter().map(|w| w.parse::<i32>().map(|n| (n, w.chars().next().unwrap()))).collect();
    println!("{r:?}");
    let mut t = (vec![0], vec!['z'], String::from(">"));
    t.extend([(1, 'a', "x"), (2, 'b', "yy")]);
    println!("{t:?}");
    let (a, (b, c)): (Vec<_>, (Vec<_>, BTreeMap<_, _>)) = [(1, (2, ('k', 3))), (4, (5, ('j', 6)))].into_iter().unzip();
    println!("{a:?} {b:?} {c:?}");

    let mut o = Some(String::from("Hello"));
    let l: Option<&String> = Option::from(&o);
    println!("{:?}", l.map(|s| s.len()));
    let m: Option<&mut String> = Option::from(&mut o);
    if let Some(s) = m { s.push('!') }
    println!("{o:?}");
    let mut bytes = [1u8, 0, 2];
    let head: [u8; 2] = <[u8; 2]>::try_from(&mut bytes[0..2]).unwrap();
    let tail: &mut [u8; 2] = (&mut bytes[1..3]).try_into().unwrap();
    tail[0] = 9;
    println!("{head:?} {bytes:?} {}", <&mut [u8; 2]>::try_from(&mut bytes[..]).is_err());
    println!("{:?} {:?}", Vec::from(&mut bytes[..2]), Vec::from(&mut bytes));
    println!("{:?} {}", String::try_from(b"text".to_vec()), String::try_from(vec![0xff, 65]).unwrap_err().into_utf8_lossy());
    let mut n = 5;
    let r: Result<&mut i32, ()> = Ok(&mut n);
    println!("{:?} {:?}", r.map(|x| *x), usize::try_from('a'));
    let s: Rc<str> = Rc::from(Cow::Borrowed("shared"));
    let l: Rc<[u8]> = Rc::from(&mut bytes[..]);
    println!("{s} {l:?}");

    let mut on = false;
    on.toggle();
    println!("{on}");
    println!("{:?} {:?} {:?}", "bar:hello:foo".strip_circumfix("bar:", ":foo"), "foo".strip_circumfix("foo", "o"), "<a>".trim_prefix('<').trim_suffix('>'));
    println!("{} {}", "aab".trim_prefix("a"), "xyx".trim_suffix(char::is_uppercase));
    let v = [10, 50, 40, 30];
    println!("{:?} {:?} {:?} {:?}", v.strip_circumfix(&[10], &[30]), v.strip_circumfix(&[10, 50, 40], &[40, 30]), v.trim_prefix(&[10, 50]), v.trim_suffix(&[1]));
    println!("{:?} {}", str::from_utf8(&[240, 159, 146, 150]), str::from_utf8(&[0, 159]).is_err());
    let le = [0x34, 0xD8, 0x1E, 0xDD, 0x6d, 0x00];
    println!("{:?} {} {:?}", String::from_utf16le(&le), String::from_utf16le(&le[..5]).unwrap_err(), String::from_utf16le_lossy(&le[2..5]));
    println!("{:?} {:?}", String::from_utf16be(&[0, 65, 0x20, 0xAC]), String::from_utf16be_lossy(&[0, 65, 0xD8, 0]));

    let mut text = String::from("abcdef");
    { let mut d = text.drain(1..5); d.next(); d.next_back(); println!("{:?}", d.as_str()); }
    let mut list = vec!['a', 'b', 'c', 'd'];
    { let mut d = list.drain(..3); d.next(); println!("{:?}", d.as_slice()); }
    println!("{text} {list:?}");
    let mut nums = [1, 2, 3, 4];
    let mut it = nums.iter_mut();
    *it.next().unwrap() += 1;
    println!("{:?}", it.as_slice());
    it.into_slice()[0] = 70;
    println!("{nums:?}");
    let mut c = "aé日b".char_indices();
    print!("{}", c.offset());
    while c.next().is_some() { print!(" {}", c.offset()); }
    println!();
    println!("{:?}", Vec::from_fn(5, |i| i * i));
    let mut q: VecDeque<i32> = (1..=6).collect();
    q.rotate_left(2);
    q.retain_back(3);
    println!("{q:?} {} {}", q == &[6, 1, 2], q == &mut [1, 2]);
    let mut all: LinkedList<i32> = (1..=8).collect();
    let even: Vec<i32> = all.extract_if(|x| *x % 2 == 0).take(3).collect();
    println!("{even:?} {all:?}");
    let mut lazy = LazyCell::new(|| 92);
    print!("{:?} ", LazyCell::get(&lazy));
    let _ = *lazy;
    *LazyCell::get_mut(&mut lazy).unwrap() += 1;
    println!("{:?}", LazyCell::get(&lazy));
    let cells = Cell::new([1, 2, 3]);
    let parts: &[Cell<i32>; 3] = cells.as_array_of_cells();
    parts[1].set(20);
    println!("{:?} {:?}", cells.get(), Duration::from_nanos_u128(10_u128.pow(24) + 321));

    let path = Path::new("/usr/lib/x.so");
    println!("{} {}", path.file_name().unwrap().display(), OsStr::new("a b").display());
    println!("{:?} {:?} {}", path.trim_prefix("/usr"), path.trim_prefix("lib"), Path::new("").is_empty());
    println!("{:?}", <&str>::try_from(OsStr::new("foo")));
    let mut os = OsString::with_capacity(10);
    os.push("one");
    let mut buf = PathBuf::with_capacity(4);
    buf.push("dir");
    buf.as_mut_os_string().push("ectory");
    println!("{os:?} {buf:?}");
    os.clear();
    buf.clear();
    println!("{os:?} {}", buf.is_empty());
    let mut cmd = Command::new("ls");
    cmd.arg("-l").args(["a", "b"]).env("ZED", "1").env("ALPHA", "2").env_remove("TZ");
    println!("{:?} {}", cmd.get_args().collect::<Vec<_>>(), cmd.get_args().len());
    for (k, v) in cmd.get_envs() { println!("{k:?} {v:?}"); }
}
