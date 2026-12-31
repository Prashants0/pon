//! Direct PE32+ executable writer for Windows on x86-64 and ARM64 (`x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`).
//!
//! Produces a self-contained console PE32+ binary importing only from `kernel32.dll`
//! and `ucrtbase.dll` (present on all Windows 10/11 and Windows Server 2019+), with
//! `HIGH_ENTROPY_VA | DYNAMIC_BASE | NX_COMPAT`, deterministic headers (`TimeDateStamp = 0`),
//! and base relocations (`IMAGE_REL_BASED_DIR64`) for table links.
//!
//! Section layout (RVAs match `Layout` from 0x1000 on 1:1):
//! - `.text`  (`RVA 0x1000 .. l.got`): RX code, functions around those of the system, constants, unwind table
//! - `.rdata` (`RVA l.got .. l.writable`): RO addresses of those of the system + constant tables
//! - `.data`  (`RVA l.writable .. l.total + heap`): RW tables/statics, `WIN_STATE`, zeros of the heap
//! - `.idata` (next page): RO names of what is imported
//! - `.rsrc`  (next page): RO manifest
//! - `.pdata` (next page): RO frames of functions, see `frames` and `frames_arm64`; on ARM64 `.xdata` comes before it
//! - `.reloc` (next page, omitted if `l.links()` is empty): `IMAGE_REL_BASED_DIR64` base relocations
use crate::layout::{Layout, MAX_SIZE};
use tovi_ir::{Arch, CompiledFn, Import, Platform, Program, WinFn};

const IMAGE_BASE: u64 = 0x0000_0001_4000_0000;
const SECT_ALIGN: usize = 0x1000;
const FILE_ALIGN: usize = 0x200;
const HEADERS_SIZE: usize = 0x400; // 1024 bytes: DOS(64) + PE(4) + COFF(20) + Opt(240) + up to 7*40 = 608 <= 1024

struct Out(Vec<u8>);
impl Out {
    fn u16(&mut self, v: u16) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn u32(&mut self, v: u32) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn u64(&mut self, v: u64) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn align(&mut self, a: usize) {
        let rem = self.0.len() % a;
        if rem != 0 {
            self.0.resize(self.0.len() + (a - rem), 0);
        }
    }
}

struct Section {
    name: [u8; 8],
    rva: u32,
    vsize: u32,
    raw: Vec<u8>,
    chars: u32,
}

/// Says that this program knows Windows 10, that all text in functions of the system ending in `A` and in
/// ucrtbase.dll is UTF-8, and that paths may be longer than 260 characters.
const MANIFEST: &[u8] = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility><application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage><longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware></windowsSettings></application></assembly>
"#;

/// The section `.rsrc` at `rva`: type 24 (manifest), number 1, language 1033, each a directory with one entry.
fn resources(rva: usize) -> Vec<u8> {
    let mut o = Out(vec![]);
    for (k, id) in [24, 1, 1033].into_iter().enumerate() {
        o.u32(0); // Characteristics
        o.u32(0); // TimeDateStamp
        o.u32(0); // version
        o.u16(0); // entries with a name
        o.u16(1); // entries with a number
        o.u32(id);
        o.u32(if k < 2 { 0x8000_0000 | (k as u32 + 1) * 24 } else { 72 });
    }
    o.u32(rva as u32 + 88);
    o.u32(MANIFEST.len() as u32);
    o.u32(0); // code page
    o.u32(0);
    debug_assert_eq!(o.0.len(), 88);
    o.0.extend_from_slice(MANIFEST);
    o.0
}

/// `push rbp; mov rbp, rsp`, with which every frame of ours begins.
const FRAME: [u8; 4] = [0x55, 0x48, 0x89, 0xE5];

