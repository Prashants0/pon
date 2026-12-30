use std::sync::*; use std::panic::*; use std::cell::*; use std::rc::Rc; use std::collections::*; use std::fmt;
#[derive(PartialEq)] struct D(i32); impl Drop for D { fn drop(&mut self) { println!("  d{}", self.0) } }
impl fmt::Debug for D { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "D{}", self.0) } }
impl std::ops::Add for D { type Output = D; fn add(self, o: D) -> D { if o.0 > 5 { panic!("add") } D(self.0 + o.0) } }
struct S { a: D, b: D, c: i32 } enum En { A(D, i32), B { x: D, y: D } }
struct Bad(D); impl fmt::Debug for Bad { fn fmt(&self, _: &mut fmt::Formatter) -> fmt::Result { panic!("dbg") } }
fn die() -> i32 { panic!("die") } fn died() -> D { panic!("died") } fn o(n: i32) -> Option<D> { if n > 0 { Some(D(n)) } else { None } }
fn r(n: i32) -> Result<D, D> { if n > 0 { Ok(D(n)) } else { Err(D(n)) } } fn v(n: i32) -> Vec<D> { (0..n).map(D).collect() }
fn two(_: D, _: D, _: i32) {} fn z() -> i32 { std::hint::black_box(0) }
fn t(n: &str, f: impl FnOnce()) { println!("{n}"); let e = catch_unwind(AssertUnwindSafe(f)).is_err(); println!("  {e}"); }
fn main() {
    t("args", || two(D(1), D(2), die())); t("args2", || two(D(1), died(), 3)); t("lit", || { S { a: D(1), b: D(2), c: die() }; }); t("lit2", || { S { a: D(1), b: died(), c: 1 }; });
    t("enum", || { En::A(D(1), die()); }); t("enum2", || { En::B { x: D(1), y: died() }; }); t("arr", || { let _ = [D(1), D(2), died()]; }); t("tup", || { let _ = (D(1), die(), D(2)); });
    t("vecm", || { let _ = vec![D(1), D(2), died()]; }); t("vecn", || { let _ = vec![vec![D(1)], v(2), vec![died()]]; }); t("op", || { let _ = D(1) + D(9); }); t("op2", || { let _ = D(1) + D(2) + died(); });
    t("idx", || { let _ = &v(3)[7]; }); t("idx2", || { let _ = v(2)[die() as usize].0; }); t("sl", || { let _ = v(3)[2..9].len(); }); t("unw", || { r(0).unwrap(); }); t("unwe", || { r(1).unwrap_err(); });
    t("exp", || { r(0).expect("e"); }); t("expe", || { r(1).expect_err("e"); }); t("refunw", || { r(0).as_ref().unwrap(); }); t("okunw", || { r(0).ok().unwrap(); }); t("errunw", || { r(1).err().unwrap(); });
    t("ounw", || two(D(1), o(0).unwrap(), 2)); t("oexp", || { o(0).expect(&format!("x{}", D(3).0)); }); t("uoe", || { r(0).unwrap_or_else(|e| { let _k = D(5); panic!("{e:?}") }); }); t("map", || { o(1).map(|d| d.0 / z()); });
    t("andt", || { o(1).and_then(|_| -> Option<i32> { panic!("x") }); }); t("mor", || { o(1).map_or(D(7), |_| died()); }); t("uor", || { o(1).unwrap_or(died()); }); t("rmape", || { let _ = r(0).map_err(|e| e.0 / z()); });
    t("lunw", || { let x = r(0); x.unwrap(); }); t("asrt", || assert!(D(1) == D(2), "m {:?}", D(3)));
    t("aeq", || assert_eq!(D(1), D(2))); t("aeq2", || assert_eq!(D(1), D(2), "m{}", D(3).0)); t("ane", || assert_ne!(D(1), D(1))); t("aeqd", || assert_eq!(D(1), died())); t("pan", || panic!("{:?}", D(1)));
    t("mat", || match o(1) { Some(d) if d.0 / z() == 1 => {} _ => {} }); t("mat2", || match (D(1), D(2)) { (a, _) => { let _q = a; die(); } }); t("iflet", || { if let Some(_) = &o(1) { die(); } }); t("letel", || { let Some(_x) = o(0) else { let _y = D(4); panic!() }; });
    t("rc", || { let a = Rc::new(D(1)); let _b = a.clone(); Rc::try_unwrap(a).unwrap(); }); t("cell", || { let c = RefCell::new(D(1)); let _g = c.borrow(); *c.borrow_mut() = D(2); }); t("cellt", || { RefCell::new(D(1)).replace(died()); });
    t("asg", || { let mut a = D(1); a = died(); let _ = a.0; }); t("asg2", || { let mut a = v(2); a[1] = died(); }); t("asg3", || { let mut a = v(2); a[5] = D(9); }); t("push", || { let mut a = v(1); a.push(died()); }); t("ins", || { let mut a = v(1); a.insert(8, D(6)); });
    t("rem", || { v(2).remove(5); }); t("swr", || { v(2).swap_remove(5); }); t("spl", || { v(2).split_off(5); }); t("dra", || { v(2).drain(1..5).count(); }); t("hm", || { let mut m = HashMap::new(); m.insert(1, D(1)); m.insert(1, died()); }); t("hmi", || { let mut m = BTreeMap::new(); m.insert(1, D(1)); m[&5].0; });
    t("ent", || { let mut m = BTreeMap::new(); m.insert(1, D(1)); m.entry(2).or_insert_with(died); }); t("box", || { let _ = Box::new((D(1), died())); }); t("send", || { let (t, r) = std::sync::mpsc::channel(); drop(r); t.send(D(1)).unwrap(); }); t("trys", || { let (t, _r) = std::sync::mpsc::sync_channel(1); t.try_send(D(1)).unwrap(); t.try_send(D(2)).unwrap(); });
    t("oset", || { let c = OnceCell::new(); c.set(D(1)).unwrap(); c.set(D(2)).unwrap(); }); t("olset", || { let c = OnceLock::new(); c.set(D(1)).unwrap(); c.set(D(2)).unwrap(); }); t("goi", || { let c = OnceCell::new(); c.get_or_init(|| { let _a = D(1); died() }); }); t("sort", || { v(5).sort_by(|a, b| if a.0 == 3 { panic!("s") } else { b.0.cmp(&a.0) }); });
    t("ret", || { let mut a = v(4); a.retain(|d| d.0 / (2 - d.0) >= 0); }); t("coll", || { let _: Vec<D> = (0..4).map(|i| if i == 2 { died() } else { D(i) }).collect(); }); t("fold", || { v(3).into_iter().fold(D(10), |a, b| if b.0 == 1 { died() } else { a }); }); t("ret2", || { let f = || -> D { let _a = D(1); let b = D(2); if z() == 0 { died(); } b }; f(); });
    t("arrf", || { let _: [D; 3] = std::array::from_fn(|i| if i == 2 { died() } else { D(i as i32) }); }); t("tryi", || { let _: [D; 3] = v(2).try_into().unwrap(); }); t("arrm", || { [D(1), D(2)].map(|d| if d.0 == 2 { died() } else { d }); }); t("ext", || { let mut a = v(1); a.extend((5..8).map(|i| if i == 7 { died() } else { D(i) })); }); t("res", || { let mut a = v(1); let mut n = 0; a.resize_with(4, || { n += 1; if n == 3 { died() } else { D(20 + n) } }); });
    t("str", || { let _ = format!("{:?} {}", D(1), die()); }); t("prn", || println!("{:?} {}", D(1), die())); t("neg", || { let _ = D(1).0 % z(); }); t("cls", || { let d = D(1); let f = move || d.0 / z(); f(); }); t("chain", || { v(3).iter().map(|d| 1 / (d.0 - 1)).sum::<i32>(); }); t("while", || { let mut i = o(3); while let Some(d) = i.take() { i = o(d.0 - 1); if d.0 == 2 { die(); } } });
}
