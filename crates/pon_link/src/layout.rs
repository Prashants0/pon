//! One layout and relocation routine for files and memory.
//!
//! Offsets count from a page-aligned start:
//!
//! ```text
//! base   runtime code, functions, import stubs, fn lines, file name, strings
//! got    (next 16 KB page) one 8-byte address per import, then the tables of constants
//! total  (next page) the heap's state, zeros that are in no file: `HEAP_SIZE` bytes if the program has a heap
//! ```
//! Runtime routines and imports are only there if the program reaches them.
use pon_ir::{Arch, CFn, Code, CompiledFn, HEAP_SIZE, Import, Os, Platform, Program, Reloc, RelocKind, Runtime, SymId, Target};
use std::sync::OnceLock;

pub const PAGE: usize = 16384;
const STUB_WORDS: usize = 3;
pub const STUB_SIZE: usize = STUB_WORDS * 4;
/// Offsets are kept in 32 bits, and this is far below the 4 GB reach of `adrp`.
const MAX_SIZE: usize = 1 << 31;

// One sorted record per return address. In cleanup mode the top bit of a
// landing offset indicates a following line/column pair (images are < 2 GiB).
// In abort mode every entry has a position and there is no landing offset.
struct Site { pc: u32, pad: u32, caller: Option<pon_ir::Caller> }
const NO_PAD: u32 = 0x7fff_ffff;

pub struct Layout<'a> {
    p: &'a Program<'a>,
    pub platform: Platform,
    /// Start of the code; also the first runtime routine.
    pub base: usize,
    /// Offset of each function, or 0 when undefined. An offset of 0 is possible
    /// only for the first thing laid out, which is always the Start routine.
    funcs: BySym,
    runtime: [Option<u32>; Runtime::COUNT],
    pub start: usize,
    pub stubs: usize,
    stub_size: usize,
    fallback_count: usize,
    /// End of the instructions, start of the constants.
    pub lines: usize,
    /// Position in `p.funcs` plus one, or 0. Built on first use.
    line_index: OnceLock<BySym>,
    file_name: usize,
    strings: usize,
    unwind: usize,
    sites: Vec<Site>,
    /// End of the constants.
    pub end: usize,
    pub got: usize,
    /// Extra 8-byte GOT slot reserved for ELF `__libc_start_main` (0 on macOS / in-memory).
    extra_got: usize,
    /// Offset of the 8-byte `argv` slot on Linux (0 on macOS).
    pub argv: usize,
    /// The imports that something calls, in the order of `Import::ALL`. Each one in a file costs
    /// every start of the program 50,000 instructions.
    pub imports: Vec<Import>,
    /// Indexed by `Import::index`: position in `imports`.
    import_at: [u8; Import::COUNT],
    /// End of the tables, which is that of the last page of the program.
    pub total: usize,
    /// Writable tables follow the read-only pages. Offsets from writable,
    /// assigned in encounter order, independently of symbol numbering.
    pub writable: usize,
    statics: std::collections::BTreeMap<SymId, usize>,
    writable_tables: std::collections::BTreeMap<usize, usize>,
    /// Bytes for the heap's state after that, or 0.
    pub heap: usize,
}

/// A number for each function of a program, 0 at first. The front end counts what the source declares
/// from 0 and what it makes by itself from 2^31, so one list would have gigabytes between the two.
struct BySym([Vec<u32>; 2]);
impl BySym {
    fn new(p: &Program) -> BySym {
        let mut len = [0; 2];
        for f in &p.funcs {
            let (half, i) = BySym::place(f.sym);
            len[half] = len[half].max(i + 1);
        }
        BySym(len.map(|n| vec![0; n]))
    }
    fn place(sym: SymId) -> (usize, usize) { ((sym.0 >> 31) as usize, (sym.0 & (u32::MAX >> 1)) as usize) }
    /// None if it is 0.
    fn get(&self, sym: SymId) -> Option<usize> {
        let (half, i) = BySym::place(sym);
        self.0[half].get(i).filter(|&&n| n != 0).map(|&n| n as usize)
    }
    /// For a function of the program.
    fn slot(&mut self, sym: SymId) -> &mut u32 {
        let (half, i) = BySym::place(sym);
        &mut self.0[half][i]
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
    /// Place everything after `base`, a multiple of 4 (for macOS ARM64).
    pub fn new(p: &'a Program<'a>, base: usize) -> Result<Layout<'a>, String> {
        Layout::new_for(p, base, Platform::MacArm64)
    }

