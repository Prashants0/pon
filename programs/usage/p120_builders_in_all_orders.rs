// The builders of `Formatter` in many orders: keys and values apart, twice finished, dropped early, with parts that fail,
// next to writers that say how the pieces come and refuse one of them. What each prints is what rustc 1.100.1 prints.
use std::fmt::{self,Debug,Display,Formatter,Write};
use std::sync::atomic::{AtomicBool,Ordering};
static LOUD: AtomicBool = AtomicBool::new(false);
fn say(s:&str){ if LOUD.load(Ordering::Relaxed) { print!("<{s}>") } }
struct X; impl Debug for X{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ say("x"); f.write_str("x\ny") }}
struct N; impl Debug for N{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ say("n"); f.write_str("n\n") }}
struct C; impl Debug for C{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ say("c"); f.write_char('a')?; f.write_char('\n')?; f.write_char('b') }}
struct W; impl Debug for W{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"w{}\n{:#?}",1,(2,)) }}
struct E; impl Debug for E{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ say("e"); f.write_str("e")?; Err(fmt::Error) }}
struct L; impl Debug for L{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let _ = f.debug_list().entry(&E).entry(&X).finish(); f.write_str("l") }}
struct M; impl Debug for M{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_map().key(&1); f.write_str("m\nm") }}
struct U; impl Debug for U{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_struct("U").field("a",&X).field("b",&[N,N]).finish() }}
#[derive(Debug)] struct D(X,i32); #[derive(Debug)] struct S{a:i32,x:X} #[derive(Debug)] struct Z{a:Option<E>,b:i32} #[derive(Debug)] struct G; #[derive(Debug)] enum K{A{l:Vec<X>},B(Box<S>)}
struct P(usize); // says how each piece comes, refuses the piece number .0
impl Write for P{fn write_str(&mut self,s:&str)->fmt::Result{ if self.0==0 {print!("[!]");return Err(fmt::Error)} self.0-=1; print!("[{}]",s.escape_debug()); Ok(()) }}
struct T(usize); // the same, but only the text
impl Write for T{fn write_str(&mut self,s:&str)->fmt::Result{ for c in s.chars(){ if self.0==0 {print!("!");return Err(fmt::Error)} self.0-=1; print!("{}",c.escape_debug()); } Ok(()) }}
struct R; impl Write for R{fn write_str(&mut self,s:&str)->fmt::Result{ if s.contains('\n') {return Err(fmt::Error)} print!("({s})"); Ok(()) }}
mod m0 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let mut b=f.debug_tuple("Tu"); let r=b.field(&E).finish(); say("between"); b.field(&E).finish() }} pub fn go(){ let r=write!(T(2),"p{:#?}q",A); println!("{r:?}") } }
mod m3 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_list().finish_non_exhaustive() }} pub fn go(){ let r=write!(T(18),"p{:?}q",(1,A)); println!("{r:?}") } }
mod m6 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_tuple("").finish_non_exhaustive() }} pub fn go(){ let r=write!(T(3),"p{:#?}q",A); println!("{r:?}") } }
mod m8 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_list().entry(&()).entries([X,X]).finish_non_exhaustive() }} pub fn go(){ let mut s=String::new(); let r=write!(s,"p{:#.1?}q",Some(&A)); println!("{s} {r:?}") } }
mod m10 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_tuple("Tu").field(&X).finish() }} pub fn go(){ println!("{}",format!("p{:#?}q",A)) } }
mod m15 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_list().entries([1,2]).entry(&W).finish_non_exhaustive() }} pub fn go(){ println!("p{:?}q",[Some(A)]) } }
mod m17 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; let r=f.debug_struct("St").field("f0",&()).finish(); f.write_str("af\nter")?; r }} pub fn go(){ println!("p{:#?}q",[Some(A)]) } }
mod m18 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_map().entry(&D(X,1),&M).finish_non_exhaustive() }} pub fn go(){ println!("p{:#?}q",[Some(A)]) } }
mod m24 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let r=f.debug_struct("St").finish_non_exhaustive(); f.write_str("af\nter")?; r }} pub fn go(){ let r=write!(T(6),"p{:#.1?}q",A); println!("{r:?}") } }
mod m25 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_set().entry(&X).finish() }} pub fn go(){ println!("p{:#?}q",[Some(A)]) } }
mod m28 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_list().entries(Vec::<i32>::new()).entry(&E).entry(&C); f.debug_list().entry(&X).finish() }} pub fn go(){ println!("{}",format!("p{:?}q",A)) } }
mod m32 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let mut b=f.debug_tuple("Tu"); b.finish()?; b.finish() }} pub fn go(){ LOUD.store(true,Ordering::Relaxed); println!("p{:#?}q",A) } }
mod m33 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_set().entry(&(N,)).entry(&E).entry(&N).finish() }} pub fn go(){ let r=write!(T(8),"p{:#?}q",(1,A)); println!("{r:?}") } }
mod m37 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_struct("St").field("f0",&X).field("f1",&Ok::<X,E>(X)).field("f2",&D(X,1)); write!(f,"{:?}|{:#?}",X,X) }} pub fn go(){ let mut s=String::new(); let r=write!(s,"p{:#?}q",A); println!("{s} {r:?}") } }
mod m39 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_list().finish_non_exhaustive() }} pub fn go(){ LOUD.store(true,Ordering::Relaxed); println!("p{:#?}q",A) } }
mod m43 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_set().entry(&N).finish() }} pub fn go(){ let mut s=String::new(); let r=write!(s,"p{:#?}q",A); println!("{s} {r:?}") } }
mod m46 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_tuple("").field(&D(X,1)).field(&1).field(&Some(X)).finish_non_exhaustive() }} pub fn go(){ println!("p{:#?}q",A) } }
mod m50 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_tuple("").finish() }} pub fn go(){ println!("{}",format!("p{:#?}q",A)) } }
mod m52 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_tuple("Tu").finish_non_exhaustive() }} pub fn go(){ let r=write!(T(99),"p{:#06?}q",(1,A)); println!("{r:?}") } }
mod m55 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_struct("").field("f0",&W).field("f1",&M).field("f2",&1); f.debug_list().entry(&X).finish() }} pub fn go(){ let r=write!(T(3),"p{:#?}q",(1,A)); println!("{r:?}") } }
mod m56 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let mut b=f.debug_tuple("Tu"); let r=b.field(&N).field(&E).finish(); say("between"); b.field(&X).finish() }} pub fn go(){ let r=write!(T(5),"p{:#.1?}q",(1,A)); println!("{r:?}") } }
mod m58 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_map().key(&N).value(&()).key(&M); Ok(()) }} pub fn go(){ let r=write!(R,"p{:?}q",A); println!("{r:?}") } }
mod m59 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_struct("").field("f0",&"q\n").field("f1",&true).finish() }} pub fn go(){ let r=write!(P(1),"p{:#?}q",A); println!("{r:?}") } }
mod m63 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_tuple("Tu").field(&1).field(&S{a:1,x:X}).finish() }} pub fn go(){ let r=write!(T(0),"p{:#06?}q",(1,A)); println!("{r:?}") } }
mod m64 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_map().key(&W).value(&X).finish() }} pub fn go(){ println!("p{:#?}q",A) } }
mod m67 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_set().entry(&L); write!(f,"{:?}|{:#?}",X,X) }} pub fn go(){ let r=write!(P(3),"p{:?}q",A); println!("{r:?}") } }
mod m73 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_set().entries([1,2]).entry(&M); Ok(()) }} pub fn go(){ let r=write!(R,"p{:#?}q",A); println!("{r:?}") } }
mod m77 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; let mut b=f.debug_set(); b.entry(&[X,X]).entries(Vec::<i32>::new()).finish()?; b.finish() }} pub fn go(){ LOUD.store(true,Ordering::Relaxed); println!("p{:#?}q",A) } }
mod m83 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_struct("").finish_non_exhaustive() }} pub fn go(){ let r=write!(T(99),"p{:#?}q",(1,A)); println!("{r:?}") } }
mod m90 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_set().entries(Vec::<i32>::new()).finish_non_exhaustive() }} pub fn go(){ println!("{}",format!("p{:?}q",A)) } }
mod m91 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_set().entry(&E).entry(&U).entry(&S{a:1,x:X}).finish_non_exhaustive() }} pub fn go(){ let mut s=String::new(); let r=write!(s,"p{:#?}q",Some(&A)); println!("{s} {r:?}") } }
mod m93 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_map().key(&-3i8).value(&M).finish_non_exhaustive() }} pub fn go(){ let r=write!(R,"p{:?}q",A); println!("{r:?}") } }
mod m96 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_tuple("Tu").field(&W).field(&()).finish() }} pub fn go(){ println!("p{:#06?}q",A) } }
mod m98 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_list().entries([1,2]).entry(&2.5).finish_non_exhaustive() }} pub fn go(){ let r=write!(R,"p{:#06?}q",A); println!("{r:?}") } }
mod m100 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_map().value(&[E]).key(&1).value(&X).entry(&K::B(Box::new(S{a:3,x:X})),&E).finish() }} pub fn go(){ let r=write!(T(0),"p{:#.1?}q",(1,A)); println!("{r:?}") } }
mod m104 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_list().finish() }} pub fn go(){ let mut s=String::new(); let r=write!(s,"p{:#?}q",Some(&A)); println!("{s} {r:?}") } }
mod m110 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; let mut b=f.debug_tuple("Tu"); b.field(&[X,X]).field(&[X,X]).field(&X).finish()?; b.finish() }} pub fn go(){ let r=write!(T(18),"p{:#?}q",(1,A)); println!("{r:?}") } }
mod m115 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let mut b=f.debug_list(); let r=b.entry(&vec![(1,"a")]).entry(&N).finish(); say("between"); b.entry(&M).finish() }} pub fn go(){ let r=write!(T(5),"p{:#?}q",A); println!("{r:?}") } }
mod m120 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_map().key(&M).value(&true).entry(&"",&true).finish() }} pub fn go(){ let r=write!(P(7),"p{:?}q",A); println!("{r:?}") } }
mod m121 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_tuple("Tu").field(&U).field(&N).field(&X); Ok(()) }} pub fn go(){ println!("p{:#?}q",[Some(A)]) } }
mod m127 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_tuple("").field(&2.5).finish_non_exhaustive() }} pub fn go(){ let r=write!(R,"p{:#06?}q",A); println!("{r:?}") } }
mod m128 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_tuple("Tu").field(&(N,)).field(&Ok::<X,E>(X)); write!(f,"{:?}|{:#?}",X,X) }} pub fn go(){ println!("{}",format!("p{:#.1?}q",A)) } }
mod m131 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_struct("St").field("f0",&S{a:1,x:X}).finish_non_exhaustive() }} pub fn go(){ let mut s=String::new(); let r=write!(s,"p{:#?}q",A); println!("{s} {r:?}") } }
mod m133 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let mut b=f.debug_struct(""); b.field("f0",&Some(X)).field("f1",&G).finish()?; b.finish() }} pub fn go(){ LOUD.store(true,Ordering::Relaxed); println!("p{:#?}q",A) } }
mod m141 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let r=f.debug_struct("St").field("f0",&K::B(Box::new(S{a:3,x:X}))).field("f1",&X).finish_non_exhaustive(); f.write_str("af\nter")?; r }} pub fn go(){ println!("p{:#?}q",[Some(A)]) } }
mod m142 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_list().entry(&None::<X>).entry(&Some(X)).entry(&X).finish_non_exhaustive() }} pub fn go(){ println!("{}",format!("p{:#06?}q",A)) } }
mod m143 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let r=f.debug_map().key(&K::A{l:vec![X,X]}).value(&N).finish_non_exhaustive(); f.write_str("af\nter")?; r }} pub fn go(){ println!("p{:#?}q",A) } }
mod m147 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let r=f.debug_set().entry(&Ok::<X,E>(X)).finish_non_exhaustive(); f.write_str("af\nter")?; r }} pub fn go(){ println!("p{:#?}q",[Some(A)]) } }
mod m150 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_tuple("Tu").field(&E).field(&[X,X]); write!(f,"{:?}|{:#?}",X,X) }} pub fn go(){ let r=write!(T(5),"p{:#?}q",A); println!("{r:?}") } }
mod m151 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let r=f.debug_set().finish_non_exhaustive(); f.write_str("af\nter")?; r }} pub fn go(){ let r=write!(T(4),"p{:#06?}q",(1,A)); println!("{r:?}") } }
mod m156 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_tuple("").field(&K::B(Box::new(S{a:3,x:X}))).field(&Some(X)).field(&1).finish_non_exhaustive() }} pub fn go(){ let r=write!(T(5),"p{:#?}q",(1,A)); println!("{r:?}") } }
mod m158 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let r=f.debug_map().key(&Ok::<X,E>(X)).value(&D(X,1)).finish(); f.write_str("af\nter")?; r }} pub fn go(){ let r=write!(T(8),"p{:#?}q",A); println!("{r:?}") } }
mod m161 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; let mut b=f.debug_tuple(""); b.field(&E).field(&None::<X>).field(&1).finish()?; b.finish() }} pub fn go(){ let mut s=String::new(); let r=write!(s,"p{:#?}q",A); println!("{s} {r:?}") } }
mod m163 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_struct("St").field("f0",&Z{a:Some(E),b:2}).field("f1",&E).field("f2",&C).finish() }} pub fn go(){ let r=write!(T(99),"p{:#?}q",A); println!("{r:?}") } }
mod m164 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; let mut b=f.debug_tuple(""); b.finish()?; b.finish() }} pub fn go(){ println!("p{:#06?}q",A) } }
mod m167 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_tuple("Tu").finish_non_exhaustive() }} pub fn go(){ let r=write!(T(3),"p{:#06?}q",A); println!("{r:?}") } }
mod m169 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_struct("").field("f0",&()).finish_non_exhaustive() }} pub fn go(){ LOUD.store(true,Ordering::Relaxed); println!("p{:#?}q",A) } }
mod m170 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; let r=f.debug_struct("").finish_non_exhaustive(); f.write_str("af\nter")?; r }} pub fn go(){ println!("{}",format!("p{:#?}q",A)) } }
mod m175 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_list().entry(&[E]).entries([X,X]); f.write_str("end\nline") }} pub fn go(){ println!("p{:#06?}q",A) } }
mod m176 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_list().entry(&Some(X)).entry(&E).entries([1,2]).finish_non_exhaustive() }} pub fn go(){ let mut s=String::new(); let r=write!(s,"p{:#?}q",Some(&A)); println!("{s} {r:?}") } }
mod m178 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_map().key(&1).value(&1); f.write_str("end\nline") }} pub fn go(){ let r=write!(T(8),"p{:#.1?}q",A); println!("{r:?}") } }
mod m181 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let r=f.debug_map().key(&Ok::<X,E>(X)).value(&K::A{l:vec![X,X]}).key(&N).value(&1).finish(); f.write_str("af\nter")?; r }} pub fn go(){ println!("p{:#?}q",A) } }
mod m188 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; f.debug_tuple("").finish() }} pub fn go(){ LOUD.store(true,Ordering::Relaxed); println!("p{:#.1?}q",A) } }
mod m190 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_set().finish_non_exhaustive() }} pub fn go(){ let mut s=String::new(); let r=write!(s,"p{:?}q",Some(&A)); println!("{s} {r:?}") } }
mod m194 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ let _ = f.debug_tuple(""); Ok(()) }} pub fn go(){ let r=write!(T(3),"p{:#?}q",(1,A)); println!("{r:?}") } }
mod m201 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.write_str("pre\n")?; let mut b=f.debug_struct(""); b.finish()?; b.finish() }} pub fn go(){ println!("p{:#06?}q",A) } }
mod m203 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_set().entry(&S{a:1,x:X}).entry(&E).entry(&G).finish() }} pub fn go(){ let r=write!(T(14),"p{:#?}q",A); println!("{r:?}") } }
mod m206 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ write!(f,"{}-",7)?; f.debug_struct("").finish() }} pub fn go(){ let r=write!(P(5),"p{:#.1?}q",A); println!("{r:?}") } }
mod m208 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_set().finish_non_exhaustive() }} pub fn go(){ let r=write!(T(6),"p{:#06?}q",A); println!("{r:?}") } }
mod m211 { use super::*; struct A; impl Debug for A{fn fmt(&self,f:&mut Formatter<'_>)->fmt::Result{ f.debug_struct("St").finish() }} pub fn go(){ let r=write!(P(14),"p{:?}q",A); println!("{r:?}") } }
fn main(){
    m0::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m3::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m6::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m8::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m10::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m15::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m17::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m18::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m24::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m25::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m28::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m32::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m33::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m37::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m39::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m43::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m46::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m50::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m52::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m55::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m56::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m58::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m59::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m63::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m64::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m67::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m73::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m77::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m83::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m90::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m91::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m93::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m96::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m98::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m100::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m104::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m110::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m115::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m120::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m121::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m127::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m128::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m131::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m133::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m141::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m142::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m143::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m147::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m150::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m151::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m156::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m158::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m161::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m163::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m164::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m167::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m169::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m170::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m175::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m176::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m178::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m181::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m188::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m190::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m194::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m201::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m203::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m206::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m208::go(); LOUD.store(false,Ordering::Relaxed); println!();
    m211::go(); LOUD.store(false,Ordering::Relaxed); println!();
}
