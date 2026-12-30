// Values of any type, and errors, that are asked for what they are.
use std::any::{Any, TypeId, type_name, type_name_of_val};
use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::rc::Rc;
#[derive(Debug, Clone, PartialEq)] struct Pos(i32, i32);
#[derive(Debug)] enum MyErr { NotFound(String), Code(u32) }
impl fmt::Display for MyErr { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { match self { MyErr::NotFound(s) => write!(f, "{s} not found"), MyErr::Code(n) => write!(f, "code {n}") } } }
impl Error for MyErr {}
struct D(&'static str); impl Drop for D { fn drop(&mut self) { println!("drop {}", self.0) } }
fn describe(x: &dyn Any) -> String {
    if let Some(n) = x.downcast_ref::<i32>() { format!("i32 {n}") } else if let Some(s) = x.downcast_ref::<String>() { format!("String {s}") }
    else if let Some(s) = x.downcast_ref::<&str>() { format!("&str {s}") } else if x.is::<Pos>() { format!("Pos") } else { "?".to_string() }
}
struct World { all: HashMap<TypeId, Box<dyn Any>> }
impl World {
    fn insert<T: 'static>(&mut self, x: T) { self.all.insert(TypeId::of::<T>(), Box::new(x)); }
    fn get<T: 'static>(&self) -> Option<&T> { self.all.get(&TypeId::of::<T>()).and_then(|b| b.downcast_ref::<T>()) }
    fn get_mut<T: 'static>(&mut self) -> Option<&mut T> { self.all.get_mut(&TypeId::of::<T>())?.downcast_mut::<T>() }
}
trait Component: Any { fn name(&self) -> String; fn as_any(&self) -> &dyn Any; fn as_any_mut(&mut self) -> &mut dyn Any; }
impl Component for Pos { fn name(&self) -> String { type_name::<Self>().rsplit("::").next().unwrap().to_string() } fn as_any(&self) -> &dyn Any { self } fn as_any_mut(&mut self) -> &mut dyn Any { self } }
fn run(k: u32) -> Result<(), Box<dyn Error>> { match k { 0 => Ok(()), 1 => Err(Box::new(MyErr::NotFound("a".into()))), 2 => Err("plain".into()), 3 => { "x".parse::<i32>()?; Ok(()) } _ => Err(MyErr::Code(k).into()) } }
fn main() {
    for x in [&1i32 as &dyn Any, &"hi", &String::from("s"), &Pos(1, 2), &2u8] { println!("{}", describe(x)); }
    let mut w = World { all: HashMap::new() }; w.insert(5u8); w.insert(Pos(1, 1)); w.insert(String::from("t"));
    w.get_mut::<Pos>().unwrap().0 = 9; println!("{:?} {:?} {:?} {:?}", w.get::<Pos>(), w.get::<u8>(), w.get::<i8>(), w.get::<String>());
    let mut all: Vec<Box<dyn Component>> = vec![Box::new(Pos(3, 4))];
    for c in &mut all { println!("{}", c.name()); if let Some(p) = c.as_any_mut().downcast_mut::<Pos>() { p.1 += 1; } println!("{:?}", c.as_any().downcast_ref::<Pos>()); }
    for k in 0..5 { match run(k) { Ok(()) => println!("ok"), Err(e) => match e.downcast_ref::<MyErr>() { Some(m) => println!("mine {m:?}"), None => println!("other {e} {}", e.is::<std::num::ParseIntError>()) } } }
    match run(7).unwrap_err().downcast::<MyErr>() { Ok(m) => println!("{m}"), Err(e) => println!("no {e}") }
    match run(2).unwrap_err().downcast::<MyErr>() { Ok(m) => println!("{m}"), Err(e) => println!("no {e}") }
    let b: Box<dyn Any> = Box::new(D("a")); let b = b.downcast::<i32>().unwrap_err(); println!("{b:?}"); { let d = b.downcast::<D>().unwrap(); println!("got {}", d.0); } println!("after");
    let b: Box<dyn Any + Send> = Box::new(4i64); println!("{} {:?}", b.is::<i64>(), b.downcast_ref::<i32>());
    let r: Rc<dyn Any> = Rc::new(D("rc")); let r2 = r.clone(); let d = r.downcast::<D>().ok().unwrap(); println!("{} {}", d.0, Rc::strong_count(&d)); drop(d); println!("{}", r2.is::<D>()); drop(r2);
    println!("{} {}", TypeId::of::<Vec<i32>>() == TypeId::of::<Vec<u32>>(), 5i32.type_id() == TypeId::of::<i32>());
    println!("{} {} {}", type_name::<HashMap<String, Vec<Option<Pos>>>>(), type_name_of_val("a"), type_name_of_val(&[1u8, 2]));
    let e: Box<dyn Error + Send + Sync> = "text".into(); println!("{}", e.is::<MyErr>());
    let io = std::io::Error::new(std::io::ErrorKind::Other, MyErr::Code(8)); println!("{:?}", io.get_ref().and_then(|e| e.downcast_ref::<MyErr>()));
}
