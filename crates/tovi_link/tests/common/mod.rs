//! Hand-assembled programs shared by the tests and the speed example.
#![allow(dead_code)]
use tovi_ir::*;

pub const FRAME: u32 = 0xa9bf_7bfd; // stp x29, x30, [sp, #-16]!
pub const UNFRAME: u32 = 0xa8c1_7bfd; // ldp x29, x30, [sp], #16
pub const RET: u32 = 0xd65f_03c0;
pub const BRK: u32 = 0xd420_0020; // brk #1
pub const NOP: u32 = 0xd503_201f;
pub const SKIP: u32 = 0x1400_0002; // b .+8
pub const SP: u32 = 31;

pub fn movz(rd: u32, imm: u32, shift: u32) -> u32 { 0xd280_0000 | shift / 16 << 21 | imm << 5 | rd }
pub fn movk(rd: u32, imm: u32, shift: u32) -> u32 { 0xf280_0000 | shift / 16 << 21 | imm << 5 | rd }
pub fn mov(rd: u32, rm: u32) -> u32 { 0xaa00_03e0 | rm << 16 | rd }
pub fn add(rd: u32, rn: u32, rm: u32) -> u32 { 0x8b00_0000 | rm << 16 | rn << 5 | rd }
pub fn add_imm(rd: u32, rn: u32, imm: u32) -> u32 { 0x9100_0000 | imm << 10 | rn << 5 | rd }
pub fn sub_imm(rd: u32, rn: u32, imm: u32) -> u32 { 0xd100_0000 | imm << 10 | rn << 5 | rd }
pub fn store(rt: u32, rn: u32, offset: u32) -> u32 { 0xf900_0000 | offset / 8 << 10 | rn << 5 | rt }
pub fn load(rt: u32, rn: u32, offset: u32) -> u32 { 0xf940_0000 | offset / 8 << 10 | rn << 5 | rt }
pub fn load32(rt: u32, rn: u32) -> u32 { 0xb940_0000 | rn << 5 | rt }
pub fn blr(rn: u32) -> u32 { 0xd63f_0000 | rn << 5 }

/// Each encoder with the assembly it stands for, to be compared with `as`.
pub fn samples() -> Vec<(u32, &'static str)> {
    vec![
        (FRAME, "stp x29, x30, [sp, #-16]!"),
        (UNFRAME, "ldp x29, x30, [sp], #16"),
        (RET, "ret"),
        (BRK, "brk #1"),
        (NOP, "nop"),
        (SKIP, "b .+8"),
        (movz(3, 0x1234, 0), "movz x3, #0x1234"),
        (movz(3, 7, 32), "movz x3, #7, lsl #32"),
        (movk(16, 0xffff, 48), "movk x16, #0xffff, lsl #48"),
        (mov(19, 0), "mov x19, x0"),
        (add(0, 1, 2), "add x0, x1, x2"),
        (add_imm(SP, SP, 32), "add sp, sp, #32"),
        (sub_imm(SP, SP, 32), "sub sp, sp, #32"),
        (store(8, SP, 24), "str x8, [sp, #24]"),
        (load(8, SP, 24), "ldr x8, [sp, #24]"),
        (load32(9, 1), "ldr w9, [x1]"),
        (blr(16), "blr x16"),
    ]
}

#[derive(Default)]
pub struct Asm(pub CompiledFn);
impl Asm {
    pub fn new() -> Asm { Asm::default() }
    pub fn op(mut self, word: u32) -> Asm {
        self.0.code.arm64_mut().push(word);
        self
    }
    fn reloc(mut self, word: u32, kind: RelocKind, target: Target) -> Asm {
        self.0.relocs.push(Reloc { at: self.0.code.arm64().len() as u32, kind, target });
        self.op(word)
    }
    pub fn bl(self, target: Target) -> Asm { self.reloc(0x9400_0000, RelocKind::Branch26, target) }
    pub fn b(self, target: Target) -> Asm { self.reloc(0x1400_0000, RelocKind::Branch26, target) }
    /// xd = address of target
    pub fn addr(self, rd: u32, target: Target) -> Asm {
        self.reloc(0x9000_0000 | rd, RelocKind::Page21, target)
            .reloc(add_imm(rd, rd, 0), RelocKind::PageOff12, target)
    }
    /// xd = address of a new string
    pub fn text(mut self, rd: u32, s: &str) -> Asm {
        let n = self.0.strs.len() as u32;
        self.0.strs.push(s.as_bytes().to_vec());
        self.addr(rd, Target::Str(n))
    }
    /// xd = address of a new table
    pub fn table(mut self, rd: u32, t: Table) -> Asm {
        let n = self.0.tables.len() as u32;
        self.0.tables.push(t.into());
        self.addr(rd, Target::Table(n))
    }
    /// Call an address inside this process; works in an Image only.
    pub fn call_address(mut self, address: usize) -> Asm {
        for i in 0..4 {
            self = self.op(movk(16, (address >> (16 * i)) as u32 & 0xffff, 16 * i));
        }
        self.op(blr(16))
    }
    pub fn done(self) -> CompiledFn { self.0 }
}

