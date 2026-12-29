//! One layout and relocation routine for files and memory.
//!
//! Offsets count from a page-aligned start:
//!
//! ```text
//! base   runtime code, functions, import stubs, fn lines, file name, strings
//! got    (next 16 KB page) one 8-byte address per import
//! ```
use pon_ir::{CompiledFn, Import, Program, Reloc, RelocKind, Runtime, SymId, Target};
use std::sync::OnceLock;

pub const PAGE: usize = 16384;
const STUB_WORDS: usize = 3;
pub const STUB_SIZE: usize = STUB_WORDS * 4;
pub const GOT_SIZE: usize = Import::ALL.len() * 8;
/// Offsets are kept in 32 bits, and this is far below the 4 GB reach of `adrp`.
const MAX_SIZE: usize = 1 << 31;

pub struct Layout<'a> {
    p: &'a Program<'a>,
    /// Start of the code; also the first runtime routine.
    pub base: usize,
    /// Indexed by SymId: offset of the function, or 0 when undefined. An
    /// offset of 0 is possible only for the first thing laid out, which is
    /// always the Start routine.
    funcs: Vec<u32>,
    runtime: [Option<u32>; 6],
    pub start: usize,
    pub stubs: usize,
    /// End of the instructions, start of the constants.
    pub lines: usize,
    /// Indexed by SymId: position in `p.funcs` plus one, or 0. Built on first use.
    line_index: OnceLock<Vec<u32>>,
    file_name: usize,
    strings: usize,
    /// End of the constants.
    pub end: usize,
    pub got: usize,
}

fn runtime_index(r: Runtime) -> usize {
    match r {
        Runtime::Start => 0,
        Runtime::Panic => 1,
        Runtime::PanicBounds => 2,
        Runtime::PrintF64 => 3,
        Runtime::PanicBytes => 4,
        Runtime::FormatF64 => 5,
    }
}

/// Who holds a relocation; only for messages.
#[derive(Clone, Copy)]
enum Owner {
    Func(SymId),
    Runtime(Runtime),
}

impl std::fmt::Display for Owner {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Owner::Func(s) => write!(f, "function {}", s.0),
            Owner::Runtime(r) => write!(f, "runtime routine {r:?}"),
        }
    }
}

impl<'a> Layout<'a> {
    /// Place everything after `base`, a multiple of 4.
    pub fn new(p: &'a Program<'a>, base: usize) -> Result<Layout<'a>, String> {
        assert_eq!(base % 4, 0);
        let too_big = || format!("program is too large: more than {MAX_SIZE} bytes");

        // Start goes first, so that no function can have offset 0.
        let mut at = base;
        let mut runtime = [None; 6];
        for first in [true, false] {
            for (r, code) in p.runtime.iter().filter(|(r, _)| (*r == Runtime::Start) == first) {
                if runtime[runtime_index(*r)].replace(at as u32).is_some() {
                    return Err(format!("runtime routine {r:?} is defined twice"));
                }
                if code.code.is_empty() {
                    return Err(format!("runtime routine {r:?} has no code"));
                }
                at += code.code.len() * 4;
                if at > MAX_SIZE {
                    return Err(too_big());
                }
            }
        }
        let start = runtime[0].ok_or("runtime routine Start is missing")? as usize;

        let count = p.funcs.iter().map(|f| f.sym.0 as usize + 1).max().unwrap_or(0);
        let mut funcs = vec![0u32; count];
        let mut string_bytes = 0;
        for f in &p.funcs {
            let slot = &mut funcs[f.sym.0 as usize];
            if *slot != 0 {
                return Err(format!("function {} is defined twice", f.sym.0));
            }
            if f.code.code.is_empty() {
                return Err(format!("function {} has no code", f.sym.0));
            }
            *slot = at as u32;
            at += f.code.code.len() * 4;
            if at > MAX_SIZE {
                return Err(too_big());
            }
            string_bytes += strings_len(f.code);
        }
        string_bytes += p.runtime.iter().map(|(_, c)| strings_len(c)).sum::<usize>();