    /// Place everything after `base`, a multiple of 4, for `platform`.
    pub fn new_for(p: &'a Program<'a>, base: usize, platform: Platform) -> Result<Layout<'a>, String> {
        assert_eq!(base % 4, 0);
        let page = platform.page_size();
        let too_big = || format!("program is too large: more than {MAX_SIZE} bytes");

        let mut routines = [None; Runtime::COUNT];
        for (r, code) in p.runtime {
            if routines[*r as usize].replace(code).is_some() {
                return Err(format!("runtime routine {r:?} is defined twice"));
            }
            if code.code.is_empty() {
                return Err(format!("runtime routine {r:?} has no code"));
            }
            if let Some(rel) = code.relocs.iter().find(|rel| rel.target == Target::FnLine) {
                return Err(format!("runtime routine {r:?}, relocation {rel:?}: a runtime routine has no source line"));
            }
        }

        // Only what the program reaches gets a place: from the functions and Start, over routines to other
        // routines, imports and the heap's state.
        let (mut needed, mut used, mut heap) = ([false; Runtime::COUNT], [false; Import::COUNT], false);
        needed[Runtime::Start as usize] = true;
        // Start calls it, and the rest may rely on there being one import.
        used[Import::Setvbuf.index()] = true;
        let mut todo = vec![Runtime::Start];
        let mut reach = |code: &CompiledFn, todo: &mut Vec<Runtime>, used: &mut [bool]| {
            for rel in &code.relocs {
                match rel.target {
                    Target::Import(i) => used[i.index()] = true,
                    Target::Runtime(r) if !std::mem::replace(&mut needed[r as usize], true) => todo.push(r),
                    Target::Heap => heap = true,
                    _ => {}
                }
            }
        };
        for f in &p.funcs { reach(f.code, &mut todo, &mut used) }
        // In-memory launches already inherit sanitized descriptors from Rust.
        let sanitize = routines[Runtime::StartIo as usize].is_some()
            && (used[Import::C(CFn::Stdin).index()] || base != 0 && [CFn::Open, CFn::Openat, CFn::Opendir, CFn::Spawn, CFn::PosixSpawn, CFn::Pipe, CFn::Pipe2]
                .iter().any(|&f| used[Import::C(f).index()]));
        if sanitize { todo.push(Runtime::StartIo); }
        let system = [CFn::Realloc, CFn::Free].iter().any(|&f| used[Import::C(f).index()]);
        while let Some(r) = todo.pop() {
            if let Some(code) = routines[r as usize] { reach(code, &mut todo, &mut used) }
        }
        if sanitize { needed[Runtime::StartIo as usize] = true; }
        // The system cannot take back the blocks of ours.
        if heap && system { return Err("code of both tiers uses the heap".into()) }