/// The section `.pdata`, and how many bytes of it are the table of functions: with that the system finds its way from
/// frame to frame, for debuggers and when something fails. A function that is not in the table has no frame.
///
/// With a frame, `rbp` tells where that ends, so all of ours are described alike, in 8 bytes. That says nothing of the
/// other registers that a function saves: above `Start` nobody wants them back. The functions around those of the system
/// have only pushes and a `sub`, which are described one by one.
fn frames(rva: usize, codes: &[(usize, &CompiledFn)]) -> (Vec<u8>, usize) {
    let mut table: Vec<[usize; 3]> = vec![];
    // Version 1, the size of the beginning, two steps, `rbp`: [4] rbp = rsp, [1] push rbp
    let mut kinds: Vec<Vec<u8>> = vec![vec![1, 4, 2, 5, 4, 3, 1, 0x50]];
    for &(at, of) in codes {
        let code = of.code.x64();
        if !of.frames.is_empty() {
            for (k, &(from, to)) in of.frames.iter().enumerate() {
                let next = of.frames.get(k + 1).map_or(code.len(), |f| f.0 as usize);
                table.push([at + from as usize, at + next.min(to as usize), 0]);
            }
            continue
        }
        if code.starts_with(&FRAME) { table.push([at, at + code.len(), 0]); continue }
        let mut steps: Vec<u16> = vec![];
        let mut n = 0;
        loop {
            let long = (code.get(n) == Some(&0x41)) as usize;
            let Some(r) = code.get(n + long).filter(|&&b| b & 0xF8 == 0x50) else { break };
            n += long + 1;
            steps.push(n as u16 | ((r & 7) as u16 + 8 * long as u16) << 12);
        }
        let size = match code[n..] {
            [0x48, 0x83, 0xEC, b, ..] => { n += 4; b as usize }
            [0x48, 0x81, 0xEC, a, b, c, d, ..] => { n += 7; u32::from_le_bytes([a, b, c, d]) as usize }
            _ => 0,
        };
        if size > 128 { steps.push((size / 8) as u16); steps.push(n as u16 | 1 << 8); }
        else if size > 0 { steps.push(n as u16 | 2 << 8 | ((size / 8 - 1) as u16) << 12); }
        if steps.is_empty() { continue }
        let mut kind = vec![1, n as u8, steps.len() as u8, 0];
        // From the last to the first
        for s in steps.iter().rev() { kind.extend_from_slice(&s.to_le_bytes()) }
        kind.resize(kind.len().next_multiple_of(4), 0);
        let k = kinds.iter().position(|k| *k == kind).unwrap_or_else(|| { kinds.push(kind); kinds.len() - 1 });
        table.push([at, at + code.len(), k]);
    }
    let size = 12 * table.len();
    let mut at = rva + size;
    let places: Vec<usize> = kinds.iter().map(|k| { at += k.len(); at - k.len() }).collect();
    let mut o = Out(Vec::with_capacity(at - rva));
    for [from, to, kind] in table { for v in [from, to, places[kind]] { o.u32(v as u32) } }
    for k in kinds { o.0.extend_from_slice(&k) }
    (o.0, size)
}