pub fn func(n: u32) -> Target { Target::Func(SymId(n)) }

/// Start as the contract describes it: call main, return 0.
pub fn start() -> CompiledFn {
    Asm::new().op(FRAME).bl(Target::Main).op(movz(0, 0, 0)).op(UNFRAME).op(RET).done()
}

/// A Start that returns whatever main left in x0.
pub fn start_with_result() -> CompiledFn {
    Asm::new().op(FRAME).bl(Target::Main).op(UNFRAME).op(RET).done()
}

/// x0 = message, x1 = FnLine, x2 = line within the function, x3 = column.
pub fn panic() -> CompiledFn {
    if cfg!(target_os = "linux") {
        Asm::new()
            .op(load32(9, 1))
            .op(add(9, 9, 2))
            .op(mov(5, 0))
            .op(mov(4, 3))
            .op(mov(3, 9))
            .op(add_imm(2, 1, 4))
            .op(load32(2, 2))
            .op(add(2, 2, 1))
            .op(movz(0, 2, 0))
            .text(1, "panicked at %s:%u:%u:\n%s\n")
            .bl(Target::Import(Import::Dprintf))
            .op(movz(0, 101, 0))
            .bl(Target::Import(Import::Exit))
            .op(BRK)
            .done()
    } else {
        Asm::new()
            .op(load32(9, 1))
            .op(add(9, 9, 2))
            .op(sub_imm(SP, SP, 32))
            .op(store(9, SP, 8))
            .op(store(3, SP, 16))
            .op(store(0, SP, 24))
            .op(add_imm(8, 1, 4))
            .op(load32(8, 8))
            .op(add(8, 8, 1))
            .op(store(8, SP, 0))
            .op(movz(0, 2, 0))
            .text(1, "panicked at %s:%u:%u:\n%s\n")
            .bl(Target::Import(Import::Dprintf))
            .op(movz(0, 101, 0))
            .bl(Target::Import(Import::Exit))
            .op(BRK)
            .done()
    }
}

/// Owns what a `Program` borrows. Function n is SymId(n), on line 10 * n + 1, and the files take turns.
pub struct Owned {
    pub files: Vec<String>,
    pub funcs: Vec<CompiledFn>,
    pub runtime: Vec<(Runtime, CompiledFn)>,
    pub main: SymId,
}
impl Owned {
    pub fn new(start: CompiledFn, funcs: Vec<CompiledFn>) -> Owned {
        let runtime = vec![(Runtime::Start, start), (Runtime::Panic, panic())];
        Owned { files: vec!["dir/test.tovi".into()], funcs, runtime, main: SymId(0) }
    }
    pub fn program(&self) -> Program<'_> {
        let funcs = self.funcs.iter().enumerate();
        Program {
            files: self.files.iter().map(|f| &**f).collect(),
            funcs: funcs.map(|(i, code)| ProgramFn { sym: SymId(i as u32), file: (i % self.files.len()) as u32, line: i as u32 * 10 + 1, code }).collect(),
            runtime: &self.runtime,
            main: self.main,
        }
    }
}

/// `count` functions of about `words` instructions. Each adds its number and
/// its own source line to x0, then calls the next; main prints the total.
/// Branches and page references so cross the whole program.
pub fn large(count: u32, words: usize) -> Owned {
    let main = if cfg!(target_os = "linux") {
        Asm::new()
            .op(FRAME).op(movz(0, 0, 0)).bl(func(1))
            .op(mov(1, 0)).text(0, "total %llu\n").bl(Target::Import(Import::Printf))
            .op(UNFRAME).op(RET).done()
    } else {
        Asm::new()
            .op(FRAME).op(movz(0, 0, 0)).bl(func(1))
            .op(sub_imm(SP, SP, 16)).op(store(0, SP, 0))
            .text(0, "total %llu\n").bl(Target::Import(Import::Printf))
            .op(add_imm(SP, SP, 16)).op(UNFRAME).op(RET).done()
    };
    let mut funcs = vec![main];
    for n in 1..count {
        let mut a = Asm::new().op(FRAME).op(movz(1, n, 0)).op(add(0, 0, 1)).addr(2, Target::FnLine).op(load32(3, 2)).op(add(0, 0, 3));
        // Filler with the usual mix of relocations; the calls are skipped.
        while a.0.code.arm64().len() + 14 < words {
            a = a.text(4, "some text").op(SKIP).bl(func(count - 1));
            for _ in 0..5 {
                a = a.op(NOP);
            }
        }
        if n + 1 < count {
            a = a.bl(func(n + 1));
        }
        funcs.push(a.op(UNFRAME).op(RET).done());
    }
    Owned::new(start(), funcs)
}

/// What `large(count, _)` prints.
pub fn large_output(count: u64) -> String {
    format!("total {}\n", (1..count).map(|n| n + n * 10 + 1).sum::<u64>())
}