        // Start goes first, so that no function can have offset 0.
        let mut at = base;
        let mut runtime = [None; Runtime::COUNT];
        let (mut string_bytes, mut table_bytes) = (0, 0);
        let mut statics = std::collections::BTreeMap::new();
        let mut writable_tables = std::collections::BTreeMap::new();
        let mut len = if pon_ir::cleanup() { 8usize } else { 0 };
        let mut tables_len = |code: &CompiledFn| {
            let mut bytes = 0;
            for t in &code.tables {
                let size = t.bytes.len().next_multiple_of(8);
                if t.writable.is_empty() { bytes += size; continue }
                // Use identity only for lookup. The first occurrence of each
                // symbol supplies its backing bytes, independent of addresses.
                writable_tables.entry(std::sync::Arc::as_ptr(t) as usize).or_insert_with(|| {
                    let align = t.writable.iter().map(|p| p.2 as usize).max().unwrap().max(8);
                    let at = len.next_multiple_of(align);
                    len = at + size;
                    for &(link, sym, _) in &t.writable {
                        let offset = u64::from_le_bytes(t.bytes[link as usize..][..8].try_into().unwrap());
                        statics.entry(sym).or_insert(at + offset as usize);
                    }
                    at
                });
            }
            bytes
        };
        for first in [true, false] {
            for (r, code) in p.runtime.iter().filter(|(r, _)| (*r == Runtime::Start) == first && needed[*r as usize]) {
                runtime[*r as usize] = Some(at as u32);
                at += code.code.byte_len();
                if at > MAX_SIZE {
                    return Err(too_big());
                }
                string_bytes += strings_len(code);
                table_bytes += tables_len(code);
            }
        }
        let imports: Vec<Import> = Import::ALL.into_iter().filter(|i| used[i.index()]).collect();
        let mut import_at = [0; Import::COUNT];
        for (k, i) in imports.iter().enumerate() { import_at[i.index()] = k as u8 }
        let entry = if sanitize { Runtime::StartIo } else { Runtime::Start };
        let start = runtime[entry as usize].ok_or("runtime routine Start is missing")? as usize;

        let mut funcs = BySym::new(p);
        for f in &p.funcs {
            let slot = funcs.slot(f.sym);
            if *slot != 0 {
                return Err(format!("function {} is defined twice", f.sym.0));
            }
            if f.code.code.is_empty() {
                return Err(format!("function {} has no code", f.sym.0));
            }
            *slot = at as u32;
            at += f.code.code.byte_len();
            if at > MAX_SIZE {
                return Err(too_big());
            }
            string_bytes += strings_len(f.code);
            table_bytes += tables_len(f.code);
        }