/// How one instruction of a prologue changes what the system must undo, as unwind codes of ARM64 (Microsoft: "ARM64
/// exception handling"). None for what is no part of a prologue. A register that the codes have no word for is not
/// told (`nop`): then only sp, x29 and the address to return to are found again, which is all that a walk needs.
fn step(w: u32, x16: Option<u32>) -> Option<Vec<u8>> {
    const NOP: u8 = 0xE3;
    let (a, b) = (w & 31, w >> 10 & 31);
    // Bytes of a pair, from sp.
    let pair = ((w >> 15 & 0x7F) as i32) << 25 >> 22;
    let alloc = |n: u32| -> Vec<u8> {
        let n = n / 16;
        if n < 32 { vec![n as u8] } else if n < 1 << 11 { vec![0xC0 | (n >> 8) as u8, n as u8] } else { vec![0xE0, (n >> 16) as u8, (n >> 8) as u8, n as u8] }
    };
    // Two bytes: the code, a register counted from the first that is kept, and 6 bits.
    let two = |code: u8, r: u32, z: i32| vec![code | (r >> 2) as u8, ((r & 3) << 6) as u8 | z as u8];
    Some(match w & 0xFFC0_03E0 {
        // stp a, b, [sp, -n]!
        0xA980_03E0 if pair < 0 => match (a, b) {
            (29, 30) => vec![0x80 | (-pair / 8 - 1) as u8],
            (19..=27, _) if b == a + 1 => two(0xCC, a - 19, -pair / 8 - 1),
            (19..=28, 31) if pair >= -256 => vec![0xD4 | ((a - 19) >> 3) as u8, (((a - 19) & 7) << 5) as u8 | (-pair / 8 - 1) as u8],
            _ => alloc(-pair as u32),
        },
        // stp da, db, [sp, -n]!
        0x6D80_03E0 if pair < 0 => if (8..=14).contains(&a) && b == a + 1 { two(0xDA, a - 8, -pair / 8 - 1) } else { alloc(-pair as u32) },
        // stp a, b, [sp, n]
        0xA900_03E0 if pair >= 0 => match (a, b) {
            (29, 30) => vec![0x40 | (pair / 8) as u8],
            (19..=27, _) if b == a + 1 => two(0xC8, a - 19, pair / 8),
            (19..=28, 31) => two(0xD0, a - 19, pair / 8),
            _ => vec![NOP],
        },
        // stp da, db, [sp, n]
        0x6D00_03E0 if pair >= 0 => if (8..=14).contains(&a) && b == a + 1 { two(0xD8, a - 8, pair / 8) } else { vec![NOP] },
        // str a, [sp, n], also of the zero register, which only touches the page
        0xF900_03E0 => if (19..=28).contains(&a) && w >> 10 & 0xFFF < 64 { two(0xD0, a - 19, (w >> 10 & 63) as i32) } else { vec![NOP] },
        // str da, [sp, n]
        0xFD00_03E0 => if (8..=15).contains(&a) && w >> 10 & 0xFFF < 64 { two(0xDC, a - 8, (w >> 10 & 63) as i32) } else { vec![NOP] },
        // ldr xzr, [sp]
        0xF940_03E0 if w == 0xF940_03FF => vec![NOP],
        // sub sp, sp, n, also in steps of 4096
        0xD100_03E0 | 0xD140_03E0 if a == 31 => {
            let n = (w >> 10 & 0xFFF) << if w & 0x40_0000 != 0 { 12 } else { 0 };
            // One that stands in the loop over pages: all turns at once.
            let n = n * x16.unwrap_or(1);
            if n % 16 != 0 || n >= 1 << 28 { return None }
            alloc(n)
        }
        _ => match w {
            // mov x29, sp
            0x9100_03FD => vec![0xE1],
            // str da, [sp, -n]!
            _ if w & 0xFFE0_0FE0 == 0xFC00_0FE0 && w & 0x10_0000 != 0 => {
                let n = 512 - (w >> 12 & 0x1FF) as i32;
                if (8..=15).contains(&a) && n <= 256 { vec![0xDE, ((a - 8) << 5) as u8 | (n / 8 - 1) as u8] } else { alloc(n as u32) }
            }
            _ => return None,
        },
    })
}

/// Does this instruction begin a prologue? It moves sp downwards.
fn begins(w: u32) -> bool {
    let pre = (w >> 15 & 0x40) != 0;
    matches!(w & 0xFFC0_03E0, 0xA980_03E0 | 0x6D80_03E0) && pre || matches!(w & 0xFFC0_03FF, 0xD100_03FF | 0xD140_03FF)
        || w & 0xFFF0_0FE0 == 0xFC10_0FE0
}

/// The unwind codes of the prologue that `code` begins with, each instruction's own, in the order of the instructions.
fn prologue(code: &[u32]) -> Vec<Vec<u8>> {
    let mut steps: Vec<Vec<u8>> = vec![];
    let mut k = 0;
    while k < code.len() && steps.iter().map(|s| s.len()).sum::<usize>() < 100 {
        // The loop that touches many pages: movz w16, pages; sub sp, sp, 4096; str xzr, [sp]; subs x16, x16, 1; b.ne
        // to the `sub`. While it runs, nobody can tell where sp is: the codes say where it is afterwards.
        if let [m, sub, 0xF900_03FF, 0xF100_0610, 0x54FF_FFA1, ..] = code[k..] && m & 0xFFE0_001F == 0x5280_0010 && sub == 0xD140_07FF {
            let Some(all) = step(sub, Some(m >> 5 & 0xFFFF)) else { break };
            steps.extend([vec![0xE3], all, vec![0xE3], vec![0xE3], vec![0xE3]]);
            k += 5;
            continue
        }
        let Some(s) = step(code[k], None) else { break };
        steps.push(s);
        k += 1;
    }
    steps
}

