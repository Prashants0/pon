// zb09: Box<str>::as_mut and Option<Box<str>>::as_deref_mut produce unsupported &mut str (not endless-types).
fn main() {
    let mut b: Box<str> = Box::from("hello");
    let r = b.as_mut();
    let mut o: Option<Box<str>> = Some(Box::from("world"));
    println!("{} {}", r.len(), o.as_deref_mut().unwrap().len());
}
