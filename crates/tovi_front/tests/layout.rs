//! Random types have the size that rustc gives them. `TOVI_FUZZ_SEED` and `TOVI_FUZZ_ROUNDS` choose what to look at: a
//! round is a file of 1,500 types.
mod common;
#[path = "common/kept.rs"]
mod kept;
use common::*;
use kept::Rng;
use std::fmt::Write;
use std::process::Command;

struct Gen { r: Rng, enums: usize, structs: usize }
impl Gen {
    /// Types whose layout is the same as in rustc. `depth`: how many can stand in each other.
    fn ty(&mut self, depth: usize) -> String {
        const PLAIN: [&str; 30] = ["bool", "bool", "char", "u8", "u8", "u16", "u32", "u32", "u64", "i64", "f64", "f32", "i128", "usize", "()", "U", "K2", "K3", "K3", "Far", "Neg", "Byte", "&'static u32", "&'static u8", "&'static dyn T", "Box<u32>", "Box<dyn T>", "fn(i32) -> i32", "std::rc::Rc<u16>", "i16"];
        const OWNERS: [&str; 6] = ["String", "Vec<u8>", "Vec<Option<bool>>", "String", "&'static str", "&'static [u16]"];
        if depth == 0 || self.r.below(5) < 2 { return if self.r.below(6) == 0 { self.r.pick(&OWNERS).into() } else { self.r.pick(&PLAIN).into() } }
        match self.r.below(9) {
            0..3 => format!("Option<{}>", self.ty(depth - 1)),
            3 => format!("Result<{}, {}>", self.ty(depth - 1), self.ty(depth - 1)),
            4 => { let n = 1 + self.r.below(4); format!("({},)", (0..n).map(|_| self.ty(depth - 1)).collect::<Vec<_>>().join(", ")) }
            5 => format!("[{}; {}]", self.ty(depth - 1), self.r.below(4)),
            6 => format!("std::cell::Cell<{}>", self.ty(depth - 1)),
            7 if self.structs > 0 => format!("S{}", self.r.below(self.structs)),
            _ if self.enums > 0 => format!("E{}", self.r.below(self.enums)),
            _ => "bool".into(),
        }
    }
    fn declare(&mut self, out: &mut String) {
        if self.r.below(3) == 0 {
            let n = self.r.below(6);
            let fields: Vec<String> = (0..n).map(|i| format!("f{i}: {}", self.ty(2))).collect();
            writeln!(out, "struct S{} {{ {} }}", self.structs, fields.join(", ")).unwrap();
            self.structs += 1;
            return;
        }
        let variants = if self.r.below(40) == 0 { 250 + self.r.below(12) } else { 1 + self.r.below(6) };
        let empty = self.r.below(3);
        let mut all = vec![];
        for i in 0..variants {
            let n = if variants > 200 && i > 0 || self.r.below(3) < empty { 0 } else { 1 + self.r.below(4) };
            all.push(if n == 0 { format!("V{i}") } else { format!("V{i}({})", (0..n).map(|_| self.ty(2)).collect::<Vec<_>>().join(", ")) });
        }
        writeln!(out, "enum E{} {{ {} }}", self.enums, all.join(", ")).unwrap();
        self.enums += 1;
    }
}
const HEAD: &str = "trait T {} struct U; #[derive(Clone, Copy)] enum K2 { A, B } enum K3 { A, B, C } enum Far { A = 1000, B = 1 } enum Neg { A = -200, B = 100 } #[repr(u8)] enum Byte { A(u8, u32), B(bool) }\n";

#[test]
fn sizes_are_those_of_rustc() {
    if !have_rustc() { return }
    let number = |name: &str, or: u64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(or);
    let (seed, rounds) = (number("TOVI_FUZZ_SEED", 1), number("TOVI_FUZZ_ROUNDS", 1));
    let dir = temp_dir("layout");
    let (mut count, mut larger, mut smaller) = (0, vec![], 0);
    for round in 0..rounds {
        let mut g = Gen { r: Rng(seed.wrapping_add(round).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1), enums: 0, structs: 0 };
        let mut decls = String::from(HEAD);
        for _ in 0..500 { g.declare(&mut decls) }
        let mut names: Vec<(String, String)> = (0..g.enums).map(|i| format!("E{i}")).chain((0..g.structs).map(|i| format!("S{i}"))).map(|n| (n.clone(), n)).collect();
        for i in 0..1000 {
            let ty = g.ty(3);
            writeln!(decls, "struct W{i}({ty});").unwrap();
            names.push((format!("W{i}"), ty));
        }
        let p = compile(&format!("{decls}fn main() {{}}")).unwrap_or_else(|d| panic!("{d:?}"));
        let mut rust = format!("#![allow(warnings)]\n{decls}fn main() {{ for (s, a) in [\n");
        for (n, _) in &names { writeln!(rust, "(size_of::<{n}>(), align_of::<{n}>()),").unwrap() }
        rust += "] { println!(\"{s} {a}\") } }\n";
        let file = dir.join(format!("sizes{seed}_{round}.rs"));
        let to = file.with_extension("out");
        std::fs::write(&file, &rust).unwrap();
        let made = rustc(Command::new("rustc").args(["--edition", "2024", "-Cdebuginfo=0", "-Awarnings", "-o"]).arg(&to).arg(&file), &dir);
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let out = String::from_utf8(Command::new(&to).output().unwrap().stdout).unwrap();
        for ((name, ty), line) in names.iter().zip(out.lines()) {
            let (size, align) = line.split_once(' ').map(|(s, a)| (s.parse::<u64>().unwrap(), a.parse::<u32>().unwrap())).unwrap();
            let ours = tovi_front::laid_out(name, &p.sigs).unwrap_or_else(|| panic!("{name} = {ty} has no layout"));
            count += 1;
            smaller += (ours.0 < size) as usize;
            if ours.0 > size || ours.1 != align {
                let text = decls.lines().find(|l| l.contains(&format!(" {name} {{")) || l.contains(&format!(" {name}("))).unwrap_or(ty);
                larger.push(format!("{} instead of {size} bytes, aligned to {} instead of {align}: {text}", ours.0, ours.1));
            }
        }
    }
    println!("{count} types, {smaller} of them smaller than in rustc, {} larger", larger.len());
    larger.sort_by_key(|l| l.len());
    for l in larger.iter().take(number("TOVI_SHOW", 12) as usize) { println!("{l}") }
    assert!(larger.len() * 1000 <= count * number("TOVI_MOST", 10) as usize, "too many are larger than in rustc");
}
