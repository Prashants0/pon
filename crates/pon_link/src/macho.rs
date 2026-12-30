//! Writes the executable file directly: no linker, no codesign.
//!
//! ```text
//! __TEXT        header, load commands, then everything `layout` places before the GOT
//! __DATA_CONST  the GOT and the tables of constants, whose addresses dyld fills in. With a heap it is
//!               called __DATA, stays writable and ends with the state of the heap, zeros that are not in the file:
//!               one more segment would cost every start 240,000 instructions
//! __LINKEDIT    chained fixups, symbols, indirect symbols, names, code signature
//! ```
use crate::layout::{DARWIN, Layout, STUB_SIZE};
use crate::sha256;
use pon_ir::{Arch, Platform, Program, Runtime};

const VM_BASE: u64 = 0x1_0000_0000;
/// Page size of the code signature; what Apple's linker uses.
const SIGN_PAGE: usize = 4096;

/// Lengths of the load commands, in file order.
const LOAD_COMMANDS: [usize; 13] = [72, 72 + 3 * 80, 72 + 2 * 80, 72, 16, 24, 80, 32, 24, 24, 24, 56, 16];
const HEADER_SIZE: usize = {
    let (mut sum, mut i) = (32, 0);
    while i < LOAD_COMMANDS.len() {
        sum += LOAD_COMMANDS[i];
        i += 1;
    }
    sum
};
const TEXT_START: usize = HEADER_SIZE.next_multiple_of(16);

/// Appends little-endian fields.
struct Out(Vec<u8>);
impl Out {
    fn u16s(&mut self, v: &[u16]) {
        v.iter().for_each(|x| self.0.extend_from_slice(&x.to_le_bytes()));
    }
    fn u32s(&mut self, v: &[u32]) {
        v.iter().for_each(|x| self.0.extend_from_slice(&x.to_le_bytes()));
    }
    fn u64s(&mut self, v: &[u64]) {
        v.iter().for_each(|x| self.0.extend_from_slice(&x.to_le_bytes()));
    }
    fn name16(&mut self, s: &str) {
        self.padded(s.as_bytes(), 16);
    }
    fn padded(&mut self, s: &[u8], len: usize) {
        self.0.extend_from_slice(s);
        self.0.resize(self.0.len() + len - s.len(), 0);
    }
    fn align(&mut self, to: usize) {
        self.0.resize(self.0.len().next_multiple_of(to), 0);
    }
}

/// A complete ad-hoc signed macOS executable. The same program always
/// gives the same bytes.
///
/// Write the result to a new file and rename it into place. The kernel
/// remembers a signature per file, so overwriting an executable in place can
/// make macOS kill every later run of it, even with valid contents.
pub fn macho(p: &Program) -> Result<Vec<u8>, String> {
    macho_for(p, None, DARWIN)
}

/// Like `macho`, but the symbols of the functions have these names, for profilers and
/// debuggers, instead of `_pon_fn_{p.funcs[i].sym.0}`.
pub fn macho_with_names(p: &Program, names: &[String]) -> Result<Vec<u8>, String> {
    assert_eq!(names.len(), p.funcs.len());
    macho_for(p, Some(names), DARWIN)
}

pub(crate) fn macho_for(p: &Program, fn_names: Option<&[String]>, platform: Platform) -> Result<Vec<u8>, String> {
    let l = Layout::new_for(p, TEXT_START, platform)?;
    let page = platform.page_size();
    let linkedit = l.total;
    let links = l.links();
    let imports = l.imports.len();

    let mut out = Out(Vec::with_capacity(4096 + p.funcs.len() * 32));
    let at = write_linkedit(&mut out, &l, p, fn_names, linkedit, &links);
    let identifier = identifier(p.files.first().copied().unwrap_or_default());
    let sign_at = linkedit + out.0.len();
    let sign_size = signature_size(&identifier, sign_at);
    let file_size = sign_at + sign_size;
    if u32::try_from(file_size).is_err() {
        return Err("program is too large for a Mach-O file".into());
    }

    let mut file = vec![0u8; file_size];
    file[linkedit..sign_at].copy_from_slice(&out.0);
    l.emit(&mut file)?;
    for i in 0..imports {
        // DYLD_CHAINED_PTR_64_OFFSET bind: import number, distance to the next in 4-byte units.
        let at = (l.got + i * 8) as u32;
        let next = if i + 1 < imports { 2 } else { next_link(page, at, links.first()) };
        let entry = 1u64 << 63 | next << 51 | i as u64;
        file[l.got + i * 8..][..8].copy_from_slice(&entry.to_le_bytes());
    }
    for (i, &at) in links.iter().enumerate() {
        // The same for an address in the program, whose offset is there already.
        let word = &mut file[at as usize..][..8];
        let entry = u64::from_le_bytes((&*word).try_into().unwrap()) | next_link(page, at, links.get(i + 1)) << 51;
        word.copy_from_slice(&entry.to_le_bytes());
    }
    let (header, uuid_at) = write_header(&l, &at, sign_at, sign_size);
    file[..HEADER_SIZE].copy_from_slice(&header);

    // The UUID is a hash of the page hashes, taken while the UUID itself is
    // zero. Then only the first page has to be hashed again.
    let (content, signature) = file.split_at_mut(sign_at);
    let hashes_at = write_signature(signature, &identifier, sign_at, l.end.next_multiple_of(page));
    let hashes = &mut signature[hashes_at..][..sign_at.div_ceil(SIGN_PAGE) * 32];
    sha256::hash_pages(content, SIGN_PAGE, hashes);
    let mut uuid = sha256::digest(hashes);
    uuid[6] = uuid[6] & 0x0f | 0x80; // version 8: made from application data
    uuid[8] = uuid[8] & 0x3f | 0x80;
    content[uuid_at..uuid_at + 16].copy_from_slice(&uuid[..16]);
    hashes[..32].copy_from_slice(&sha256::digest(&content[..SIGN_PAGE]));
    Ok(file)
}

