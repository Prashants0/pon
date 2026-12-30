// What came with other work and reads which variant a value is: mem::discriminant, OnceCell, LazyCell, addresses, Drain.
use std::cell::{Cell, LazyCell, OnceCell, RefCell};
use std::collections::HashSet;
use std::mem::{discriminant, forget, needs_drop};
use std::net::*;
use std::num::*;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
enum A { X(Box<i32>), Y, Z, W }
#[derive(Debug, Clone, PartialEq)]
enum B { P(String), Q(u8), R }
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(u8)]
enum C { A = 7, B = 200, D = 9 }
#[derive(Debug, Clone, PartialEq)]
enum D { In(C), Out, Up(bool), Down }
struct Loud(&'static str);
impl Drop for Loud { fn drop(&mut self) { println!("drop {}", self.0) } }

fn main() {
    let a = [A::X(Box::new(1)), A::Y, A::Z, A::W, A::X(Box::new(2))];
    for x in &a { print!("{} ", (0..5).map(|i| if discriminant(x) == discriminant(&a[i]) { '1' } else { '0' }).collect::<String>()); }
    println!("{:?}", a.iter().map(|x| format!("{:?}", discriminant(x))).collect::<Vec<_>>());
    let b = [B::P("a".into()), B::Q(3), B::R, B::P("b".into())];
    println!("{:?}", b.iter().map(discriminant).collect::<Vec<_>>());
    println!("{}", b.iter().map(discriminant).collect::<HashSet<_>>().len());
    let c = [C::A, C::B, C::D];
    println!("{:?}", c.iter().map(discriminant).collect::<Vec<_>>());
    let d = [D::In(C::A), D::Out, D::Up(true), D::Down, D::In(C::B), D::Up(false)];
    println!("{:?}", d.iter().map(discriminant).collect::<Vec<_>>());
    println!("{:?} {:?}", discriminant(&Some(C::A)), discriminant(&None::<C>));
    println!("{:?} {:?}", discriminant(&Some(true)), discriminant(&None::<Option<bool>>));
    println!("{:?} {:?}", discriminant(&Ok::<String, u8>("s".into())), discriminant(&Err::<String, u8>(1)));
    println!("{} {}", discriminant(&Some(true)) == discriminant(&Some(false)), discriminant(&Some(true)) == discriminant(&None));
    println!("{:?} {:?}", discriminant(&Some("x")), discriminant(&None::<Box<u8>>));
    println!("{} {} {}", needs_drop::<A>(), needs_drop::<C>(), needs_drop::<Option<Rc<u8>>>());
    forget(Some(Loud("no"))); drop(Some(Loud("yes")));

    let once: OnceCell<Box<i32>> = OnceCell::new();
    println!("{:?} {} {:?} {:?}", once.get(), once.get_or_init(|| Box::new(5)), once.set(Box::new(6)), once);
    let once: OnceCell<Option<bool>> = OnceCell::new();
    println!("{:?} {:?} {:?}", once.get(), once.get_or_init(|| None), once.get());
    let once: OnceCell<Loud> = OnceCell::from(Loud("once"));
    println!("{}", once.into_inner().is_some());
    let n = Cell::new(0);
    let lazy = LazyCell::new(|| { n.set(n.get() + 1); vec![Some(A::Y), None, Some(A::X(Box::new(9)))] });
    println!("{} {:?} {} {}", n.get(), *lazy, lazy.len(), n.get());
    let lazy: LazyCell<Option<Box<i32>>, _> = LazyCell::new(|| None::<Box<i32>>);
    println!("{:?} {:?}", *lazy, lazy);
    let lazy: LazyCell<bool, _> = LazyCell::new(|| true);
    println!("{:?} {:?}", *lazy, lazy);

    let ips: Vec<Option<IpAddr>> = vec!["1.2.3.4".parse().ok(), None, "::1".parse().ok(), "x".parse().ok()];
    println!("{ips:?}");
    let s: Vec<Result<SocketAddr, AddrParseError>> = ["1.2.3.4:80", "[::1]:9", "1:2", ""].iter().map(|s| s.parse()).collect();
    println!("{s:?}");
    println!("{:?}", s.iter().filter_map(|a| a.as_ref().ok()).map(|a| (a.is_ipv4(), a.port(), a.ip())).collect::<Vec<_>>());

    println!("{:?} {:?} {:?}", NonZeroU32::new(0), NonZeroU32::new(5), [NonZeroU8::new(0), NonZeroU8::new(255)]);
    println!("{:?} {:?} {:?}", "0".parse::<NonZeroU32>(), "12".parse::<NonZeroI8>(), "300".parse::<NonZeroU8>().map_err(|e| e.kind().clone()));
    println!("{:?}", ["", "x", "999", "-999", "1"].map(|s| s.parse::<i8>().map_err(|e| (e.kind().clone(), Some(e)))));
    let mut v: Vec<Option<A>> = a.iter().cloned().map(Some).chain([None, None]).collect();
    println!("{:?} {:?}", v.drain(1..4).collect::<Vec<_>>(), v.len());
    println!("{:?}", v.drain(..).rev().collect::<Vec<_>>());
}
