//! Writes the executable file directly: no linker, no codesign.
//!
//! ```text
//! __TEXT        header, load commands, then everything `layout` places before the GOT
//! __DATA_CONST  the GOT, filled in by dyld
//! __LINKEDIT    chained fixups, symbols, indirect symbols, names, code signature
//! ```
use crate::layout::{Layout, GOT_SIZE, PAGE, STUB_SIZE};
use crate::sha256;
use pon_ir::{Import, Program, Runtime};

const VM_BASE: u64 = 0x1_0000_0000;
const IMPORTS: usize = Import::ALL.len();
/// Page size of the code signature; what Apple's linker uses.
const SIGN_PAGE: usize = 4096;

/// Lengths of the load commands, in file order.
const LOAD_COMMANDS: [usize; 13] = [72, 72 + 3 * 80, 72 + 80, 72, 16, 24, 80, 32, 24, 24, 24, 56, 16];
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

/// A complete ad-hoc signed arm64 macOS executable. The same program always
/// gives the same bytes.
///
/// Write the result to a new file and rename it into place. The kernel
/// remembers a signature per file, so overwriting an executable in place can
/// make macOS kill every later run of it, even with valid contents.
pub fn macho(p: &Program) -> Result<Vec<u8>, String> {
    macho_inner(p, None)
}

/// Like `macho`, but names each function symbol `_pon_fn_{sym_nums[i]}` instead
/// of `_pon_fn_{p.funcs[i].sym.0}`, avoiding cloning `CompiledFn`s to renumber them.
pub fn macho_with_names(p: &Program, sym_nums: &[u32]) -> Result<Vec<u8>, String> {
    assert_eq!(sym_nums.len(), p.funcs.len());
    macho_inner(p, Some(sym_nums))
}

