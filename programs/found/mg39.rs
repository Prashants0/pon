#![allow(warnings)]
#[derive(Debug)] struct D(u8); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
struct S { a: D, b: D } struct T(D, D); enum E { V(D, D), W }
#[derive(Debug)] struct Bd(D); impl Default for Bd { fn default() -> Bd { panic!("default") } }
trait M { fn go(&self, a: D, b: D); } impl M for D { fn go(&self, a: D, b: D) { println!("go") } }
impl D { fn with(self, o: D) {} fn num(self, o: i32) {} }
impl std::ops::Add for D { type Output = D; fn add(self, o: D) -> D { o } }
fn b() -> D { panic!("b") } fn bu() { panic!("bu") } fn bi() -> i32 { panic!("bi") } fn bi0() -> i32 { 0 } fn bi1() -> usize { 1 } fn z() -> i32 { 0 }
fn rb() -> Result<D, D> { panic!("rb") } fn rbu() -> Result<(), D> { panic!("rbu") } fn ob() -> Option<D> { panic!("ob") }
fn mk() -> S { panic!("mk") } fn id(d: D) -> D { d } fn two(a: D, b: D) { println!("two") } fn three(a: D, b: D, c: D) { println!("three") }
fn bad(a: D) { let _l = D(6); panic!("bad") } fn bad2(a: D, b: D) { let _l = D(6); panic!("bad2") }
fn run(n: &str, f: impl FnOnce()) { println!("-- {n}"); let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)); println!("{}", r.is_ok()) }
fn p_call(x: D) { let _a = D(1); let _r = two(x, b()); }
fn l_call() { let _z = D(0); let x = D(2); let _a = D(1); let _r = two(x, b()); }
fn t_call(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); two(w.0, b()) }; }
fn p_call3(x: D) { let _a = D(1); let _r = three(D(8), x, b()); }
fn l_call3() { let _z = D(0); let x = D(2); let _a = D(1); let _r = three(D(8), x, b()); }
fn t_call3(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); three(D(8), w.0, b()) }; }
fn p_callfirst(x: D) { let _a = D(1); let _r = two(b(), x); }
fn l_callfirst() { let _z = D(0); let x = D(2); let _a = D(1); let _r = two(b(), x); }
fn t_callfirst(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); two(b(), w.0) }; }
fn p_meth(x: D) { let _a = D(1); let _r = x.with(b()); }
fn l_meth() { let _z = D(0); let x = D(2); let _a = D(1); let _r = x.with(b()); }
fn t_meth(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); () }; }
fn p_methi(x: D) { let _a = D(1); let _r = x.num(bi()); }
fn l_methi() { let _z = D(0); let x = D(2); let _a = D(1); let _r = x.num(bi()); }
fn t_methi(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); () }; }
fn p_tuple(x: D) { let _a = D(1); let _r = { let _t = (x, b()); }; }
fn l_tuple() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = (x, b()); }; }
fn t_tuple(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = (w.0, b()); } }; }
fn p_arr(x: D) { let _a = D(1); let _r = { let _t = [x, b()]; }; }
fn l_arr() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = [x, b()]; }; }
fn t_arr(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = [w.0, b()]; } }; }
fn p_arr3(x: D) { let _a = D(1); let _r = { let _t = [D(8), x, b()]; }; }
fn l_arr3() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = [D(8), x, b()]; }; }
fn t_arr3(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = [D(8), w.0, b()]; } }; }
fn p_st(x: D) { let _a = D(1); let _r = { let _t = S { a: x, b: b() }; }; }
fn l_st() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = S { a: x, b: b() }; }; }
fn t_st(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); () }; }
fn p_str2(x: D) { let _a = D(1); let _r = { let _t = S { b: x, a: b() }; }; }
fn l_str2() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = S { b: x, a: b() }; }; }
fn t_str2(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = S { b: w.0, a: b() }; } }; }
fn p_tst(x: D) { let _a = D(1); let _r = { let _t = T(x, b()); }; }
fn l_tst() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = T(x, b()); }; }
fn t_tst(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = T(w.0, b()); } }; }
fn p_en(x: D) { let _a = D(1); let _r = { let _t = E::V(x, b()); }; }
fn l_en() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = E::V(x, b()); }; }
fn t_en(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = E::V(w.0, b()); } }; }
fn p_vec(x: D) { let _a = D(1); let _r = { let _t = vec![x, b()]; }; }
fn l_vec() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = vec![x, b()]; }; }
fn t_vec(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = vec![w.0, b()]; } }; }
fn p_vec3(x: D) { let _a = D(1); let _r = { let _t = vec![D(8), x, b()]; }; }
fn l_vec3() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = vec![D(8), x, b()]; }; }
fn t_vec3(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = vec![D(8), w.0, b()]; } }; }
fn p_add(x: D) { let _a = D(1); let _r = { let _t = x + b(); }; }
fn l_add() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = x + b(); }; }
fn t_add(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = w.0 + b(); } }; }
fn p_clo(x: D) { let _a = D(1); let _r = { let c = |p: D, q: D| (); c(x, b()) }; }
fn l_clo() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let c = |p: D, q: D| (); c(x, b()) }; }
fn t_clo(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let c = |p: D, q: D| (); c(w.0, b()) } }; }
fn p_push(x: D) { let _a = D(1); let _r = { let mut v = vec![D(7)]; v.push({ let _y = x; b() }) }; }
fn l_push() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let mut v = vec![D(7)]; v.push({ let _y = x; b() }) }; }
fn t_push(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let mut v = vec![D(7)]; v.push({ let _y = w.0; b() }) } }; }
fn p_some(x: D) { let _a = D(1); let _r = { let _t = (Some(x), b()); }; }
fn l_some() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = (Some(x), b()); }; }
fn t_some(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = (Some(w.0), b()); } }; }
fn p_box(x: D) { let _a = D(1); let _r = { let _t = (Box::new(x), b()); }; }
fn l_box() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = (Box::new(x), b()); }; }
fn t_box(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = (Box::new(w.0), b()); } }; }
fn p_nest(x: D) { let _a = D(1); let _r = two(id(x), b()); }
fn l_nest() { let _z = D(0); let x = D(2); let _a = D(1); let _r = two(id(x), b()); }
fn t_nest(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); two(id(w.0), b()) }; }
fn p_nest2(x: D) { let _a = D(1); let _r = two(x, id(b())); }
fn l_nest2() { let _z = D(0); let x = D(2); let _a = D(1); let _r = two(x, id(b())); }
fn t_nest2(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); two(w.0, id(b())) }; }
fn p_blk(x: D) { let _a = D(1); let _r = two({ let y = x; y }, b()); }
fn l_blk() { let _z = D(0); let x = D(2); let _a = D(1); let _r = two({ let y = x; y }, b()); }
fn t_blk(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); two({ let y = w.0; y }, b()) }; }
fn p_ret(x: D) { let _a = D(1); let _r = { let c = move || -> (D, D) { (x, b()) }; c(); }; }
fn l_ret() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let c = move || -> (D, D) { (x, b()) }; c(); }; }
fn t_ret(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); () }; }
fn p_stat(x: D) { let _a = D(1); let _r = bad(x); }
fn l_stat() { let _z = D(0); let x = D(2); let _a = D(1); let _r = bad(x); }
fn t_stat(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); bad(w.0) }; }
fn p_statr(x: D) { let _a = D(1); let _r = bad2(D(8), x); }
fn l_statr() { let _z = D(0); let x = D(2); let _a = D(1); let _r = bad2(D(8), x); }
fn t_statr(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); bad2(D(8), w.0) }; }
fn p_assign(x: D) { let _a = D(1); let _r = { let mut t = (D(7), D(8)); t = (x, b()); }; }
fn l_assign() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let mut t = (D(7), D(8)); t = (x, b()); }; }
fn t_assign(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let mut t = (D(7), D(8)); t = (w.0, b()); } }; }
fn p_assign2(x: D) { let _a = D(1); let _r = { let mut t = D(7); t = { let _u = x; b() }; }; }
fn l_assign2() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let mut t = D(7); t = { let _u = x; b() }; }; }
fn t_assign2(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let mut t = D(7); t = { let _u = w.0; b() }; } }; }
fn p_mat(x: D) { let _a = D(1); let _r = { let _t = match bi0() { 0 => (x, b()), _ => (x, D(5)) }; }; }
fn l_mat() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = match bi0() { 0 => (x, b()), _ => (x, D(5)) }; }; }
fn t_mat(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = match bi0() { 0 => (w.0, b()), _ => (w.0, D(5)) }; } }; }
fn p_iff(x: D) { let _a = D(1); let _r = { let _t = if bi0() == 0 { (x, b()) } else { (x, D(5)) }; }; }
fn l_iff() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = if bi0() == 0 { (x, b()) } else { (x, D(5)) }; }; }
fn t_iff(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = if bi0() == 0 { (w.0, b()) } else { (w.0, D(5)) }; } }; }
fn p_insert(x: D) { let _a = D(1); let _r = { let mut m = std::collections::BTreeMap::new(); m.insert(1, x); m.insert({ bi() }, D(8)); }; }
fn l_insert() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let mut m = std::collections::BTreeMap::new(); m.insert(1, x); m.insert({ bi() }, D(8)); }; }
fn t_insert(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let mut m = std::collections::BTreeMap::new(); m.insert(1, w.0); m.insert({ bi() }, D(8)); } }; }
fn p_insert2(x: D) { let _a = D(1); let _r = { let mut m = std::collections::VecDeque::new(); m.push_back(x); m.insert(9, D(8)); }; }
fn l_insert2() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let mut m = std::collections::VecDeque::new(); m.push_back(x); m.insert(9, D(8)); }; }
fn t_insert2(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let mut m = std::collections::VecDeque::new(); m.push_back(w.0); m.insert(9, D(8)); } }; }
fn p_vins(x: D) { let _a = D(1); let _r = { let mut m = vec![D(7)]; m.insert(9, x); }; }
fn l_vins() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let mut m = vec![D(7)]; m.insert(9, x); }; }
fn t_vins(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let mut m = vec![D(7)]; m.insert(9, w.0); } }; }
fn p_repl(x: D) { let _a = D(1); let _r = { let mut m = vec![D(7)]; let o = std::mem::replace(&mut m[bi() as usize], x); }; }
fn l_repl() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let mut m = vec![D(7)]; let o = std::mem::replace(&mut m[bi() as usize], x); }; }
fn t_repl(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let mut m = vec![D(7)]; let o = std::mem::replace(&mut m[bi() as usize], w.0); } }; }
fn p_rc(x: D) { let _a = D(1); let _r = { let _t = (std::rc::Rc::new(x), b()); }; }
fn l_rc() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = (std::rc::Rc::new(x), b()); }; }
fn t_rc(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = (std::rc::Rc::new(w.0), b()); } }; }
fn p_cell(x: D) { let _a = D(1); let _r = { let c = std::cell::RefCell::new(D(7)); let g = c.borrow(); c.replace(x); }; }
fn l_cell() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let c = std::cell::RefCell::new(D(7)); let g = c.borrow(); c.replace(x); }; }
fn t_cell(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let c = std::cell::RefCell::new(D(7)); let g = c.borrow(); c.replace(w.0); } }; }
fn p_dynm(x: D) { let _a = D(1); let _r = { let t: Box<dyn Fn(D, D)> = Box::new(|_, _| ()); t(x, b()) }; }
fn l_dynm() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let t: Box<dyn Fn(D, D)> = Box::new(|_, _| ()); t(x, b()) }; }
fn t_dynm(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let t: Box<dyn Fn(D, D)> = Box::new(|_, _| ()); t(w.0, b()) } }; }
fn p_dynr(x: D) { let _a = D(1); let _r = { let t: Box<dyn M> = Box::new(D(7)); t.go(x, b()) }; }
fn l_dynr() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let t: Box<dyn M> = Box::new(D(7)); t.go(x, b()) }; }
fn t_dynr(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let t: Box<dyn M> = Box::new(D(7)); t.go(w.0, b()) } }; }
fn p_fnp(x: D) { let _a = D(1); let _r = { let t: fn(D, D) = two; t(x, b()) }; }
fn l_fnp() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let t: fn(D, D) = two; t(x, b()) }; }
fn t_fnp(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let t: fn(D, D) = two; t(w.0, b()) } }; }
fn p_iter(x: D) { let _a = D(1); let _r = { let _: Vec<D> = std::iter::once(x).chain(std::iter::once_with(|| b())).collect(); }; }
fn l_iter() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _: Vec<D> = std::iter::once(x).chain(std::iter::once_with(|| b())).collect(); }; }
fn t_iter(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _: Vec<D> = std::iter::once(w.0).chain(std::iter::once_with(|| b())).collect(); } }; }
fn p_spread(x: D) { let _a = D(1); let _r = { let _t = S { a: x, ..mk() }; }; }
fn l_spread() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = S { a: x, ..mk() }; }; }
fn t_spread(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); () }; }
fn p_while1(x: D) { let _a = D(1); let _r = { let mut o = Some(x); while let Some(y) = o.take() { two(y, b()) } }; }
fn l_while1() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let mut o = Some(x); while let Some(y) = o.take() { two(y, b()) } }; }
fn t_while1(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let mut o = Some(w.0); while let Some(y) = o.take() { two(y, b()) } } }; }
fn p_idx(x: D) { let _a = D(1); let _r = { let a = [1]; let _t = (x, a[bi1()]); }; }
fn l_idx() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let a = [1]; let _t = (x, a[bi1()]); }; }
fn t_idx(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let a = [1]; let _t = (w.0, a[bi1()]); } }; }
fn p_div(x: D) { let _a = D(1); let _r = { let _t = (x, 1 / z()); }; }
fn l_div() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = (x, 1 / z()); }; }
fn t_div(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = (w.0, 1 / z()); } }; }
fn p_ovf(x: D) { let _a = D(1); let _r = { let _t = (x, i32::MAX + bi0() + 1); }; }
fn l_ovf() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = (x, i32::MAX + bi0() + 1); }; }
fn t_ovf(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = (w.0, i32::MAX + bi0() + 1); } }; }
fn p_pan(x: D) { let _a = D(1); let _r = { let _t = (x, panic!("p")); }; }
fn l_pan() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = (x, panic!("p")); }; }
fn t_pan(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = (w.0, panic!("p")); } }; }
fn p_unw(x: D) { let _a = D(1); let _r = { let _t = (x, None::<D>.unwrap()); }; }
fn l_unw() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = (x, None::<D>.unwrap()); }; }
fn t_unw(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = (w.0, None::<D>.unwrap()); } }; }
fn p_asst(x: D) { let _a = D(1); let _r = { let _t = (x, assert!(bi0() == 1)); }; }
fn l_asst() { let _z = D(0); let x = D(2); let _a = D(1); let _r = { let _t = (x, assert!(bi0() == 1)); }; }
fn t_asst(w: (D, D)) { let _a = D(1); let _r = { let _i = D(4); { let _t = (w.0, assert!(bi0() == 1)); } }; }
fn p_unwrap(r: Result<(), D>) { let _a = D(1); let _r = { r.unwrap(); }; }
fn l_unwrap() { let _z = D(0); let r: Result<(), D> = Err(D(2)); let _a = D(1); let _r = { r.unwrap(); }; }
fn f_unwrap(w: (D, Result<(), D>)) { let _a = D(1); let _r = { w.1.unwrap(); }; }
fn p_expect(r: Result<(), D>) { let _a = D(1); let _r = { r.expect("e"); }; }
fn l_expect() { let _z = D(0); let r: Result<(), D> = Err(D(2)); let _a = D(1); let _r = { r.expect("e"); }; }
fn f_expect(w: (D, Result<(), D>)) { let _a = D(1); let _r = { w.1.expect("e"); }; }
fn p_uod(r2: Result<Bd, D>) { let _a = D(1); let _r = { { let _t: Bd = r2.unwrap_or_default(); } }; }
fn l_uod() { let _z = D(0); let r2: Result<Bd, D> = Err(D(2)); let _a = D(1); let _r = { { let _t: Bd = r2.unwrap_or_default(); } }; }
fn f_uod(w: (D, Result<Bd, D>)) { let _a = D(1); let _r = { { let _t: Bd = w.1.unwrap_or_default(); } }; }
fn p_uo(rk: Result<D, D>) { let _a = D(1); let _r = { { let _t = rk.unwrap_or(b()); } }; }
fn l_uo() { let _z = D(0); let rk: Result<D, D> = Ok(D(2)); let _a = D(1); let _r = { { let _t = rk.unwrap_or(b()); } }; }
fn f_uo(w: (D, Result<D, D>)) { let _a = D(1); let _r = { { let _t = w.1.unwrap_or(b()); } }; }
fn p_uoe(r: Result<(), D>) { let _a = D(1); let _r = { { let _t = r.unwrap_or_else(|_e| bu()); } }; }
fn l_uoe() { let _z = D(0); let r: Result<(), D> = Err(D(2)); let _a = D(1); let _r = { { let _t = r.unwrap_or_else(|_e| bu()); } }; }
fn f_uoe(w: (D, Result<(), D>)) { let _a = D(1); let _r = { { let _t = w.1.unwrap_or_else(|_e| bu()); } }; }
fn p_uoe2(r: Result<(), D>) { let _a = D(1); let _r = { { let _t = r.unwrap_or_else(|_| bu()); } }; }
fn l_uoe2() { let _z = D(0); let r: Result<(), D> = Err(D(2)); let _a = D(1); let _r = { { let _t = r.unwrap_or_else(|_| bu()); } }; }
fn f_uoe2(w: (D, Result<(), D>)) { let _a = D(1); let _r = { { let _t = w.1.unwrap_or_else(|_| bu()); } }; }
fn p_maperr(r: Result<(), D>) { let _a = D(1); let _r = { { let _t = r.map_err(|_e| b()); } }; }
fn l_maperr() { let _z = D(0); let r: Result<(), D> = Err(D(2)); let _a = D(1); let _r = { { let _t = r.map_err(|_e| b()); } }; }
fn f_maperr(w: (D, Result<(), D>)) { let _a = D(1); let _r = { { let _t = w.1.map_err(|_e| b()); } }; }
fn p_map(rk: Result<D, D>) { let _a = D(1); let _r = { { let _t = rk.map(|_e| b()); } }; }
fn l_map() { let _z = D(0); let rk: Result<D, D> = Ok(D(2)); let _a = D(1); let _r = { { let _t = rk.map(|_e| b()); } }; }
fn f_map(w: (D, Result<D, D>)) { let _a = D(1); let _r = { { let _t = w.1.map(|_e| b()); } }; }
fn p_andthen(rk: Result<D, D>) { let _a = D(1); let _r = { { let _t = rk.and_then(|_e| -> Result<D, D> { b(); Err(D(9)) }); } }; }
fn l_andthen() { let _z = D(0); let rk: Result<D, D> = Ok(D(2)); let _a = D(1); let _r = { { let _t = rk.and_then(|_e| -> Result<D, D> { b(); Err(D(9)) }); } }; }
fn f_andthen(w: (D, Result<D, D>)) { let _a = D(1); let _r = { { let _t = w.1.and_then(|_e| -> Result<D, D> { b(); Err(D(9)) }); } }; }
fn p_and(rk: Result<D, D>) { let _a = D(1); let _r = { { let _t = rk.and(rb()); } }; }
fn l_and() { let _z = D(0); let rk: Result<D, D> = Ok(D(2)); let _a = D(1); let _r = { { let _t = rk.and(rb()); } }; }
fn f_and(w: (D, Result<D, D>)) { let _a = D(1); let _r = { { let _t = w.1.and(rb()); } }; }
fn p_or(r: Result<(), D>) { let _a = D(1); let _r = { { let _t = r.or(rbu()); } }; }
fn l_or() { let _z = D(0); let r: Result<(), D> = Err(D(2)); let _a = D(1); let _r = { { let _t = r.or(rbu()); } }; }
fn f_or(w: (D, Result<(), D>)) { let _a = D(1); let _r = { { let _t = w.1.or(rbu()); } }; }
fn p_orelse(r: Result<(), D>) { let _a = D(1); let _r = { { let _t = r.or_else(|_| rbu()); } }; }
fn l_orelse() { let _z = D(0); let r: Result<(), D> = Err(D(2)); let _a = D(1); let _r = { { let _t = r.or_else(|_| rbu()); } }; }
fn f_orelse(w: (D, Result<(), D>)) { let _a = D(1); let _r = { { let _t = w.1.or_else(|_| rbu()); } }; }
fn p_okor(o: Option<D>) { let _a = D(1); let _r = { { let _t = o.ok_or(b()); } }; }
fn l_okor() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let _t = o.ok_or(b()); } }; }
fn f_okor(w: (D, Option<D>)) { let _a = D(1); let _r = { { let _t = w.1.ok_or(b()); } }; }
fn p_okorelse(on: Option<D>) { let _a = D(1); let _r = { { let _t = on.ok_or_else(|| b()); } }; }
fn l_okorelse() { let _z = D(0); let on: Option<D> = None; let _a = D(1); let _r = { { let _t = on.ok_or_else(|| b()); } }; }
fn f_okorelse(w: (D, Option<D>)) { let _a = D(1); let _r = { { let _t = w.1.ok_or_else(|| b()); } }; }
fn p_oexpect(on: Option<D>, o: Option<D>) { let _a = D(1); let _r = { { let _t = (o, on.expect("n")); } }; }
fn l_oexpect() { let _z = D(0); let on: Option<D> = None; let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let _t = (o, on.expect("n")); } }; }
fn p_oxor(o: Option<D>) { let _a = D(1); let _r = { { let _t = o.xor(ob()); } }; }
fn l_oxor() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let _t = o.xor(ob()); } }; }
fn f_oxor(w: (D, Option<D>)) { let _a = D(1); let _r = { { let _t = w.1.xor(ob()); } }; }
fn p_oor(o: Option<D>) { let _a = D(1); let _r = { { let _t = o.or(ob()); } }; }
fn l_oor() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let _t = o.or(ob()); } }; }
fn f_oor(w: (D, Option<D>)) { let _a = D(1); let _r = { { let _t = w.1.or(ob()); } }; }
fn p_oand(o: Option<D>) { let _a = D(1); let _r = { { let _t = o.and(ob()); } }; }
fn l_oand() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let _t = o.and(ob()); } }; }
fn f_oand(w: (D, Option<D>)) { let _a = D(1); let _r = { { let _t = w.1.and(ob()); } }; }
fn p_ozip(o: Option<D>) { let _a = D(1); let _r = { { let _t = o.zip(ob()); } }; }
fn l_ozip() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let _t = o.zip(ob()); } }; }
fn f_ozip(w: (D, Option<D>)) { let _a = D(1); let _r = { { let _t = w.1.zip(ob()); } }; }
fn p_omap(o: Option<D>) { let _a = D(1); let _r = { { let _t = o.map(|_x| b()); } }; }
fn l_omap() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let _t = o.map(|_x| b()); } }; }
fn f_omap(w: (D, Option<D>)) { let _a = D(1); let _r = { { let _t = w.1.map(|_x| b()); } }; }
fn p_omapor(o: Option<D>) { let _a = D(1); let _r = { { let _t = o.map_or(1, |_x| bi()); } }; }
fn l_omapor() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let _t = o.map_or(1, |_x| bi()); } }; }
fn f_omapor(w: (D, Option<D>)) { let _a = D(1); let _r = { { let _t = w.1.map_or(1, |_x| bi()); } }; }
fn p_omapor2(o: Option<D>) { let _a = D(1); let _r = { { let _t = o.map_or(bi(), |_x| 1); } }; }
fn l_omapor2() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let _t = o.map_or(bi(), |_x| 1); } }; }
fn f_omapor2(w: (D, Option<D>)) { let _a = D(1); let _r = { { let _t = w.1.map_or(bi(), |_x| 1); } }; }
fn p_ofilter(o: Option<D>) { let _a = D(1); let _r = { { let _t = o.filter(|_x| { b(); true }); } }; }
fn l_ofilter() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let _t = o.filter(|_x| { b(); true }); } }; }
fn f_ofilter(w: (D, Option<D>)) { let _a = D(1); let _r = { { let _t = w.1.filter(|_x| { b(); true }); } }; }
fn p_orepl(o: Option<D>) { let _a = D(1); let _r = { { let mut o = o; let _t = o.replace(b()); } }; }
fn l_orepl() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let mut o = o; let _t = o.replace(b()); } }; }
fn f_orepl(w: (D, Option<D>)) { let _a = D(1); let _r = { () }; }
fn p_oins(o: Option<D>) { let _a = D(1); let _r = { { let mut o = o; let _t = o.insert(b()); } }; }
fn l_oins() { let _z = D(0); let o: Option<D> = Some(D(2)); let _a = D(1); let _r = { { let mut o = o; let _t = o.insert(b()); } }; }
fn f_oins(w: (D, Option<D>)) { let _a = D(1); let _r = { () }; }
fn p_ogoi(on: Option<D>) { let _a = D(1); let _r = { { let mut o = on; let _t = o.get_or_insert_with(|| b()); } }; }
fn l_ogoi() { let _z = D(0); let on: Option<D> = None; let _a = D(1); let _r = { { let mut o = on; let _t = o.get_or_insert_with(|| b()); } }; }
fn f_ogoi(w: (D, Option<D>)) { let _a = D(1); let _r = { () }; }
fn p_uerr(rk: Result<D, D>) { let _a = D(1); let _r = { { let _t = rk.unwrap_err(); } }; }
fn l_uerr() { let _z = D(0); let rk: Result<D, D> = Ok(D(2)); let _a = D(1); let _r = { { let _t = rk.unwrap_err(); } }; }
fn f_uerr(w: (D, Result<D, D>)) { let _a = D(1); let _r = { { let _t = w.1.unwrap_err(); } }; }
fn p_eerr(rk: Result<D, D>) { let _a = D(1); let _r = { { let _t = rk.expect_err("m"); } }; }
fn l_eerr() { let _z = D(0); let rk: Result<D, D> = Ok(D(2)); let _a = D(1); let _r = { { let _t = rk.expect_err("m"); } }; }
fn f_eerr(w: (D, Result<D, D>)) { let _a = D(1); let _r = { { let _t = w.1.expect_err("m"); } }; }
fn p_try1(rk: Result<D, D>) { let _a = D(1); let _r = { { let c = move || -> Result<(D, ()), D> { let q = rk?; Ok((q, bu())) }; let _ = c(); } }; }
fn l_try1() { let _z = D(0); let rk: Result<D, D> = Ok(D(2)); let _a = D(1); let _r = { { let c = move || -> Result<(D, ()), D> { let q = rk?; Ok((q, bu())) }; let _ = c(); } }; }
fn f_try1(w: (D, Result<D, D>)) { let _a = D(1); let _r = { { let c = move || -> Result<(D, ()), D> { let q = w.1?; Ok((q, bu())) }; let _ = c(); } }; }
fn p_tryt(rk: Result<D, D>) { let _a = D(1); let _r = { { let c = move || -> Result<(D, D), D> { Ok((rk?, b())) }; let _ = c(); } }; }
fn l_tryt() { let _z = D(0); let rk: Result<D, D> = Ok(D(2)); let _a = D(1); let _r = { { let c = move || -> Result<(D, D), D> { Ok((rk?, b())) }; let _ = c(); } }; }
fn f_tryt(w: (D, Result<D, D>)) { let _a = D(1); let _r = { { let c = move || -> Result<(D, D), D> { Ok((w.1?, b())) }; let _ = c(); } }; }
fn p_mtch(r: Result<(), D>) { let _a = D(1); let _r = { match r { Err(e) => two(e, b()), _ => () } }; }
fn l_mtch() { let _z = D(0); let r: Result<(), D> = Err(D(2)); let _a = D(1); let _r = { match r { Err(e) => two(e, b()), _ => () } }; }
fn f_mtch(w: (D, Result<(), D>)) { let _a = D(1); let _r = { match w.1 { Err(e) => two(e, b()), _ => () } }; }
fn p_iflet(r: Result<(), D>) { let _a = D(1); let _r = { if let Err(e) = r { two(e, b()) } }; }
fn l_iflet() { let _z = D(0); let r: Result<(), D> = Err(D(2)); let _a = D(1); let _r = { if let Err(e) = r { two(e, b()) } }; }
fn f_iflet(w: (D, Result<(), D>)) { let _a = D(1); let _r = { if let Err(e) = w.1 { two(e, b()) } }; }
fn p_unwt(rk: Result<D, D>) { let _a = D(1); let _r = { { let _t = (rk.unwrap(), b()); } }; }
fn l_unwt() { let _z = D(0); let rk: Result<D, D> = Ok(D(2)); let _a = D(1); let _r = { { let _t = (rk.unwrap(), b()); } }; }
fn f_unwt(w: (D, Result<D, D>)) { let _a = D(1); let _r = { { let _t = (w.1.unwrap(), b()); } }; }
fn p_oku(r: Result<(), D>) { let _a = D(1); let _r = { { let _t = r.ok().unwrap(); } }; }
fn l_oku() { let _z = D(0); let r: Result<(), D> = Err(D(2)); let _a = D(1); let _r = { { let _t = r.ok().unwrap(); } }; }
fn f_oku(w: (D, Result<(), D>)) { let _a = D(1); let _r = { { let _t = w.1.ok().unwrap(); } }; }
fn p_erru(rk: Result<D, D>) { let _a = D(1); let _r = { { let _t = rk.err().unwrap(); } }; }
fn l_erru() { let _z = D(0); let rk: Result<D, D> = Ok(D(2)); let _a = D(1); let _r = { { let _t = rk.err().unwrap(); } }; }
fn f_erru(w: (D, Result<D, D>)) { let _a = D(1); let _r = { { let _t = w.1.err().unwrap(); } }; }
fn main() { run("p_call", || p_call(D(2))); run("l_call", || l_call()); run("t_call", || t_call((D(2), D(3)))); run("p_call3", || p_call3(D(2))); run("l_call3", || l_call3()); run("t_call3", || t_call3((D(2), D(3)))); run("p_callfirst", || p_callfirst(D(2))); run("l_callfirst", || l_callfirst()); run("t_callfirst", || t_callfirst((D(2), D(3)))); run("p_meth", || p_meth(D(2))); run("l_meth", || l_meth()); run("t_meth", || t_meth((D(2), D(3)))); run("p_methi", || p_methi(D(2))); run("l_methi", || l_methi()); run("t_methi", || t_methi((D(2), D(3)))); run("p_tuple", || p_tuple(D(2))); run("l_tuple", || l_tuple()); run("t_tuple", || t_tuple((D(2), D(3)))); run("p_arr", || p_arr(D(2))); run("l_arr", || l_arr()); run("t_arr", || t_arr((D(2), D(3)))); run("p_arr3", || p_arr3(D(2))); run("l_arr3", || l_arr3()); run("t_arr3", || t_arr3((D(2), D(3)))); run("p_st", || p_st(D(2))); run("l_st", || l_st()); run("t_st", || t_st((D(2), D(3)))); run("p_str2", || p_str2(D(2))); run("l_str2", || l_str2()); run("t_str2", || t_str2((D(2), D(3)))); run("p_tst", || p_tst(D(2))); run("l_tst", || l_tst()); run("t_tst", || t_tst((D(2), D(3)))); run("p_en", || p_en(D(2))); run("l_en", || l_en()); run("t_en", || t_en((D(2), D(3)))); run("p_vec", || p_vec(D(2))); run("l_vec", || l_vec()); run("t_vec", || t_vec((D(2), D(3)))); run("p_vec3", || p_vec3(D(2))); run("l_vec3", || l_vec3()); run("t_vec3", || t_vec3((D(2), D(3)))); run("p_add", || p_add(D(2))); run("l_add", || l_add()); run("t_add", || t_add((D(2), D(3)))); run("p_clo", || p_clo(D(2))); run("l_clo", || l_clo()); run("t_clo", || t_clo((D(2), D(3)))); run("p_push", || p_push(D(2))); run("l_push", || l_push()); run("t_push", || t_push((D(2), D(3)))); run("p_some", || p_some(D(2))); run("l_some", || l_some()); run("t_some", || t_some((D(2), D(3)))); run("p_box", || p_box(D(2))); run("l_box", || l_box()); run("t_box", || t_box((D(2), D(3)))); run("p_nest", || p_nest(D(2))); run("l_nest", || l_nest()); run("t_nest", || t_nest((D(2), D(3)))); run("p_nest2", || p_nest2(D(2))); run("l_nest2", || l_nest2()); run("t_nest2", || t_nest2((D(2), D(3)))); run("p_blk", || p_blk(D(2))); run("l_blk", || l_blk()); run("t_blk", || t_blk((D(2), D(3)))); run("p_ret", || p_ret(D(2))); run("l_ret", || l_ret()); run("t_ret", || t_ret((D(2), D(3)))); run("p_stat", || p_stat(D(2))); run("l_stat", || l_stat()); run("t_stat", || t_stat((D(2), D(3)))); run("p_statr", || p_statr(D(2))); run("l_statr", || l_statr()); run("t_statr", || t_statr((D(2), D(3)))); run("p_assign", || p_assign(D(2))); run("l_assign", || l_assign()); run("t_assign", || t_assign((D(2), D(3)))); run("p_assign2", || p_assign2(D(2))); run("l_assign2", || l_assign2()); run("t_assign2", || t_assign2((D(2), D(3)))); run("p_mat", || p_mat(D(2))); run("l_mat", || l_mat()); run("t_mat", || t_mat((D(2), D(3)))); run("p_iff", || p_iff(D(2))); run("l_iff", || l_iff()); run("t_iff", || t_iff((D(2), D(3)))); run("p_insert", || p_insert(D(2))); run("l_insert", || l_insert()); run("t_insert", || t_insert((D(2), D(3)))); run("p_insert2", || p_insert2(D(2))); run("l_insert2", || l_insert2()); run("t_insert2", || t_insert2((D(2), D(3)))); run("p_vins", || p_vins(D(2))); run("l_vins", || l_vins()); run("t_vins", || t_vins((D(2), D(3)))); run("p_repl", || p_repl(D(2))); run("l_repl", || l_repl()); run("t_repl", || t_repl((D(2), D(3)))); run("p_rc", || p_rc(D(2))); run("l_rc", || l_rc()); run("t_rc", || t_rc((D(2), D(3)))); run("p_cell", || p_cell(D(2))); run("l_cell", || l_cell()); run("t_cell", || t_cell((D(2), D(3)))); run("p_dynm", || p_dynm(D(2))); run("l_dynm", || l_dynm()); run("t_dynm", || t_dynm((D(2), D(3)))); run("p_dynr", || p_dynr(D(2))); run("l_dynr", || l_dynr()); run("t_dynr", || t_dynr((D(2), D(3)))); run("p_fnp", || p_fnp(D(2))); run("l_fnp", || l_fnp()); run("t_fnp", || t_fnp((D(2), D(3)))); run("p_iter", || p_iter(D(2))); run("l_iter", || l_iter()); run("t_iter", || t_iter((D(2), D(3)))); run("p_spread", || p_spread(D(2))); run("l_spread", || l_spread()); run("t_spread", || t_spread((D(2), D(3)))); run("p_while1", || p_while1(D(2))); run("l_while1", || l_while1()); run("t_while1", || t_while1((D(2), D(3)))); run("p_idx", || p_idx(D(2))); run("l_idx", || l_idx()); run("t_idx", || t_idx((D(2), D(3)))); run("p_div", || p_div(D(2))); run("l_div", || l_div()); run("t_div", || t_div((D(2), D(3)))); run("p_ovf", || p_ovf(D(2))); run("l_ovf", || l_ovf()); run("t_ovf", || t_ovf((D(2), D(3)))); run("p_pan", || p_pan(D(2))); run("l_pan", || l_pan()); run("t_pan", || t_pan((D(2), D(3)))); run("p_unw", || p_unw(D(2))); run("l_unw", || l_unw()); run("t_unw", || t_unw((D(2), D(3)))); run("p_asst", || p_asst(D(2))); run("l_asst", || l_asst()); run("t_asst", || t_asst((D(2), D(3)))); run("f_unwrap", || f_unwrap((D(3), Err(D(2))))); run("p_unwrap", || p_unwrap(Err(D(2)))); run("l_unwrap", || l_unwrap()); run("f_expect", || f_expect((D(3), Err(D(2))))); run("p_expect", || p_expect(Err(D(2)))); run("l_expect", || l_expect()); run("f_uod", || f_uod((D(3), Err(D(2))))); run("p_uod", || p_uod(Err(D(2)))); run("l_uod", || l_uod()); run("f_uo", || f_uo((D(3), Ok(D(2))))); run("p_uo", || p_uo(Ok(D(2)))); run("l_uo", || l_uo()); run("f_uoe", || f_uoe((D(3), Err(D(2))))); run("p_uoe", || p_uoe(Err(D(2)))); run("l_uoe", || l_uoe()); run("f_uoe2", || f_uoe2((D(3), Err(D(2))))); run("p_uoe2", || p_uoe2(Err(D(2)))); run("l_uoe2", || l_uoe2()); run("f_maperr", || f_maperr((D(3), Err(D(2))))); run("p_maperr", || p_maperr(Err(D(2)))); run("l_maperr", || l_maperr()); run("f_map", || f_map((D(3), Ok(D(2))))); run("p_map", || p_map(Ok(D(2)))); run("l_map", || l_map()); run("f_andthen", || f_andthen((D(3), Ok(D(2))))); run("p_andthen", || p_andthen(Ok(D(2)))); run("l_andthen", || l_andthen()); run("f_and", || f_and((D(3), Ok(D(2))))); run("p_and", || p_and(Ok(D(2)))); run("l_and", || l_and()); run("f_or", || f_or((D(3), Err(D(2))))); run("p_or", || p_or(Err(D(2)))); run("l_or", || l_or()); run("f_orelse", || f_orelse((D(3), Err(D(2))))); run("p_orelse", || p_orelse(Err(D(2)))); run("l_orelse", || l_orelse()); run("f_okor", || f_okor((D(3), Some(D(2))))); run("p_okor", || p_okor(Some(D(2)))); run("l_okor", || l_okor()); run("f_okorelse", || f_okorelse((D(3), None))); run("p_okorelse", || p_okorelse(None)); run("l_okorelse", || l_okorelse()); run("p_oexpect", || p_oexpect(None, Some(D(2)))); run("l_oexpect", || l_oexpect()); run("f_oxor", || f_oxor((D(3), Some(D(2))))); run("p_oxor", || p_oxor(Some(D(2)))); run("l_oxor", || l_oxor()); run("f_oor", || f_oor((D(3), Some(D(2))))); run("p_oor", || p_oor(Some(D(2)))); run("l_oor", || l_oor()); run("f_oand", || f_oand((D(3), Some(D(2))))); run("p_oand", || p_oand(Some(D(2)))); run("l_oand", || l_oand()); run("f_ozip", || f_ozip((D(3), Some(D(2))))); run("p_ozip", || p_ozip(Some(D(2)))); run("l_ozip", || l_ozip()); run("f_omap", || f_omap((D(3), Some(D(2))))); run("p_omap", || p_omap(Some(D(2)))); run("l_omap", || l_omap()); run("f_omapor", || f_omapor((D(3), Some(D(2))))); run("p_omapor", || p_omapor(Some(D(2)))); run("l_omapor", || l_omapor()); run("f_omapor2", || f_omapor2((D(3), Some(D(2))))); run("p_omapor2", || p_omapor2(Some(D(2)))); run("l_omapor2", || l_omapor2()); run("f_ofilter", || f_ofilter((D(3), Some(D(2))))); run("p_ofilter", || p_ofilter(Some(D(2)))); run("l_ofilter", || l_ofilter()); run("f_orepl", || f_orepl((D(3), Some(D(2))))); run("p_orepl", || p_orepl(Some(D(2)))); run("l_orepl", || l_orepl()); run("f_oins", || f_oins((D(3), Some(D(2))))); run("p_oins", || p_oins(Some(D(2)))); run("l_oins", || l_oins()); run("f_ogoi", || f_ogoi((D(3), None))); run("p_ogoi", || p_ogoi(None)); run("l_ogoi", || l_ogoi()); run("f_uerr", || f_uerr((D(3), Ok(D(2))))); run("p_uerr", || p_uerr(Ok(D(2)))); run("l_uerr", || l_uerr()); run("f_eerr", || f_eerr((D(3), Ok(D(2))))); run("p_eerr", || p_eerr(Ok(D(2)))); run("l_eerr", || l_eerr()); run("f_try1", || f_try1((D(3), Ok(D(2))))); run("p_try1", || p_try1(Ok(D(2)))); run("l_try1", || l_try1()); run("f_tryt", || f_tryt((D(3), Ok(D(2))))); run("p_tryt", || p_tryt(Ok(D(2)))); run("l_tryt", || l_tryt()); run("f_mtch", || f_mtch((D(3), Err(D(2))))); run("p_mtch", || p_mtch(Err(D(2)))); run("l_mtch", || l_mtch()); run("f_iflet", || f_iflet((D(3), Err(D(2))))); run("p_iflet", || p_iflet(Err(D(2)))); run("l_iflet", || l_iflet()); run("f_unwt", || f_unwt((D(3), Ok(D(2))))); run("p_unwt", || p_unwt(Ok(D(2)))); run("l_unwt", || l_unwt()); run("f_oku", || f_oku((D(3), Err(D(2))))); run("p_oku", || p_oku(Err(D(2)))); run("l_oku", || l_oku()); run("f_erru", || f_erru((D(3), Ok(D(2))))); run("p_erru", || p_erru(Ok(D(2)))); run("l_erru", || l_erru()); }