        let stubs = at;
        let lines = stubs + STUB_SIZE * Import::ALL.len();
        let file_name = lines + p.funcs.len() * 4;
        let strings = file_name + p.file_name.len() + 1;
        let end = strings + string_bytes;
        let got = end.next_multiple_of(PAGE);
        if got > MAX_SIZE {
            return Err(too_big());
        }
        let l = Layout { p, base, funcs, runtime, start, stubs, lines, line_index: OnceLock::new(), file_name, strings, end, got };
        l.func(p.main).ok_or_else(|| format!("main, function {}, is not defined", p.main.0))?;
        Ok(l)
    }

    pub fn func(&self, sym: SymId) -> Option<usize> {
        self.funcs.get(sym.0 as usize).filter(|&&o| o != 0).map(|&o| o as usize)
    }

    fn line_of(&self, sym: SymId) -> Option<usize> {
        let index = self.line_index.get_or_init(|| {
            let mut v = vec![0; self.funcs.len()];
            for (i, f) in self.p.funcs.iter().enumerate() {
                v[f.sym.0 as usize] = i as u32 + 1;
            }
            v
        });
        index.get(sym.0 as usize).filter(|&&i| i != 0).map(|&i| self.lines + (i as usize - 1) * 4)
    }

    pub fn runtime(&self, r: Runtime) -> Option<usize> {
        self.runtime[runtime_index(r)].map(|o| o as usize)
    }

    /// Write code, stubs and constants, relocated. `buf` starts at offset 0,
    /// reaches at least `end`, and is zero from `base` on. The import
    /// addresses at `got` are left to the caller.
    pub fn emit(&self, buf: &mut [u8]) -> Result<(), String> {
        let mut string = self.strings;
        let mut offsets = Vec::new();
        for (r, code) in self.p.runtime {
            let at = self.runtime[runtime_index(*r)].unwrap() as usize;
            self.emit_fn(buf, Owner::Runtime(*r), at, code, None, &mut string, &mut offsets)?;
        }
        let mut at = self.funcs_start();
        for (i, f) in self.p.funcs.iter().enumerate() {
            let line = self.lines + i * 4;
            buf[line..line + 4].copy_from_slice(&f.line.to_le_bytes());
            self.emit_fn(buf, Owner::Func(f.sym), at, f.code, Some(line), &mut string, &mut offsets)?;
            at += f.code.code.len() * 4;
        }
        debug_assert_eq!((at, string), (self.stubs, self.end));
        let name = self.p.file_name.as_bytes();
        buf[self.file_name..self.file_name + name.len()].copy_from_slice(name);

        for (i, import) in Import::ALL.into_iter().enumerate() {
            let (at, slot) = (self.stubs + i * STUB_SIZE, self.got + i * 8);
            let offset = ((slot % 4096 / 8) as u32) << 10;
            let stub = if import == Import::Stdout {
                [
                    patch(0x9000_0000, RelocKind::Page21, at, slot)?, // adrp x0, slot
                    0xf940_0000 | offset,                             // ldr x0, [x0, slot]
                    0xd65f_03c0,                                      // ret
                ]
            } else {
                [
                    patch(0x9000_0010, RelocKind::Page21, at, slot)?, // adrp x16, slot
                    0xf940_0210 | offset,                             // ldr x16, [x16, slot]
                    0xd61f_0200,                                      // br x16
                ]
            };
            write_words(&mut buf[at..], &stub);
        }
        Ok(())
    }

    fn funcs_start(&self) -> usize {
        self.base + self.p.runtime.iter().map(|(_, c)| c.code.len() * 4).sum::<usize>()
    }

    /// `offsets` is scratch space, reused to avoid an allocation per function.
    #[allow(clippy::too_many_arguments)]
    fn emit_fn(
        &self, buf: &mut [u8], owner: Owner, at: usize, f: &CompiledFn, line: Option<usize>,
        string: &mut usize, offsets: &mut Vec<usize>,
    ) -> Result<(), String> {
        offsets.clear();
        for s in &f.strs {
            offsets.push(*string);
            buf[*string..*string + s.len()].copy_from_slice(s);
            *string += s.len() + 1; // the terminator is already there
        }
        let code = &mut buf[at..at + f.code.len() * 4];
        write_words(code, &f.code);
        for r in &f.relocs {
            let fail = |why: String| format!("{owner}, relocation {r:?}: {why}");
            let i = r.at as usize * 4;
            let word = code.get_mut(i..i + 4).ok_or_else(|| fail("past the end of the code".into()))?;
            let target = self.resolve(r, line, offsets).map_err(fail)?;
            let old = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
            let new = patch(old, r.kind, at + i, target).map_err(fail)?;
            word.copy_from_slice(&new.to_le_bytes());
        }
        Ok(())
    }

    fn resolve(&self, r: &Reloc, line: Option<usize>, strings: &[usize]) -> Result<usize, String> {
        let is_code = match r.target {
            Target::Func(_) | Target::Main | Target::Import(_) | Target::Runtime(_) => true,
            Target::Str(_) | Target::FnLine | Target::FnLineOf(_) | Target::FileName => false,
        };
        if r.kind == RelocKind::Branch26 && !is_code {
            return Err("branch to data".into());
        }
        match r.target {
            Target::Func(s) => self.func(s).ok_or_else(|| format!("function {} is not defined", s.0)),
            Target::Main => Ok(self.func(self.p.main).unwrap()),
            Target::Import(i) => Ok(self.stubs + Import::index(i) * STUB_SIZE),
            Target::Runtime(x) => self.runtime(x).ok_or_else(|| format!("runtime routine {x:?} is not defined")),
            Target::Str(n) => {
                strings.get(n as usize).copied().ok_or_else(|| format!("only {} strings", strings.len()))
            }
            Target::FnLine => line.ok_or_else(|| "a runtime routine has no source line".into()),
            Target::FnLineOf(s) => self.line_of(s).ok_or_else(|| format!("function {} is not defined", s.0)),
            Target::FileName => Ok(self.file_name),
        }
    }
}