/// The unwind code of an instruction that gives back what one of a prologue took: `step` of that one.
fn restore(w: u32) -> Option<Vec<u8>> {
    let twin = match w & 0xFFC0_03E0 {
        // ldp a, b, [sp], n: stp a, b, [sp, -n]!
        0xA8C0_03E0 | 0x6CC0_03E0 => w & !0x007F_8000 ^ 0x0100_0000 | (0u32.wrapping_sub(w >> 15 & 0x7F) & 0x7F) << 15,
        // ldp a, b, [sp, n] and ldr a, [sp, n]
        0xA940_03E0 | 0x6D40_03E0 | 0xF940_03E0 | 0xFD40_03E0 if w != 0xF940_03FF => w & !0x40_0000,
        // add sp, sp, n
        0x9100_03E0 | 0x9140_03E0 if w & 31 == 31 => w | 0x4000_0000,
        _ => match w {
            // mov sp, x29
            0x9100_03BF => return Some(vec![0xE1]),
            // ldr da, [sp], n: str da, [sp, -n]!
            _ if w & 0xFFE0_0FE0 == 0xFC40_07E0 && w & 0x10_0000 == 0 => 0xFC00_0FE0 | (0u32.wrapping_sub(w >> 12 & 0x1FF) & 0x1FF) << 12 | w & 31,
            _ => return None,
        },
    };
    step(twin, None)
}

/// The ends of a function with the prologue `steps` in `code`: where each begins to give the frame back, and the unwind
/// codes of its instructions in their order. An end is what gives back all of the frame right before a return or a
/// jump: its last instruction undoes the first of the prologue, and each of its instructions one of the prologue,
/// but that sp may come from x29.
fn epilogues(code: &[u32], steps: &[Vec<u8>]) -> Vec<(usize, Vec<u8>)> {
    let mut all = vec![];
    for k in 1..code.len() {
        // ret, br or b
        if !(code[k] & 0xFFFF_FC1F == 0xD65F_0000 || code[k] & 0xFFFF_FC1F == 0xD61F_0000 || code[k] >> 26 == 5) { continue }
        if restore(code[k - 1]).as_ref() != steps.first() { continue }
        let mut from = k;
        let mut codes = vec![];
        while from > 0 && let Some(c) = restore(code[from - 1]) && (steps.contains(&c) || c == [0xE1] || code[from - 1] & 0xFF80_03FF == 0x9100_03FF) {
            codes.splice(0..0, c);
            from -= 1;
        }
        all.push((from, codes));
    }
    all
}

