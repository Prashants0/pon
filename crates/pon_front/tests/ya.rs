mod common;
use common::*;
#[test]
fn layout_table() {
    let pre="enum Void {} enum K {A,B,C} enum Empty { A(Void), B(u64) } struct S(u16,bool,u128);";
    let mut types=vec![];
    for base in ["Void","Empty","K","S","bool","char","u128","[bool;0]","[Void;0]","[Void;1]","&'static [()]","&'static u32","Box<bool>","(bool,u32,u8)","()","[Option<char>;3]","String","Vec<()>","[u128;0]"] {
        for wrap in ["T","Option<T>","Option<Option<T>>","Result<T,()>","Result<T,Void>","Result<T,bool>","(u8,T,usize)"] { types.push(wrap.replace('T',base)); }
    }
    for (i,t) in types.iter().enumerate(){
        let code=format!("{pre} struct W({t});fn main(){{}}");
        match compile(&code) {Ok(p)=>println!("pon-layout {i} {t} {:?}",pon_front::laid_out("W",&p.sigs)),Err(_)=>println!("refused {i} {t}")}
    }
    let mut src=format!("{pre}fn main(){{");
    for (i,t) in types.iter().enumerate(){src+=&format!("println!(\"rust-layout {i} {{}} {{}}\",size_of::<{t}>(),align_of::<{t}>());");}
    std::fs::write("review_layout.rs",src+"}").unwrap();
}
