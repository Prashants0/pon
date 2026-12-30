// Where the fields of types with and without #[repr(..)] stand, as in rustc: made by a script.
#![allow(warnings)]
struct E0; #[repr(C)] struct Z64 { q: [u64; 0] }
fn at<T, U>(a: &T, b: &U) -> isize { b as *const U as isize - a as *const T as isize }
fn off(a: &[isize]) -> Vec<isize> { a[1..].to_vec() }
#[repr(C)] struct T0 { f0: char, f1: String, f2: Vec<u16> }
#[repr(C)] struct T1 { f0: T0 }
#[repr(C)] enum T2 { V0(Option<u32>, &'static str, (u8, u32)) }
#[repr(C)] enum T3 { V0(T2, bool, f64) }
struct T4 { f0: u32, f1: T3, f2: &'static str, f3: Option<u32>, f4: Vec<u16>, f5: [u16; 3] }
#[repr(C)] struct T5 { f0: u8, f1: Vec<u16>, f2: T4, f3: u64, f4: T1, f5: &'static str }
#[repr(C)] enum T6 { V0(T1) }
#[repr(C)] struct T7 { f0: f64, f1: u8, f2: [u16; 3], f3: f64, f4: T0, f5: String }
fn p9() { let v = [T0 { f0: 'c', f1: String::new(), f2: vec![] }, T0 { f0: 'c', f1: String::new(), f2: vec![] }]; println!("T0 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2)], at(&v[0], &v[1]));
 let v = [T1 { f0: T0 { f0: 'c', f1: String::new(), f2: vec![] } }, T1 { f0: T0 { f0: 'c', f1: String::new(), f2: vec![] } }]; println!("T1 {:?} {}", [at(&v[0], &v[0].f0)], at(&v[0], &v[1]));
 let v = [T2::V0(Some(3), "ab", (1, 2)), T2::V0(Some(3), "ab", (1, 2))]; if let T2::V0(x0, x1, x2) = &v[0] { println!("T2 0 {:?} {}", off(&[0, at(&v[0], x0), at(&v[0], x1), at(&v[0], x2)]), at(&v[0], &v[1])); }
 let v = [T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5), T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5)]; if let T3::V0(x0, x1, x2) = &v[0] { println!("T3 0 {:?} {}", off(&[0, at(&v[0], x0), at(&v[0], x1), at(&v[0], x2)]), at(&v[0], &v[1])); }
 let v = [T4 { f0: 3, f1: T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5), f2: "ab", f3: Some(3), f4: vec![], f5: [1, 2, 3] }, T4 { f0: 3, f1: T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5), f2: "ab", f3: Some(3), f4: vec![], f5: [1, 2, 3] }]; println!("T4 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2), at(&v[0], &v[0].f3), at(&v[0], &v[0].f4), at(&v[0], &v[0].f5)], at(&v[0], &v[1]));
 let v = [T5 { f0: 1, f1: vec![], f2: T4 { f0: 3, f1: T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5), f2: "ab", f3: Some(3), f4: vec![], f5: [1, 2, 3] }, f3: 4, f4: T1 { f0: T0 { f0: 'c', f1: String::new(), f2: vec![] } }, f5: "ab" }, T5 { f0: 1, f1: vec![], f2: T4 { f0: 3, f1: T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5), f2: "ab", f3: Some(3), f4: vec![], f5: [1, 2, 3] }, f3: 4, f4: T1 { f0: T0 { f0: 'c', f1: String::new(), f2: vec![] } }, f5: "ab" }]; println!("T5 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2), at(&v[0], &v[0].f3), at(&v[0], &v[0].f4), at(&v[0], &v[0].f5)], at(&v[0], &v[1]));
 let v = [T6::V0(T1 { f0: T0 { f0: 'c', f1: String::new(), f2: vec![] } }), T6::V0(T1 { f0: T0 { f0: 'c', f1: String::new(), f2: vec![] } })]; if let T6::V0(x0) = &v[0] { println!("T6 0 {:?} {}", off(&[0, at(&v[0], x0)]), at(&v[0], &v[1])); }
 let v = [T7 { f0: 1.5, f1: 1, f2: [1, 2, 3], f3: 1.5, f4: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f5: String::new() }, T7 { f0: 1.5, f1: 1, f2: [1, 2, 3], f3: 1.5, f4: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f5: String::new() }]; println!("T7 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2), at(&v[0], &v[0].f3), at(&v[0], &v[0].f4), at(&v[0], &v[0].f5)], at(&v[0], &v[1])); }
struct T8 { f0: f64, f1: T0, f2: u128 }
struct T9 { f0: T8, f1: T3, f2: u128 }
struct T10 { f0: u128, f1: (), f2: (), f3: f64, f4: i8 }
#[repr(C)] enum T11 { V0(T1), V1(T8) }
#[repr(C)] struct T12 { f0: T9, f1: f64, f2: [u16; 3] }
struct T13 { f0: u16 }
#[repr(C, u8)] enum T14 { V0(&'static str), V1 }
fn p17() { let v = [T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }, T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }]; println!("T8 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2)], at(&v[0], &v[1]));
 let v = [T9 { f0: T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }, f1: T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5), f2: 5 }, T9 { f0: T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }, f1: T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5), f2: 5 }]; println!("T9 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2)], at(&v[0], &v[1]));
 let v = [T10 { f0: 5, f1: (), f2: (), f3: 1.5, f4: -1 }, T10 { f0: 5, f1: (), f2: (), f3: 1.5, f4: -1 }]; println!("T10 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2), at(&v[0], &v[0].f3), at(&v[0], &v[0].f4)], at(&v[0], &v[1]));
 let v = [T11::V0(T1 { f0: T0 { f0: 'c', f1: String::new(), f2: vec![] } }), T11::V0(T1 { f0: T0 { f0: 'c', f1: String::new(), f2: vec![] } })]; if let T11::V0(x0) = &v[0] { println!("T11 0 {:?} {}", off(&[0, at(&v[0], x0)]), at(&v[0], &v[1])); }
 let v = [T11::V1(T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }), T11::V1(T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 })]; if let T11::V1(x0) = &v[0] { println!("T11 1 {:?} {}", off(&[0, at(&v[0], x0)]), at(&v[0], &v[1])); }
 let v = [T12 { f0: T9 { f0: T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }, f1: T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5), f2: 5 }, f1: 1.5, f2: [1, 2, 3] }, T12 { f0: T9 { f0: T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }, f1: T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5), f2: 5 }, f1: 1.5, f2: [1, 2, 3] }]; println!("T12 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2)], at(&v[0], &v[1]));
 let v = [T13 { f0: 2 }, T13 { f0: 2 }]; println!("T13 {:?} {}", [at(&v[0], &v[0].f0)], at(&v[0], &v[1]));
 let v = [T14::V0("ab"), T14::V0("ab")]; if let T14::V0(x0) = &v[0] { println!("T14 0 {:?} {}", off(&[0, at(&v[0], x0)]), at(&v[0], &v[1])); }
 let v = [T14::V1, T14::V1]; if let T14::V1 = &v[0] { println!("T14 1 {:?} {}", off(&[0]), at(&v[0], &v[1])); } }