/// For ARM64: the records, which stand in a section `.xdata` of their own at `rva`, and the table of functions for
/// `.pdata`. Tools that read programs take everything in `.pdata` for the table.
///
/// A function gets a record from the first instruction that moves sp: before that it has no frame, and the address
/// to return to is in x30, which is what the system assumes without a record. A record has the codes of the
/// prologue, last instruction first. After `mov x29, sp` they find the frame from x29, whatever sp is.
/// Then come the codes of each end of the function (`epilogues`), so that a walk which starts inside one knows what
/// is given back already.
fn frames_arm64(rva: usize, codes: &[(usize, &CompiledFn)]) -> Result<(Vec<u8>, Vec<u8>), String> {
    // The most that a record can describe, in instructions.
    const MOST: usize = (1 << 18) - 1;
    // Where a function with a frame begins, and its record.
    let mut table: Vec<(usize, Vec<u8>)> = vec![];
    for &(at, of) in codes {
        let code = of.code.arm64();
        let mut from = 0;
        while let Some(start) = (from..code.len()).find(|&k| begins(code[k])) {
            let steps = prologue(&code[start..]);
            if steps.is_empty() { return Err(format!("a frame at {:#x} that cannot be described", at + 4 * start)) }
            // A routine may have another frame further on.
            let end = (start + steps.len()..code.len()).find(|&k| code[k] & 0xFFC0_7FFF == 0xA980_7BFD).unwrap_or(code.len());
            let mut undo: Vec<u8> = steps.iter().rev().flatten().copied().collect();
            undo.push(0xE4);
            let ends = epilogues(&code[start..end], &steps);
            for (n, part) in (start..end).step_by(MOST).enumerate() {
                // What comes after the first million bytes has the same frame and no prologue of its own.
                let mut bytes = if n == 0 { vec![] } else { vec![0xE5] };
                bytes.extend_from_slice(&undo);
                let len = (end - part).min(MOST);
                // The ends in this part: where each begins, and where its codes stand. Ends that are the same share them.
                let mut scopes: Vec<u32> = vec![];
                let mut known: Vec<(&[u8], usize)> = vec![];
                for (from, codes) in &ends {
                    let Some(from) = (start + from).checked_sub(part).filter(|&f| f < len) else { continue };
                    let index = match known.iter().find(|k| k.0 == codes.as_slice()) {
                        Some(k) => k.1,
                        None => {
                            known.push((codes.as_slice(), bytes.len()));
                            bytes.extend_from_slice(codes);
                            bytes.push(0xE4);
                            bytes.len() - codes.len() - 1
                        }
                    };
                    scopes.push((from | index << 22) as u32);
                }
                bytes.resize(bytes.len().next_multiple_of(4), 0xE3);
                // More than a record has room for: then it tells the prologue only, as a walk from inside the body needs it.
                if bytes.len() > 1020 || scopes.len() > 0xFFFF {
                    scopes.clear();
                    bytes.truncate(usize::from(n != 0) + undo.len());
                    bytes.resize(bytes.len().next_multiple_of(4), 0xE3);
                }
                let (count, words) = (scopes.len(), bytes.len() / 4);
                let mut record = Out(vec![]);
                if count < 32 && words < 32 { record.u32((len | count << 22 | words << 27) as u32) } else { record.u32(len as u32); record.u32((count | words << 16) as u32) }
                for scope in scopes { record.u32(scope) }
                record.0.extend_from_slice(&bytes);
                table.push((at + 4 * part, record.0));
            }
            from = end;
        }
    }
    table.sort_by_key(|t| t.0);
    let mut o = Out(Vec::with_capacity(8 * table.len()));
    let mut records = Out(vec![]);
    let mut places: std::collections::HashMap<&[u8], usize> = Default::default();
    for (at, record) in &table {
        let place = *places.entry(record.as_slice()).or_insert_with(|| { records.0.extend_from_slice(record); rva + records.0.len() - record.len() });
        o.u32(*at as u32);
        o.u32(place as u32);
    }
    Ok((records.0, o.0))
}

/// Link `p` as a Windows x86-64 console PE32+ executable. `shims`: `tovi_codegen::shims_for`.
pub fn pe_x64(p: &Program, shims: &[(Import, CompiledFn)]) -> Result<Vec<u8>, String> { pe(p, shims, Platform::WinX64) }

/// The same for Windows on ARM64.
pub fn pe_arm64(p: &Program, shims: &[(Import, CompiledFn)]) -> Result<Vec<u8>, String> { pe(p, shims, Platform::WinArm64) }