fn macho_inner(p: &Program, sym_nums: Option<&[u32]>) -> Result<Vec<u8>, String> {
    let l = Layout::new(p, TEXT_START)?;
    let linkedit = l.got + PAGE;

    let mut out = Out(Vec::with_capacity(4096 + p.funcs.len() * 32));
    let at = write_linkedit(&mut out, &l, p, sym_nums, linkedit);
    let identifier = identifier(p.file_name);
    let sign_at = linkedit + out.0.len();
    let sign_size = signature_size(&identifier, sign_at);
    let file_size = sign_at + sign_size;
    if u32::try_from(file_size).is_err() {
        return Err("program is too large for a Mach-O file".into());
    }

    let mut file = vec![0u8; file_size];
    file[linkedit..sign_at].copy_from_slice(&out.0);
    l.emit(&mut file)?;
    for i in 0..IMPORTS {
        // DYLD_CHAINED_PTR_64_OFFSET bind: import number, distance to the next in 4-byte units.
        let next = if i + 1 < IMPORTS { 2 } else { 0 };
        let entry = 1u64 << 63 | next << 51 | i as u64;
        file[l.got + i * 8..][..8].copy_from_slice(&entry.to_le_bytes());
    }
    let (header, uuid_at) = write_header(&l, &at, sign_at, sign_size);
    file[..HEADER_SIZE].copy_from_slice(&header);

    // The UUID is a hash of the page hashes, taken while the UUID itself is
    // zero. Then only the first page has to be hashed again.
    let (content, signature) = file.split_at_mut(sign_at);
    let hashes_at = write_signature(signature, &identifier, sign_at, l.end.next_multiple_of(PAGE));
    let hashes = &mut signature[hashes_at..][..sign_at.div_ceil(SIGN_PAGE) * 32];
    sha256::hash_pages(content, SIGN_PAGE, hashes);
    let mut uuid = sha256::digest(hashes);
    uuid[6] = uuid[6] & 0x0f | 0x80; // version 8: made from application data
    uuid[8] = uuid[8] & 0x3f | 0x80;
    content[uuid_at..uuid_at + 16].copy_from_slice(&uuid[..16]);
    hashes[..32].copy_from_slice(&sha256::digest(&content[..SIGN_PAGE]));
    Ok(file)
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

fn write_linkedit(out: &mut Out, l: &Layout, p: &Program, sym_nums: Option<&[u32]>, base: usize) -> Linkedit {
    // Chained fixups: header, starts per segment, starts in __DATA_CONST, imports, names.
    let mut names = vec![0u8];
    let name_offsets = Import::ALL.map(|i| {
        let at = names.len() as u32;
        names.extend_from_slice(i.symbol().as_bytes());
        names.push(0);
        at
    });
    let imports_at = 32 + 24 + 24;
    out.u32s(&[0, 32, imports_at, imports_at + 4 * IMPORTS as u32, IMPORTS as u32, 1, 0, 0]);
    out.u32s(&[4, 0, 0, 24, 0, 0]); // 4 segments; only number 2 has fixups
    out.u32s(&[24]);
    out.u16s(&[PAGE as u16, 6]); // DYLD_CHAINED_PTR_64_OFFSET
    out.u64s(&[l.got as u64]);
    out.u32s(&[0]);
    out.u16s(&[1, 0]); // one page, whose chain starts at 0
    out.u32s(&name_offsets.map(|n| 1 | n << 9)); // library 1, strong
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
        (Runtime::Start, "_pon_start"), (Runtime::Panic, "_pon_panic"),
        (Runtime::PanicBounds, "_pon_panic_bounds"), (Runtime::PrintF64, "_pon_print_f64"),
        (Runtime::PanicBytes, "_pon_panic_bytes"), (Runtime::FormatF64, "_pon_format_f64"),
    ] {
        if let Some(at) = l.runtime(r) {
            let name_at = names.len() as u32;
            names.extend_from_slice(name.as_bytes());
            local(out, &mut names, name_at, at);
        }
    }
    for (k, f) in p.funcs.iter().enumerate() {
        let name_at = names.len() as u32;
        names.extend_from_slice(b"_pon_fn_");
        push_decimal(&mut names, sym_nums.map_or(f.sym.0, |s| s[k]));
        local(out, &mut names, name_at, l.func(f.sym).unwrap());
    }
    for i in Import::ALL {
        out.u32s(&[names.len() as u32, 0x0100_0001]); // undefined, external, library 1
        out.u64s(&[0]);
        names.extend_from_slice(i.symbol().as_bytes());
        names.push(0);
    }
    let indirect = base + out.0.len();
    for _stubs_then_got in 0..2 {
        for i in 0..IMPORTS {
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
    let text_size = l.end.next_multiple_of(PAGE);
    let linkedit = at.fixups;
    let linkedit_size = sign_at + sign_size - linkedit;
    let load_size = (HEADER_SIZE - 32) as u32;
    // arm64 executable; NOUNDEFS | DYLDLINK | TWOLEVEL | PIE.
    o.u32s(&[0xfeed_facf, 0x0100_000c, 0, 2, LOAD_COMMANDS.len() as u32, load_size, 0x0020_0085, 0]);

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
    let stubs_end = l.stubs + STUB_SIZE * IMPORTS;
    segment(&mut o, "__PAGEZERO", 0, VM_BASE as usize, 0, 0, 0, 0, 0);
    segment(&mut o, "__TEXT", VM_BASE, text_size, 0, text_size, 5, 3, 0);
    section(&mut o, "__text", "__TEXT", l.base, l.stubs, 2, 0x8000_0400, 0, 0);
    section(&mut o, "__stubs", "__TEXT", l.stubs, stubs_end, 2, 0x8000_0408, 0, STUB_SIZE as u32);
    section(&mut o, "__const", "__TEXT", stubs_end, l.end, 2, 0, 0, 0);
    // 0x10: dyld makes the segment read-only once it has filled it in.
    segment(&mut o, "__DATA_CONST", VM_BASE + l.got as u64, PAGE, l.got, PAGE, 3, 1, 0x10);
    section(&mut o, "__got", "__DATA_CONST", l.got, l.got + GOT_SIZE, 3, 6, IMPORTS as u32, 0);
    segment(
        &mut o, "__LINKEDIT", VM_BASE + linkedit as u64, linkedit_size.next_multiple_of(PAGE),
        linkedit, linkedit_size, 1, 0, 0,
    );
    o.u32s(&[0x8000_0034, 16, at.fixups as u32, at.fixups_size as u32]); // LC_DYLD_CHAINED_FIXUPS
    let locals = at.local_symbols as u32;
    let imports = IMPORTS as u32;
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