#[repr(C)] struct T15 { f0: String, f1: u16, f2: Vec<u16> }
#[repr(C)] struct T16 { f0: T10, f1: (u8, u32), f2: T11, f3: [u8; 0], f4: Option<bool> }
struct T17 { f0: [(); 3], f1: [u128; 0], f2: T11, f3: ((), [u16; 0]), f4: Option<bool>, f5: E0 }
#[repr(C)] enum T18 { V0 }
#[repr(C)] struct T19 { f0: i8, f1: T18, f2: [u16; 3], f3: u8, f4: T3 }
#[repr(C)] enum T20 { V0, V1(Option<bool>, bool, E0, char) }
#[repr(C)] struct T21 { f0: u128, f1: f64, f2: Z64, f3: T14, f4: i8 }
fn p25() { let v = [T15 { f0: String::new(), f1: 2, f2: vec![] }, T15 { f0: String::new(), f1: 2, f2: vec![] }]; println!("T15 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2)], at(&v[0], &v[1]));
 let v = [T16 { f0: T10 { f0: 5, f1: (), f2: (), f3: 1.5, f4: -1 }, f1: (1, 2), f2: T11::V1(T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }), f3: [], f4: None }, T16 { f0: T10 { f0: 5, f1: (), f2: (), f3: 1.5, f4: -1 }, f1: (1, 2), f2: T11::V1(T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }), f3: [], f4: None }]; println!("T16 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2), at(&v[0], &v[0].f3), at(&v[0], &v[0].f4)], at(&v[0], &v[1]));
 let v = [T17 { f0: [(), (), ()], f1: [], f2: T11::V1(T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }), f3: ((), []), f4: None, f5: E0 }, T17 { f0: [(), (), ()], f1: [], f2: T11::V1(T8 { f0: 1.5, f1: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f2: 5 }), f3: ((), []), f4: None, f5: E0 }]; println!("T17 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2), at(&v[0], &v[0].f3), at(&v[0], &v[0].f4), at(&v[0], &v[0].f5)], at(&v[0], &v[1]));
 let v = [T18::V0, T18::V0]; if let T18::V0 = &v[0] { println!("T18 0 {:?} {}", off(&[0]), at(&v[0], &v[1])); }
 let v = [T19 { f0: -1, f1: T18::V0, f2: [1, 2, 3], f3: 1, f4: T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5) }, T19 { f0: -1, f1: T18::V0, f2: [1, 2, 3], f3: 1, f4: T3::V0(T2::V0(Some(3), "ab", (1, 2)), true, 1.5) }]; println!("T19 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2), at(&v[0], &v[0].f3), at(&v[0], &v[0].f4)], at(&v[0], &v[1]));
 let v = [T20::V0, T20::V0]; if let T20::V0 = &v[0] { println!("T20 0 {:?} {}", off(&[0]), at(&v[0], &v[1])); }
 let v = [T20::V1(None, true, E0, 'c'), T20::V1(None, true, E0, 'c')]; if let T20::V1(x0, x1, x2, x3) = &v[0] { println!("T20 1 {:?} {}", off(&[0, at(&v[0], x0), at(&v[0], x1), at(&v[0], x2), at(&v[0], x3)]), at(&v[0], &v[1])); }
 let v = [T21 { f0: 5, f1: 1.5, f2: Z64 { q: [] }, f3: T14::V1, f4: -1 }, T21 { f0: 5, f1: 1.5, f2: Z64 { q: [] }, f3: T14::V1, f4: -1 }]; println!("T21 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2), at(&v[0], &v[0].f3), at(&v[0], &v[0].f4)], at(&v[0], &v[1])); }
#[repr(C)] struct T22 { f0: T7, f1: T13, f2: T20 }
#[repr(C)] struct T23 { f0: Box<u8>, f1: T10, f2: T13, f3: [u64; 0], f4: Option<u32>, f5: [u128; 0] }
fn p28() { let v = [T22 { f0: T7 { f0: 1.5, f1: 1, f2: [1, 2, 3], f3: 1.5, f4: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f5: String::new() }, f1: T13 { f0: 2 }, f2: T20::V1(None, true, E0, 'c') }, T22 { f0: T7 { f0: 1.5, f1: 1, f2: [1, 2, 3], f3: 1.5, f4: T0 { f0: 'c', f1: String::new(), f2: vec![] }, f5: String::new() }, f1: T13 { f0: 2 }, f2: T20::V1(None, true, E0, 'c') }]; println!("T22 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2)], at(&v[0], &v[1]));
 let v = [T23 { f0: Box::new(1), f1: T10 { f0: 5, f1: (), f2: (), f3: 1.5, f4: -1 }, f2: T13 { f0: 2 }, f3: [], f4: Some(3), f5: [] }, T23 { f0: Box::new(1), f1: T10 { f0: 5, f1: (), f2: (), f3: 1.5, f4: -1 }, f2: T13 { f0: 2 }, f3: [], f4: Some(3), f5: [] }]; println!("T23 {:?} {}", [at(&v[0], &v[0].f0), at(&v[0], &v[0].f1), at(&v[0], &v[0].f2), at(&v[0], &v[0].f3), at(&v[0], &v[0].f4), at(&v[0], &v[0].f5)], at(&v[0], &v[1])); }
fn main() { p9(); p17(); p25(); p28(); }