/// How far the next address to be filled in is from the one at `at`, in 4 bytes, or 0 if it is
/// on another page.
fn next_link(page: usize, at: u32, next: Option<&u32>) -> u64 {
    next.filter(|n| **n as usize / page == at as usize / page).map_or(0, |n| (n - at) as u64 / 4)
}

/// File offsets of the parts of __LINKEDIT.
struct Linkedit {
    fixups: usize,
    fixups_size: usize,
    symbols: usize,
    local_symbols: usize,
    indirect: usize,
    names: usize,
    names_size: usize,
}

fn write_linkedit(out: &mut Out, l: &Layout, p: &Program, fn_names: Option<&[String]>, base: usize, links: &[u32]) -> Linkedit {
    // Chained fixups: header, starts per segment, starts in __DATA_CONST, imports, names.
    let mut names = vec![0u8];
    let imports = l.imports.len();
    let name_offsets = l.imports.iter().map(|i| {
        let at = names.len() as u32;
        names.extend_from_slice(i.symbol_for(l.platform).as_bytes());
        names.push(0);
        1 | at << 9 // library 1, strong
    }).collect::<Vec<u32>>();
    // On each page of __DATA_CONST, where the first address is that dyld fills in.
    let page = l.platform.page_size();
    let mut starts = vec![0xffffu16; (l.total - l.got) / page];
    for &at in links.iter().rev() { starts[(at as usize - l.got) / page] = (at as usize % page) as u16 }
    starts[0] = 0;
    let segment_size = (22 + 2 * starts.len() as u32).next_multiple_of(4);
    let imports_at = 32 + 24 + segment_size;
    out.u32s(&[0, 32, imports_at, imports_at + 4 * imports as u32, imports as u32, 1, 0, 0]);
    out.u32s(&[4, 0, 0, 24, 0, 0]); // 4 segments; only number 2 has fixups
    out.u32s(&[segment_size]);
    out.u16s(&[page as u16, 6]); // DYLD_CHAINED_PTR_64_OFFSET
    out.u64s(&[l.got as u64]);
    out.u32s(&[0]);
    out.u16s(&[starts.len() as u16]);
    out.u16s(&starts);
    out.align(4);
    out.u32s(&name_offsets);
    out.0.extend_from_slice(&names);
    let fixups_size = out.0.len();
    out.align(8);

    // Symbols. Names are generated in the same order.
    let symbols = base + out.0.len();
    let mut names = Vec::with_capacity(64 + p.funcs.len() * 16);
    names.push(0);
    let mut local_symbols = 0;
    let mut local = |out: &mut Out, names: &mut Vec<u8>, name_at: u32, at: usize| {
        names.push(0);
        out.u32s(&[name_at, 0x010e]); // N_SECT in section 1
        out.u64s(&[VM_BASE + at as u64]);
        local_symbols += 1;
    };
    for (r, name) in [
        (Runtime::Start, "_pon_start"), (Runtime::Unwind, "_pon_unwind"), (Runtime::Attempt, "_pon_attempt"), (Runtime::Block, "_pon_block"), (Runtime::End, "_pon_end"), (Runtime::FindSite, "_pon_find_site"), (Runtime::FindCaller, "_pon_find_caller"), (Runtime::Panic, "_pon_panic"),
        (Runtime::PanicBounds, "_pon_panic_bounds"), (Runtime::PrintF64, "_pon_print_f64"),
        (Runtime::PrintF32, "_pon_print_f32"),
        (Runtime::PrintBytes, "_pon_print_bytes"), (Runtime::PrintError, "_pon_print_error"), (Runtime::Abort, "_pon_abort"),
        (Runtime::PanicBytes, "_pon_panic_bytes"), (Runtime::FormatF64, "_pon_format_f64"),
        (Runtime::FormatInt, "_pon_format_int"),
        (Runtime::Malloc, "_pon_malloc"), (Runtime::Realloc, "_pon_realloc"), (Runtime::Free, "_pon_free"), (Runtime::Refill, "_pon_refill"),
    ] {
        if let Some(at) = l.runtime(r) {
            let name_at = names.len() as u32;
            names.extend_from_slice(name.as_bytes());
            local(out, &mut names, name_at, at);
        }
    }
    for (k, f) in p.funcs.iter().enumerate() {
        let name_at = names.len() as u32;
        match fn_names {
            Some(all) => { names.push(b'_'); names.extend_from_slice(all[k].as_bytes()) }
            None => { names.extend_from_slice(b"_pon_fn_"); push_decimal(&mut names, f.sym.0) }
        }
        local(out, &mut names, name_at, l.func(f.sym).unwrap());
    }
    for i in &l.imports {
        out.u32s(&[names.len() as u32, 0x0100_0001]); // undefined, external, library 1
        out.u64s(&[0]);
        names.extend_from_slice(i.symbol_for(l.platform).as_bytes());
        names.push(0);
    }
    let indirect = base + out.0.len();
    for _stubs_then_got in 0..2 {
        for i in 0..imports {
            out.u32s(&[(local_symbols + i) as u32]);
        }
    }
    let names_at = base + out.0.len();
    out.0.extend_from_slice(&names);
    out.align(16); // the signature must be aligned, and must follow with no gap
    let names_size = base + out.0.len() - names_at;
    Linkedit { fixups: base, fixups_size, symbols, local_symbols, indirect, names: names_at, names_size }
}