        let stubs = at;
        let fallback_count = if platform.os() == Os::Linux && base != 0 {
            imports.iter().filter(|i| i.linux_fast_version().is_some()).count()
        } else {
            0
        };
        let stub_size = if fallback_count > 0 {
            if platform.arch() == Arch::X64 { 20 } else { 16 }
        } else {
            STUB_SIZE
        };
        let lines = (stubs + stub_size * imports.len() + STUB_SIZE * fallback_count).next_multiple_of(4);
        let file_name = lines + p.funcs.len() * 4;
        let strings = file_name + p.file_name.len() + 1;
        let unwind = strings + string_bytes;
        let cleanup = pon_ir::cleanup();
        let mut sites = Vec::new();
        if cleanup {
            let entry = routines[Runtime::Start as usize].ok_or("missing start")?;
            let main = entry.relocs.iter().find(|r| r.target == Target::Main).ok_or("missing main boundary")?;
            let pc = runtime[Runtime::Start as usize].unwrap() + if platform.arch() == Arch::X64 { main.at + 4 } else { (main.at + 1) * 4 };
            sites.push(Site { pc, pad: 0, caller: None });
            // A failing write can also unwind through runtime print helpers.
            for (r, code) in p.runtime {
                let Some(base) = runtime[*r as usize] else { continue };
                for &(pc, pad) in &code.unwind {
                    let len = code.code.byte_len();
                    if pc == 0 || pc as usize > len || pad as usize >= len { return Err("invalid runtime unwind entry".into()) }
                    sites.push(Site { pc: base + pc, pad: base + pad, caller: None });
                }
            }
            sites.sort_unstable_by_key(|s| s.pc);
            if sites.windows(2).any(|w| w[0].pc == w[1].pc) { return Err("duplicate runtime return PC".into()) }
        }
        let mut positions = 0;
        for f in &p.funcs {
            if f.code.callers.is_empty() && !cleanup { continue }
            let base = funcs.get(f.sym).unwrap() as u32;
            let len = f.code.code.byte_len();
            let first = sites.len();
            if cleanup {
                for &(pc, pad) in &f.code.unwind {
                    if pc == 0 || pc as usize > len || pad as usize >= len { return Err("invalid unwind entry".into()) }
                    sites.push(Site { pc: base + pc, pad: base + pad, caller: None });
                }
            }
            sites[first..].sort_unstable_by_key(|s| s.pc);
            let pads = sites.len();
            for &caller in &f.code.callers {
                if caller.at == 0 || caller.at as usize > len { return Err("invalid caller entry".into()) }
                let pc = base + caller.at;
                if let Ok(i) = sites[first..pads].binary_search_by_key(&pc, |s| s.pc) {
                    if sites[first+i].caller.replace(caller).is_some() { return Err("duplicate caller entry".into()) }
                } else { sites.push(Site { pc, pad: NO_PAD, caller: Some(caller) }); }
                positions += 1;
            }
            sites[first..].sort_unstable_by_key(|s| s.pc);
            if sites[first..].windows(2).any(|w| w[0].pc == w[1].pc) { return Err("duplicate return PC".into()) }
        }
        let end = if sites.is_empty() && runtime[Runtime::FindSite as usize].is_none() { unwind } else {
            unwind.next_multiple_of(4) + 8 + sites.len() * (if cleanup { 8 } else { 4 }) + positions * 8
        };
        let got = end.next_multiple_of(page);
        // Reserve fallback math GOT slots + 8 bytes for __libc_start_main's GOT slot + 288 bytes (18 Elf64_Dyn entries)
        // for .dynamic inside [got..writable], so .dynamic is RW for glibc < 2.35 ld.so and read-only after PT_GNU_RELRO.
        let extra_got = if platform.os() == Os::Linux && base != 0 { fallback_count * 8 + 8 + 18 * 16 } else { 0 };
        let writable = (got + imports.len() * 8 + extra_got + table_bytes).next_multiple_of(page);
        let (argv, writable_len) = if platform.os() == Os::Linux {
            let slot = len.next_multiple_of(8);
            (writable + slot, slot + 8)
        } else {
            (0, len)
        };
        let total = writable + writable_len.next_multiple_of(page);
        if total > MAX_SIZE {
            return Err(too_big());
        }
        let heap = if heap { HEAP_SIZE } else { 0 };
        let l = Layout { p, platform, base, funcs, runtime, start, stubs, stub_size, fallback_count, lines, line_index: OnceLock::new(), file_name, strings, unwind, sites, end, got, extra_got, argv, imports, import_at, total, writable, statics, writable_tables, heap };
        l.func(p.main).ok_or_else(|| format!("main, function {}, is not defined", p.main.0))?;
        Ok(l)
    }

    pub fn func(&self, sym: SymId) -> Option<usize> {
        self.funcs.get(sym)
    }

    fn line_of(&self, sym: SymId) -> Option<usize> {
        let index = self.line_index.get_or_init(|| {
            let mut v = BySym::new(self.p);
            for (i, f) in self.p.funcs.iter().enumerate() {
                *v.slot(f.sym) = i as u32 + 1;
            }
            v
        });
        index.get(sym).map(|i| self.lines + (i - 1) * 4)
    }

    /// Number of baseline-version fallback GOT slots reserved for weak fast Linux math symbols.
    pub fn fallback_count(&self) -> usize {
        self.fallback_count
    }

    /// Where the tables of constants begin.
    pub fn tables(&self) -> usize {
        self.got + self.imports.len() * 8 + self.extra_got
    }

    pub fn runtime(&self, r: Runtime) -> Option<usize> {
        self.runtime[r as usize].map(|o| o as usize)
    }

    /// Those that have a place, in the order of `Program::runtime`.
    fn routines(&self) -> impl Iterator<Item = (Runtime, usize, &'a CompiledFn)> {
        self.p.runtime.iter().filter_map(|(r, code)| Some((*r, self.runtime(*r)?, code)))
    }

    /// Write code, stubs and constants, relocated. `buf` starts at offset 0,
    /// reaches at least `total`, and is zero from `base` on. The import
    /// addresses at `got` are left to the caller, as are those at `links`: they
    /// are offsets here.
    pub fn emit(&self, buf: &mut [u8]) -> Result<(), String> {
        let mut string = self.strings;
        let mut table = self.tables();
        let mut offsets = Vec::new();
        for (r, at, code) in self.routines() {
            self.emit_fn(buf, Owner::Runtime(r), at, code, None, &mut string, &mut table, &mut offsets)?;
        }
        let mut at = self.funcs_start();
        for (i, f) in self.p.funcs.iter().enumerate() {
            let line = self.lines + i * 4;
            buf[line..line + 4].copy_from_slice(&f.line.to_le_bytes());
            self.emit_fn(buf, Owner::Func(f.sym), at, f.code, Some(line), &mut string, &mut table, &mut offsets)?;
            at += f.code.code.byte_len();
        }
        debug_assert_eq!((at, string), (self.stubs, self.unwind));
        if self.end != self.unwind {
            let back = self.unwind.next_multiple_of(4);
            let mut words = buf[back..self.end].chunks_exact_mut(4);
            let mut push = |v: u32| words.next().unwrap().copy_from_slice(&v.to_le_bytes());
            push(back as u32);
            push(self.sites.len() as u32);
            for site in &self.sites {
                push(site.pc);
                if pon_ir::cleanup() { push(site.pad | ((site.caller.is_some() as u32) << 31)); }
                if let Some(c) = site.caller {
                    let line = self.line_of(c.func).ok_or("missing caller line")?;
                    let first = self.p.funcs[(line - self.lines) / 4].line;
                    push(first.checked_add(c.pos.line).ok_or("caller line overflow")?);
                    push(c.pos.col);
                }
            }
            debug_assert!(words.next().is_none());
        }
        let name = self.p.file_name.as_bytes();
        buf[self.file_name..self.file_name + name.len()].copy_from_slice(name);

        let mut fb_idx = 0usize;
        let fallback_got_base = self.got + self.imports.len() * 8;
        let fallback_stubs_base = self.stubs + self.imports.len() * self.stub_size;
        for (i, import) in self.imports.iter().enumerate() {
            let (at, slot) = (self.stubs + i * self.stub_size, self.got + i * 8);
            if self.platform.arch() == Arch::X64 {
                if self.fallback_count > 0 && import.linux_fast_version().is_some() {
                    let fb_stub = fallback_stubs_base + fb_idx * STUB_SIZE;
                    let fb_slot = fallback_got_base + fb_idx * 8;
                    let mut stub = [0x90u8; 20];
                    // mov r11, qword ptr [rip + disp32(slot)]
                    let d_slot = patch_x64(RelocKind::RipRel32, at + 3, slot)?;
                    stub[0..3].copy_from_slice(&[0x4C, 0x8B, 0x1D]);
                    stub[3..7].copy_from_slice(&d_slot.to_le_bytes());
                    // test r11, r11
                    stub[7..10].copy_from_slice(&[0x4D, 0x85, 0xDB]);
                    // jz rel32(fb_stub)
                    let d_fb = patch_x64(RelocKind::Disp32, at + 12, fb_stub)?;
                    stub[10..12].copy_from_slice(&[0x0F, 0x84]);
                    stub[12..16].copy_from_slice(&d_fb.to_le_bytes());
                    // jmp r11
                    stub[16..19].copy_from_slice(&[0x41, 0xFF, 0xE3]);
                    buf[at..at + 20].copy_from_slice(&stub);
                    let mut cold = [0xCCu8; STUB_SIZE];
                    let d_old = patch_x64(RelocKind::RipRel32, fb_stub + 2, fb_slot)?;
                    cold[0..2].copy_from_slice(&[0xFF, 0x25]);
                    cold[2..6].copy_from_slice(&d_old.to_le_bytes());
                    cold[6..8].copy_from_slice(&[0x0F, 0x0B]);
                    buf[fb_stub..fb_stub + STUB_SIZE].copy_from_slice(&cold);
                    fb_idx += 1;
                    continue;
                }
                let mut stub = [0xCCu8; STUB_SIZE];
                if *import == Import::C(CFn::Argv) && self.platform.os() == Os::Linux {
                    // lea rax, [rip + disp32]; ret
                    let d = patch_x64(RelocKind::RipRel32, at + 3, self.argv)?;
                    stub[0..3].copy_from_slice(&[0x48, 0x8D, 0x05]);
                    stub[3..7].copy_from_slice(&d.to_le_bytes());
                    stub[7] = 0xC3;
                } else if matches!(*import, Import::C(CFn::Stdin | CFn::Stdout))
                    || (matches!(*import, Import::C(CFn::Environ | CFn::ActionsCwdPtr)) && self.platform.os() == Os::Linux)
                {
                    // mov rax, qword ptr [rip + disp32]; ret
                    let d = patch_x64(RelocKind::RipRel32, at + 3, slot)?;
                    stub[0..3].copy_from_slice(&[0x48, 0x8B, 0x05]);
                    stub[3..7].copy_from_slice(&d.to_le_bytes());
                    stub[7] = 0xC3;
                } else {
                    // jmp qword ptr [rip + disp32]; ud2
                    let d = patch_x64(RelocKind::RipRel32, at + 2, slot)?;
                    stub[0..2].copy_from_slice(&[0xFF, 0x25]);
                    stub[2..6].copy_from_slice(&d.to_le_bytes());
                    stub[6..8].copy_from_slice(&[0x0F, 0x0B]);
                }
                buf[at..at + STUB_SIZE].copy_from_slice(&stub);
                if self.stub_size > STUB_SIZE {
                    buf[at + STUB_SIZE..at + self.stub_size].fill(0xCC);
                }
                continue;
            }
            let offset = ((slot % 4096 / 8) as u32) << 10;
            if self.fallback_count > 0 && import.linux_fast_version().is_some() {
                let fb_stub = fallback_stubs_base + fb_idx * STUB_SIZE;
                let fb_slot = fallback_got_base + fb_idx * 8;
                let fb_off = ((fb_slot % 4096 / 8) as u32) << 10;
                let cbz_words = ((fb_stub - (at + 8)) / 4) as u32;
                debug_assert!(cbz_words < (1 << 18));
                let main_stub = [
                    patch(0x9000_0010, RelocKind::Page21, at, slot)?, // adrp x16, fast_slot
                    0xf940_0210 | offset,                             // ldr x16, [x16, fast_slot]
                    0xb400_0010 | (cbz_words << 5),                   // cbz x16, fb_stub
                    0xd61f_0200,                                      // br x16
                ];
                write_words(&mut buf[at..], &main_stub);
                let cold_stub = [
                    patch(0x9000_0010, RelocKind::Page21, fb_stub, fb_slot)?, // adrp x16, old_slot
                    0xf940_0210 | fb_off,                                     // ldr x16, [x16, old_slot]
                    0xd61f_0200,                                              // br x16
                ];
                write_words(&mut buf[fb_stub..], &cold_stub);
                fb_idx += 1;
                continue;
            }
            let stub = if *import == Import::C(CFn::Argv) && self.platform.os() == Os::Linux {
                // Linux has no _NSGetArgv; return the address of our 8-byte `argv` slot.
                [
                    patch(0x9000_0000, RelocKind::Page21, at, self.argv)?,    // adrp x0, argv
                    patch(0x9100_0000, RelocKind::PageOff12, at + 4, self.argv)?, // add x0, x0, :lo12:argv
                    0xd65f_03c0,                                              // ret
                ]
            } else if matches!(*import, Import::C(CFn::Stdin | CFn::Stdout))
                || (matches!(*import, Import::C(CFn::Environ | CFn::ActionsCwdPtr)) && self.platform.os() == Os::Linux)
            {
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
            if self.stub_size == 16 {
                write_words(&mut buf[at + 12..], &[0xd503_201f]); // nop
            }
        }
        debug_assert_eq!(fb_idx, self.fallback_count);
        Ok(())
    }

    /// Where the tables have addresses of the program, in ascending order.
    pub fn links(&self) -> Vec<u32> {
        let (mut links, mut table) = (vec![], self.tables());
        let runtime = self.routines().map(|(_, _, code)| code);
        for t in runtime.chain(self.p.funcs.iter().map(|f| f.code)).flat_map(|code| &code.tables) {
            let at = self.table_at(t, table);
            let from = links.len();
            links.extend(t.links.iter().chain(t.funcs.iter().map(|f| &f.0)).map(|l| at as u32 + l));
            if !t.funcs.is_empty() { links[from..].sort_unstable() }
            if t.writable.is_empty() { table += t.bytes.len().next_multiple_of(8); }
        }
        if !self.statics.is_empty() { links.sort_unstable(); links.dedup() }
        links
    }

    fn funcs_start(&self) -> usize {
        self.base + self.routines().map(|(_, _, code)| code.code.byte_len()).sum::<usize>()
    }

    /// `offsets` is scratch space, reused to avoid an allocation per function.
    #[allow(clippy::too_many_arguments)]
    fn emit_fn(
        &self, buf: &mut [u8], owner: Owner, at: usize, f: &CompiledFn, line: Option<usize>,
        string: &mut usize, table: &mut usize, offsets: &mut Vec<usize>,
    ) -> Result<(), String> {
        let tables = *table;
        for t in &f.tables {
            let dest = self.table_at(t, *table);
            buf[dest..dest + t.bytes.len()].copy_from_slice(&t.bytes);
            for &l in &t.links {
                let word = &mut buf[dest + l as usize..][..8];
                let offset = u64::from_le_bytes((&*word).try_into().unwrap());
                word.copy_from_slice(&(dest as u64 + offset).to_le_bytes());
            }
            for &(l, sym, _) in &t.writable {
                let offset = self.writable + self.statics[&sym];
                buf[dest + l as usize..][..8].copy_from_slice(&(offset as u64).to_le_bytes());
            }
            for &(l, f) in &t.funcs {
                let to = self.func(f).ok_or_else(|| format!("{owner}: function {} in a table is not defined", f.0))?;
                buf[dest + l as usize..][..8].copy_from_slice(&(to as u64).to_le_bytes());
            }
            if t.writable.is_empty() { *table += t.bytes.len().next_multiple_of(8); }
        }
        offsets.clear();
        for s in &f.strs {
            offsets.push(*string);
            buf[*string..*string + s.len()].copy_from_slice(s);
            *string += s.len() + 1; // the terminator is already there
        }
        let code = &mut buf[at..at + f.code.byte_len()];
        match &f.code {
            Code::Arm64(words) => {
                write_words(code, words);
                for r in &f.relocs {
                    let fail = |why: String| format!("{owner}, relocation {r:?}: {why}");
                    let i = r.at as usize * 4;
                    let word = code.get_mut(i..i + 4).ok_or_else(|| fail("past the end of the code".into()))?;
                    let target = self.resolve(r, line, offsets, (tables, f)).map_err(fail)?;
                    let old = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
                    let new = patch(old, r.kind, at + i, target).map_err(fail)?;
                    word.copy_from_slice(&new.to_le_bytes());
                }
            }
            Code::X64(bytes) => {
                code.copy_from_slice(bytes);
                for r in &f.relocs {
                    let fail = |why: String| format!("{owner}, relocation {r:?}: {why}");
                    let i = r.at as usize;
                    let slot = code.get_mut(i..i + 4).ok_or_else(|| fail("past the end of the code".into()))?;
                    let target = self.resolve(r, line, offsets, (tables, f)).map_err(fail)?;
                    let disp = patch_x64(r.kind, at + i, target).map_err(fail)?;
                    slot.copy_from_slice(&disp.to_le_bytes());
                }
            }
        }
        Ok(())
    }

    fn table_at(&self, t: &std::sync::Arc<pon_ir::Table>, otherwise: usize) -> usize {
        if t.writable.is_empty() { otherwise } else { self.writable + self.writable_tables[&(std::sync::Arc::as_ptr(t) as usize)] }
    }

    fn resolve(&self, r: &Reloc, line: Option<usize>, strings: &[usize], tables: (usize, &CompiledFn)) -> Result<usize, String> {
        let is_code = match r.target {
            Target::Func(_) | Target::Main | Target::Import(_) | Target::Runtime(_) => true,
            Target::UnwindTable | Target::Panicking | Target::Str(_) | Target::Table(_) | Target::FnLine | Target::FnLineOf(_) | Target::FileName | Target::Heap | Target::Argv => false,
        };
        if matches!(r.kind, RelocKind::Branch26 | RelocKind::Disp32) && !is_code {
            return Err("branch to data".into());
        }
        match r.target {
            Target::Func(s) => self.func(s).ok_or_else(|| format!("function {} is not defined", s.0)),
            Target::Main => Ok(self.func(self.p.main).unwrap()),
            Target::Import(i) => Ok(self.stubs + self.import_at[i.index()] as usize * self.stub_size),
            Target::Runtime(x) => self.runtime(x).ok_or_else(|| format!("runtime routine {x:?} is not defined")),
            Target::Str(n) => {
                strings.get(n as usize).copied().ok_or_else(|| format!("only {} strings", strings.len()))
            }
            Target::Table(n) if n as usize >= tables.1.tables.len() => Err(format!("only {} tables", tables.1.tables.len())),
            Target::Table(n) => {
                let ts = &tables.1.tables;
                let offset = ts[..n as usize].iter().filter(|t| t.writable.is_empty()).map(|t| t.bytes.len().next_multiple_of(8)).sum::<usize>();
                Ok(self.table_at(&ts[n as usize], tables.0 + offset))
            }
            Target::FnLine => line.ok_or_else(|| "a runtime routine has no source line".into()),
            Target::FnLineOf(s) => self.line_of(s).ok_or_else(|| format!("function {} is not defined", s.0)),
            Target::FileName => Ok(self.file_name),
            Target::Heap if self.heap == 0 => Err("the program has no heap".into()),
            Target::Heap => Ok(self.total),
            Target::Argv if self.platform.os() != Os::Linux => Err("Target::Argv is only placed in Linux layout".into()),
            Target::Argv => Ok(self.argv),
            Target::UnwindTable => Ok(self.unwind.next_multiple_of(4)),
            Target::Panicking => Ok(self.writable),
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
pub(crate) fn patch(word: u32, kind: RelocKind, at: usize, target: usize) -> Result<u32, String> {
    // Checking the opcode turns a wrong index from the code generator into an
    // error instead of a corrupted program.
    let (mask, want, what) = match kind {
        RelocKind::Branch26 => (0x7fff_ffff, 0x1400_0000, "b or bl"),
        RelocKind::Page21 => (0xffff_ffe0, 0x9000_0000, "adrp"),
        RelocKind::PageOff12 => (0xffff_fc00, 0x9100_0000, "64-bit add"),
        RelocKind::Disp32 | RelocKind::RipRel32 => return Err(format!("{kind:?} relocation in ARM64 code")),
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
        RelocKind::Disp32 | RelocKind::RipRel32 => unreachable!(),
    }
}

/// Compute the 32-bit PC-relative displacement for an x86-64 relocation at `at` (relative to `at + 4`).
fn patch_x64(kind: RelocKind, at: usize, target: usize) -> Result<i32, String> {
    match kind {
        RelocKind::Disp32 | RelocKind::RipRel32 => {
            let delta = target as i64 - (at as i64 + 4);
            i32::try_from(delta).map_err(|_| format!("{kind:?} from {at:#x} to {target:#x} is out of range (2 GB)"))
        }
        _ => Err(format!("{kind:?} relocation in x86-64 code")),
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
    fn numbers_far_apart_take_little_memory() {
        let code = CompiledFn { code: Code::Arm64(vec![0]), ..Default::default() };
        let funcs = [3, 1 << 31 | 7].map(|s| pon_ir::ProgramFn { sym: SymId(s), line: 1, code: &code }).into();
        let mut n = BySym::new(&Program { file_name: "", funcs, runtime: &[], main: SymId(3) });
        assert_eq!([n.0[0].len(), n.0[1].len()], [4, 8]);
        *n.slot(SymId(1 << 31 | 7)) = 9;
        assert_eq!([3, 7, 1 << 31 | 7, 1 << 31 | 8, u32::MAX].map(|s| n.get(SymId(s))), [None, None, Some(9), None, None]);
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