/// Link `p` as a console PE32+ executable for `platform`, one of Windows.
pub fn pe(p: &Program, shims: &[(Import, CompiledFn)], platform: Platform) -> Result<Vec<u8>, String> {
    let arm = platform.arch() == Arch::Arm64;
    let l = Layout::with_shims(p, SECT_ALIGN, platform, shims)?;
    let heap_aligned = l.heap.next_multiple_of(65536);
    let too_big = || format!("program is too large: more than {MAX_SIZE} bytes");
    if l.total + heap_aligned >= MAX_SIZE { return Err(too_big()) }

    // Emit Layout image into [0..l.total] (indices == RVAs).
    let mut mem = vec![0u8; l.total];
    l.emit(&mut mem)?;

    // Convert 64-bit table links from RVAs to preferred virtual addresses (IMAGE_BASE + RVA)
    // and collect them for `.reloc` so ASLR relocates them cleanly.
    let links = l.links();
    for &at in &links {
        let off = at as usize;
        let rva = u64::from_le_bytes(mem[off..off + 8].try_into().unwrap());
        mem[off..off + 8].copy_from_slice(&(IMAGE_BASE.wrapping_add(rva)).to_le_bytes());
    }

    // Build `.idata` placed after `.data` (+ BSS heap).
    let data_vsize = (l.total - l.writable) + heap_aligned;
    let idata_rva = (l.writable + data_vsize).next_multiple_of(SECT_ALIGN);

    // Lay out `.idata`:
    //   1. Import Directory Table: (groups.len() + 1) * 20 bytes
    //   2. ILT arrays (OriginalFirstThunk), 8-byte aligned: (count + 1) * 8 per group
    //   3. DLL name strings (NUL-terminated)
    //   4. IMAGE_IMPORT_BY_NAME entries (2-byte aligned: u16 hint=0 + ASCII name + NUL)
    let groups: Vec<(&str, &[WinFn])> = l.win.chunk_by(|a, b| a.dll == b.dll).map(|g| (g[0].dll.file(), g)).collect();
    let idt_size = (groups.len() + 1) * 20;
    let mut idata = Out(vec![0u8; idt_size]);
    idata.align(8);
    let mut tables = vec![];
    for (_, fns) in &groups {
        tables.push(idata.0.len());
        idata.0.resize(idata.0.len() + (fns.len() + 1) * 8, 0);
    }
    for (g, (dll, fns)) in groups.iter().enumerate() {
        let name = (idata_rva + idata.0.len()) as u32;
        idata.0.extend_from_slice(dll.as_bytes());
        idata.0.push(0);
        // Write IMAGE_IMPORT_DESCRIPTOR; TimeDateStamp and ForwarderChain stay 0.
        let first = l.win_at(fns[0]).unwrap();
        for (at, v) in [(0, (idata_rva + tables[g]) as u32), (12, name), (16, first as u32)] {
            idata.0[g * 20 + at..][..4].copy_from_slice(&v.to_le_bytes());
        }
        for (k, f) in fns.iter().enumerate() {
            idata.align(2);
            let hint = ((idata_rva + idata.0.len()) as u64).to_le_bytes();
            idata.u16(0);
            idata.0.extend_from_slice(f.name.as_bytes());
            idata.0.push(0);
            // The same in both tables; the loader replaces that at `got` by the address.
            idata.0[tables[g] + k * 8..][..8].copy_from_slice(&hint);
            mem[l.win_at(*f).unwrap()..][..8].copy_from_slice(&hint);
        }
    }

    // Build `.reloc` (`IMAGE_REL_BASED_DIR64` = 0xA) if there are any 64-bit table links.
    let mut reloc = Out(Vec::new());
    let mut idx = 0usize;
    while idx < links.len() {
        let page = links[idx] & !0xFFF;
        let block_start = reloc.0.len();
        reloc.u32(page);
        reloc.u32(0); // SizeOfBlock placeholder
        while idx < links.len() && (links[idx] & !0xFFF) == page {
            let entry = (0xAu16 << 12) | ((links[idx] & 0xFFF) as u16);
            reloc.u16(entry);
            idx += 1;
        }
        reloc.align(4);
        let block_size = (reloc.0.len() - block_start) as u32;
        reloc.0[block_start + 4..block_start + 8].copy_from_slice(&block_size.to_le_bytes());
    }

    // Assemble sections.
    let mut sections: Vec<Section> = Vec::with_capacity(8);
    let text_len = l.got - SECT_ALIGN;
    sections.push(Section {
        name: *b".text\0\0\0",
        rva: SECT_ALIGN as u32,
        vsize: text_len as u32,
        raw: mem[SECT_ALIGN..l.got].to_vec(),
        chars: 0x6000_0020, // CNT_CODE | MEM_EXECUTE | MEM_READ
    });
    let rdata_len = l.writable - l.got;
    sections.push(Section {
        name: *b".rdata\0\0",
        rva: l.got as u32,
        vsize: rdata_len as u32,
        raw: mem[l.got..l.writable].to_vec(),
        chars: 0x4000_0040, // CNT_INITIALIZED_DATA | MEM_READ
    });
    if data_vsize > 0 {
        sections.push(Section {
            name: *b".data\0\0\0",
            rva: l.writable as u32,
            vsize: data_vsize as u32,
            // The loader fills up with zeros.
            raw: { let d = &mem[l.writable..l.total]; d[..d.iter().rposition(|&b| b != 0).map_or(0, |n| n + 1)].to_vec() },
            chars: 0xC000_0040, // CNT_INITIALIZED_DATA | MEM_READ | MEM_WRITE
        });
    }
    let idata_vsize = idata.0.len();
    sections.push(Section {
        name: *b".idata\0\0",
        rva: idata_rva as u32,
        vsize: idata_vsize as u32,
        raw: idata.0,
        chars: 0x4000_0040, // CNT_INITIALIZED_DATA | MEM_READ
    });
    let rsrc_rva = (idata_rva + idata_vsize).next_multiple_of(SECT_ALIGN);
    let rsrc = resources(rsrc_rva);
    let rsrc_vsize = rsrc.len();
    sections.push(Section {
        name: *b".rsrc\0\0\0",
        rva: rsrc_rva as u32,
        vsize: rsrc_vsize as u32,
        raw: rsrc,
        chars: 0x4000_0040, // CNT_INITIALIZED_DATA | MEM_READ
    });
    let mut pdata_rva = (rsrc_rva + rsrc_vsize).next_multiple_of(SECT_ALIGN);
    let (pdata, frames_size) = if arm {
        let (records, table) = frames_arm64(pdata_rva, &l.codes())?;
        let size = records.len();
        sections.push(Section {
            name: *b".xdata\0\0",
            rva: pdata_rva as u32,
            vsize: size as u32,
            raw: records,
            chars: 0x4000_0040, // CNT_INITIALIZED_DATA | MEM_READ
        });
        pdata_rva = (pdata_rva + size).next_multiple_of(SECT_ALIGN);
        let size = table.len();
        (table, size)
    } else {
        frames(pdata_rva, &l.codes())
    };
    let pdata_vsize = pdata.len();
    sections.push(Section {
        name: *b".pdata\0\0",
        rva: pdata_rva as u32,
        vsize: pdata_vsize as u32,
        raw: pdata,
        chars: 0x4000_0040, // CNT_INITIALIZED_DATA | MEM_READ
    });
    let reloc_rva = (pdata_rva + pdata_vsize).next_multiple_of(SECT_ALIGN);
    let reloc_vsize = reloc.0.len();
    if reloc_vsize > 0 {
        sections.push(Section {
            name: *b".reloc\0\0",
            rva: reloc_rva as u32,
            vsize: reloc_vsize as u32,
            raw: reloc.0,
            chars: 0x4200_0040, // CNT_INITIALIZED_DATA | MEM_DISCARDABLE | MEM_READ
        });
    }

    let last = sections.last().unwrap();
    let size_of_image = ((last.rva as usize) + (last.vsize as usize)).next_multiple_of(SECT_ALIGN);
    if size_of_image >= MAX_SIZE { return Err(too_big()) }

    // Compute file offsets for each section payload.
    let mut file_off = HEADERS_SIZE;
    let mut raw_offs = Vec::with_capacity(sections.len());
    let mut raw_sizes = Vec::with_capacity(sections.len());
    for s in &sections {
        if s.raw.is_empty() {
            raw_offs.push(0u32);
            raw_sizes.push(0u32);
        } else {
            let sz = s.raw.len().next_multiple_of(FILE_ALIGN);
            raw_offs.push(file_off as u32);
            raw_sizes.push(sz as u32);
            file_off += sz;
        }
    }

    let mut pe = Out(Vec::with_capacity(file_off));

    // DOS Header (64 bytes)
    pe.0.extend_from_slice(b"MZ");
    pe.0.resize(0x3C, 0);
    pe.u32(0x40); // e_lfanew -> PE signature right after DOS header

    // PE signature (4 bytes)
    pe.0.extend_from_slice(b"PE\0\0");

    // COFF File Header (20 bytes)
    pe.u16(if arm { 0xAA64 } else { 0x8664 }); // Machine = ARM64 or AMD64
    pe.u16(sections.len() as u16); // NumberOfSections
    pe.u32(0);                     // TimeDateStamp (deterministic)
    pe.u32(0);                     // PointerToSymbolTable
    pe.u32(0);                     // NumberOfSymbols
    pe.u16(240);                   // SizeOfOptionalHeader (PE32+)
    pe.u16(0x0022);                // EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE

    // Optional Header PE32+ (240 bytes)
    pe.u16(0x020B);                // Magic = PE32+
    pe.0.extend_from_slice(&[0, 0]); // Linker version
    pe.u32(text_len.next_multiple_of(FILE_ALIGN) as u32); // SizeOfCode
    pe.u32(raw_sizes[1..].iter().sum()); // SizeOfInitializedData
    pe.u32(0);                     // SizeOfUninitializedData
    pe.u32(l.start as u32);        // AddressOfEntryPoint
    pe.u32(SECT_ALIGN as u32);     // BaseOfCode
    pe.u64(IMAGE_BASE);            // ImageBase
    pe.u32(SECT_ALIGN as u32);     // SectionAlignment
    pe.u32(FILE_ALIGN as u32);     // FileAlignment
    // Microsoft's linker writes 6.2 for ARM64, the first Windows that has it.
    pe.u16(6); pe.u16(if arm { 2 } else { 0 }); // Major/MinorOperatingSystemVersion
    pe.u16(0); pe.u16(0);          // Major/MinorImageVersion
    pe.u16(6); pe.u16(if arm { 2 } else { 0 }); // Major/MinorSubsystemVersion
    pe.u32(0);                     // Win32VersionValue
    pe.u32(size_of_image as u32);  // SizeOfImage
    pe.u32(HEADERS_SIZE as u32);   // SizeOfHeaders
    pe.u32(0);                     // CheckSum
    pe.u16(3);                     // Subsystem = WINDOWS_CUI
    pe.u16(0x8160);                // DllCharacteristics = HIGH_ENTROPY_VA | DYNAMIC_BASE | NX_COMPAT | TERMINAL_SERVER_AWARE
    // Programs of rustc have 1 MiB. Tovi's frames can be larger than those of rustc, and nothing is lost by
    // the size of Linux: the memory is only taken when it is used.
    pe.u64(0x0080_0000);           // SizeOfStackReserve (8 MiB)
    pe.u64(0x0001_0000);           // SizeOfStackCommit (64 KiB)
    pe.u64(0x0010_0000);           // SizeOfHeapReserve (1 MiB)
    pe.u64(0x0000_1000);           // SizeOfHeapCommit (4 KiB)
    pe.u32(0);                     // LoaderFlags
    pe.u32(16);                    // NumberOfRvaAndSizes

    // Data Directories (16 * 8 = 128 bytes)
    for dir in 0..16 {
        match dir {
            1 => { pe.u32(idata_rva as u32); pe.u32(idt_size as u32); } // Import Table
            2 => { pe.u32(rsrc_rva as u32); pe.u32(rsrc_vsize as u32); } // Resource Table
            3 => { pe.u32(pdata_rva as u32); pe.u32(frames_size as u32); } // Exception Table
            5 if reloc_vsize > 0 => { pe.u32(reloc_rva as u32); pe.u32(reloc_vsize as u32); } // Base Relocation Table
            12 => { pe.u32(l.got as u32); pe.u32((l.win.len() * 8 + 16) as u32); } // IAT
            _ => { pe.u32(0); pe.u32(0); }
        }
    }

    // Section Headers (40 bytes each)
    for (i, s) in sections.iter().enumerate() {
        pe.0.extend_from_slice(&s.name);
        pe.u32(s.vsize);
        pe.u32(s.rva);
        pe.u32(raw_sizes[i]);
        pe.u32(raw_offs[i]);
        pe.u32(0); // PointerToRelocations
        pe.u32(0); // PointerToLinenumbers
        pe.u16(0); // NumberOfRelocations
        pe.u16(0); // NumberOfLinenumbers
        pe.u32(s.chars);
    }
    assert!(pe.0.len() <= HEADERS_SIZE, "PE headers overflowed {HEADERS_SIZE} bytes");
    pe.0.resize(HEADERS_SIZE, 0);

    // Section payloads
    for (i, s) in sections.iter().enumerate() {
        if raw_sizes[i] > 0 {
            debug_assert_eq!(pe.0.len(), raw_offs[i] as usize);
            pe.0.extend_from_slice(&s.raw);
            pe.0.resize(raw_offs[i] as usize + raw_sizes[i] as usize, 0);
        }
    }
    Ok(pe.0)
}