fn push_decimal(out: &mut Vec<u8>, mut n: u32) {
    let mut digits = [0u8; 10];
    let mut i = digits.len();
    loop {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(&digits[i..]);
}

/// The Mach header and load commands, and the offset of the UUID, which is left zero.
fn write_header(l: &Layout, at: &Linkedit, sign_at: usize, sign_size: usize) -> (Vec<u8>, usize) {
    let mut o = Out(Vec::with_capacity(HEADER_SIZE));
    let page = l.platform.page_size();
    let text_size = l.end.next_multiple_of(page);
    let linkedit = at.fixups;
    let linkedit_size = sign_at + sign_size - linkedit;
    let load_size = (HEADER_SIZE - 32) as u32;
    let (cpu, subtype) = match l.platform.arch() {
        Arch::Arm64 => (0x0100_000c, 0),
        Arch::X64 => (0x0100_0007, 3),
    };
    // MH_EXECUTE with NOUNDEFS | DYLDLINK | TWOLEVEL | PIE.
    o.u32s(&[0xfeed_facf, cpu, subtype, 2, LOAD_COMMANDS.len() as u32, load_size, 0x0020_0085, 0]);

    let segment = |o: &mut Out, name: &str, vm: u64, vmsize: usize, file: usize, size: usize, prot: u32, sections: u32, flags: u32| {
        o.u32s(&[0x19, 72 + 80 * sections]);
        o.name16(name);
        o.u64s(&[vm, vmsize as u64, file as u64, size as u64]);
        o.u32s(&[prot, prot, sections, flags]);
    };
    let section = |o: &mut Out, name: &str, seg: &str, start: usize, end: usize, align: u32, flags: u32, r1: u32, r2: u32| {
        o.name16(name);
        o.name16(seg);
        o.u64s(&[VM_BASE + start as u64, (end - start) as u64]);
        o.u32s(&[start as u32, align, 0, 0, flags, r1, r2, 0]);
    };
    let imports = l.imports.len();
    let stubs_end = l.stubs + STUB_SIZE * imports;
    segment(&mut o, "__PAGEZERO", 0, VM_BASE as usize, 0, 0, 0, 0, 0);
    segment(&mut o, "__TEXT", VM_BASE, text_size, 0, text_size, 5, 3, 0);
    section(&mut o, "__text", "__TEXT", l.base, l.stubs, 2, 0x8000_0400, 0, 0);
    let align = if l.platform.arch() == Arch::X64 { 0 } else { 2 };
    section(&mut o, "__stubs", "__TEXT", l.stubs, stubs_end, align, 0x8000_0408, 0, STUB_SIZE as u32);
    section(&mut o, "__const", "__TEXT", stubs_end, l.end, align, 0, 0, 0);
    // 0x10: dyld makes the segment read-only once it has filled it in.
    let (data, flags) = if l.heap == 0 && l.writable == l.total { ("__DATA_CONST", 0x10) } else { ("__DATA", 0) };
    segment(&mut o, data, VM_BASE + l.got as u64, l.total - l.got + l.heap, l.got, l.total - l.got, 3, 2, flags);
    section(&mut o, "__got", data, l.got, l.tables(), 3, 6, imports as u32, 0);
    section(&mut o, "__const", data, l.tables(), l.total, 3, 0, 0, 0);
    segment(
        &mut o, "__LINKEDIT", VM_BASE + (linkedit + l.heap) as u64, linkedit_size.next_multiple_of(page),
        linkedit, linkedit_size, 1, 0, 0,
    );
    o.u32s(&[0x8000_0034, 16, at.fixups as u32, at.fixups_size as u32]); // LC_DYLD_CHAINED_FIXUPS
    let locals = at.local_symbols as u32;
    let imports = imports as u32;
    // LC_SYMTAB, then LC_DYSYMTAB.
    o.u32s(&[2, 24, at.symbols as u32, locals + imports, at.names as u32, at.names_size as u32]);
    o.u32s(&[0xb, 80, 0, locals, locals, 0, locals, imports, 0, 0, 0, 0, 0, 0, at.indirect as u32, 2 * imports, 0, 0, 0, 0]);
    o.u32s(&[0xe, 32, 12]); // LC_LOAD_DYLINKER
    o.padded(b"/usr/lib/dyld", 20);
    o.u32s(&[0x1b, 24]); // LC_UUID
    let uuid_at = o.0.len();
    o.u32s(&[0; 4]);
    o.u32s(&[0x32, 24, 1, 12 << 16, 15 << 16, 0]); // LC_BUILD_VERSION: macOS 12 or later, SDK 15
    o.u32s(&[0x8000_0028, 24]); // LC_MAIN
    o.u64s(&[l.start as u64, 0]);
    o.u32s(&[0xc, 56, 24, 0, 0x0001_0000, 0x0001_0000]); // LC_LOAD_DYLIB
    o.padded(b"/usr/lib/libSystem.B.dylib", 32);
    o.u32s(&[0x1d, 16, sign_at as u32, sign_size as u32]); // LC_CODE_SIGNATURE
    assert_eq!(o.0.len(), HEADER_SIZE);
    (o.0, uuid_at)
}

/// Name in the signature: the source file's name without directory or extension.
fn identifier(file_name: &str) -> String {
    let stem = std::path::Path::new(file_name).file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let clean: String =
        stem.chars().take(100).map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect();
    if clean.is_empty() { "pon".into() } else { clean }
}

const SUPERBLOB_SIZE: usize = 20;
const DIRECTORY_SIZE: usize = 88;

fn signature_size(identifier: &str, content: usize) -> usize {
    let blob = SUPERBLOB_SIZE + DIRECTORY_SIZE + identifier.len() + 1 + content.div_ceil(SIGN_PAGE) * 32;
    blob.next_multiple_of(16)
}

/// Everything in the signature except the page hashes, whose offset is returned.
/// All fields are big-endian.
fn write_signature(out: &mut [u8], identifier: &str, content: usize, text_size: usize) -> usize {
    let pages = content.div_ceil(SIGN_PAGE);
    let hash_offset = DIRECTORY_SIZE + identifier.len() + 1;
    let directory = hash_offset + pages * 32;
    let fields: [u32; 27] = [
        // SuperBlob with one entry, the CodeDirectory.
        0xfade_0cc0, (SUPERBLOB_SIZE + directory) as u32, 1, 0, SUPERBLOB_SIZE as u32,
        // CodeDirectory version 2.4, flags adhoc | linker-signed.
        0xfade_0c02, directory as u32, 0x2_0400, 0x2_0002,
        hash_offset as u32, DIRECTORY_SIZE as u32, 0, pages as u32, content as u32,
        // 32-byte SHA-256 hashes (2) of pages of 2^12 bytes.
        32 << 24 | 2 << 16 | SIGN_PAGE.trailing_zeros(),
        0, 0, 0, 0, 0, 0,
        // Executable segment: 64-bit offset, size and flags (1: main binary).
        0, 0, 0, text_size as u32, 0, 1,
    ];
    for (o, f) in out.chunks_exact_mut(4).zip(fields) {
        o.copy_from_slice(&f.to_be_bytes());
    }
    out[SUPERBLOB_SIZE + DIRECTORY_SIZE..][..identifier.len()].copy_from_slice(identifier.as_bytes());
    SUPERBLOB_SIZE + hash_offset
}