fn strings_len(f: &CompiledFn) -> usize {
    f.strs.iter().map(|s| s.len() + 1).sum()
}

fn write_words(out: &mut [u8], words: &[u32]) {
    #[cfg(target_endian = "little")]
    {
        // SAFETY: u32 slice bytes are initialized and aligned; little-endian matches ARM64.
        let src = unsafe { std::slice::from_raw_parts(words.as_ptr().cast::<u8>(), words.len() * 4) };
        out[..src.len()].copy_from_slice(src);
    }
    #[cfg(not(target_endian = "little"))]
    for (o, w) in out.chunks_exact_mut(4).zip(words) {
        o.copy_from_slice(&w.to_le_bytes());
    }
}

/// Fill the empty immediate of the instruction `word` at `at` so it refers to `target`.
fn patch(word: u32, kind: RelocKind, at: usize, target: usize) -> Result<u32, String> {
    // Checking the opcode turns a wrong index from the code generator into an
    // error instead of a corrupted program.
    let (mask, want, what) = match kind {
        RelocKind::Branch26 => (0x7fff_ffff, 0x1400_0000, "b or bl"),
        RelocKind::Page21 => (0xffff_ffe0, 0x9000_0000, "adrp"),
        RelocKind::PageOff12 => (0xffff_fc00, 0x9100_0000, "64-bit add"),
    };
    if word & mask != want {
        return Err(format!("instruction {word:#010x} is not {what} with an empty immediate"));
    }
    match kind {
        RelocKind::Branch26 => {
            let words = (target as i64 - at as i64) >> 2;
            if target % 4 != 0 || !(-(1 << 25)..1 << 25).contains(&words) {
                return Err(format!("branch from {at:#x} to {target:#x} is out of range (128 MB)"));
            }
            Ok(word | (words as u32 & 0x03ff_ffff))
        }
        RelocKind::Page21 => {
            let pages = (target >> 12) as i64 - (at >> 12) as i64;
            if !(-(1 << 20)..1 << 20).contains(&pages) {
                return Err(format!("adrp from {at:#x} to {target:#x} is out of range (4 GB)"));
            }
            let imm = pages as u32 & 0x1f_ffff;
            Ok(word | (imm & 3) << 29 | (imm >> 2) << 5)
        }
        RelocKind::PageOff12 => Ok(word | ((target & 0xfff) as u32) << 10),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RelocKind::*;

    #[test]
    fn branch_range_is_exact() {
        const MB128: usize = 128 << 20;
        let (b, bl) = (0x1400_0000, 0x9400_0000);
        assert_eq!(patch(bl, Branch26, 0x1000, 0x1004), Ok(0x9400_0001));
        assert_eq!(patch(b, Branch26, 0x1004, 0x1000), Ok(0x17ff_ffff));
        assert_eq!(patch(bl, Branch26, 0, MB128 - 4), Ok(0x95ff_ffff));
        assert!(patch(bl, Branch26, 0, MB128).is_err());
        assert_eq!(patch(bl, Branch26, MB128, 0), Ok(0x9600_0000));
        assert!(patch(bl, Branch26, MB128 + 4, 0).is_err());
        assert!(patch(bl, Branch26, 0, 2).is_err());
    }

    #[test]
    fn page_ranges_are_exact() {
        const GB4: usize = 4 << 30;
        assert_eq!(patch(0x9000_0000, Page21, 0xffc, 0x1000), Ok(0xb000_0000));
        assert_eq!(patch(0x9000_0003, Page21, 0x1000, 0xffc), Ok(0xf0ff_ffe3));
        assert!(patch(0x9000_0000, Page21, 0, GB4 - 1).is_ok());
        assert!(patch(0x9000_0000, Page21, 0, GB4).is_err());
        assert!(patch(0x9000_0000, Page21, GB4, 0).is_ok());
        assert!(patch(0x9000_0000, Page21, GB4 + 0x1000, 0).is_err());
        assert_eq!(patch(0x9100_0000, PageOff12, 0, 0x5fff), Ok(0x913f_fc00));
    }

    #[test]
    fn wrong_instructions_are_refused() {
        assert!(patch(0xd503_201f, Branch26, 0, 4).is_err()); // nop
        assert!(patch(0x9400_0001, Branch26, 0, 4).is_err()); // immediate not empty
        assert!(patch(0x1000_0000, Page21, 0, 4).is_err()); // adr
        assert!(patch(0x1100_0000, PageOff12, 0, 4).is_err()); // 32-bit add
    }
}
