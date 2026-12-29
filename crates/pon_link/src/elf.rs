//! Writes a dynamic PIE ELF64 executable for Linux (ARM64 or x86-64) directly: no linker.
//!
//! ```text
//! PT_LOAD 0 (RX, page aligned)  ELF header, program headers, .interp, _start, code, stubs, rodata
//! PT_LOAD 1 (RW, page aligned)  [got..writable] RELRO (GOT + __libc_start_main slot + .dynamic + RO tables),
//!                               [writable..total] RW statics + argv, then .bss heap (page-aligned)
//! PT_LOAD 2 (RO, page aligned)  .dynsym, .hash, .gnu.version*, .rela.dyn, .dynstr
//! ```
//! ARM64 aligns `PT_LOAD` segments to 64 KB (`0x10000`) for 4K/16K/64K kernels; x86-64 aligns to 4 KB (`0x1000`).
//! `.dynamic` lives inside the writable RELRO prefix of `PT_LOAD 1` so older `ld.so` (< 2.35) can relocate
//! its entries in place before `PT_GNU_RELRO` + `DF_BIND_NOW` make GOT, `.dynamic`, and RO tables read-only.
use crate::layout::{Layout, patch};
use pon_ir::{Arch, CFn, Import, Platform, Program, RelocKind};

const EHDR_SIZE: usize = 64;
const PHDR_SIZE: usize = 56;
const PHDR_COUNT: usize = 8;
const INTERP_ARM64: &[u8] = b"/lib/ld-linux-aarch64.so.1\0";
const INTERP_X64: &[u8] = b"/lib64/ld-linux-x86-64.so.2\0";
const INTERP_OFF: usize = EHDR_SIZE + PHDR_SIZE * PHDR_COUNT;
const ENTRY_START: usize = (INTERP_OFF + 32).next_multiple_of(16);
const TEXT_START: usize = ENTRY_START + 64;

const R_AARCH64_GLOB_DAT: u64 = 1025;
const R_AARCH64_RELATIVE: u64 = 1027;
const R_X86_64_GLOB_DAT: u64 = 6;
const R_X86_64_RELATIVE: u64 = 8;

struct Out(Vec<u8>);
impl Out {
    fn u16(&mut self, v: u16) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn u32(&mut self, v: u32) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn u64(&mut self, v: u64) { self.0.extend_from_slice(&v.to_le_bytes()); }
    fn align(&mut self, to: usize) { self.0.resize(self.0.len().next_multiple_of(to), 0); }
}

fn elf_hash(s: &[u8]) -> u32 {
    let mut h = 0u32;
    for &b in s {
        h = (h << 4).wrapping_add(b as u32);
        let g = h & 0xf000_0000;
        if g != 0 { h ^= g >> 24; }
        h &= !g;
    }
    h
}

/// Which glibc symbol version a Linux import should bind to.
/// Pinning to baseline versions (<= GLIBC_2.17) lets built executables run on
/// older glibc distributions (Amazon Linux 2 2.26, AlmaLinux 8 2.28, Debian 11 2.31)
/// while matching modern libm results.
fn linux_symbol_version(arch: Arch, sym: &str) -> &'static str {
    match arch {
        Arch::Arm64 => "GLIBC_2.17",
        Arch::X64 => match sym {
            "clock_gettime" => "GLIBC_2.17",
            "posix_spawn" | "posix_spawnp" => "GLIBC_2.15",
            "memcpy" => "GLIBC_2.14",
            "pipe2" => "GLIBC_2.9",
            "fdopendir" | "openat" | "unlinkat" => "GLIBC_2.4",
            _ => "GLIBC_2.2.5",
        },
    }
}

/// A complete dynamic PIE ELF64 executable for `aarch64-unknown-linux-gnu`.
/// The same program always produces the same bytes.
pub fn elf_arm64(p: &Program) -> Result<Vec<u8>, String> {
    elf_inner(p, Platform::LinuxArm64, true)
}

/// A complete dynamic PIE ELF64 executable for `x86_64-unknown-linux-gnu`.
pub fn elf_x64(p: &Program) -> Result<Vec<u8>, String> {
    elf_inner(p, Platform::LinuxX64, true)
}

/// Internal entry point allowing tests to compare versioned vs unversioned ELF bindings.
#[doc(hidden)]
pub fn elf_arm64_unversioned(p: &Program) -> Result<Vec<u8>, String> {
    elf_inner(p, Platform::LinuxArm64, false)
}

fn elf_inner(p: &Program, platform: Platform, versioned: bool) -> Result<Vec<u8>, String> {
    let arch = platform.arch();
    let page = platform.page_size();
    let interp = if arch == Arch::X64 { INTERP_X64 } else { INTERP_ARM64 };
    let r_glob_dat = if arch == Arch::X64 { R_X86_64_GLOB_DAT } else { R_AARCH64_GLOB_DAT };
    let r_relative = if arch == Arch::X64 { R_X86_64_RELATIVE } else { R_AARCH64_RELATIVE };
    let e_machine: u16 = if arch == Arch::X64 { 62 } else { 183 };

    let l = Layout::new_for(p, TEXT_START, platform)?;
    let links = l.links();
    let heap_aligned = l.heap.next_multiple_of(page);
    let meta_file_off = l.total;
    let meta_vaddr = l.total + heap_aligned;
    // Place fallback math GOT slots, __libc_start_main's GOT slot, and .dynamic inside [l.got..l.writable]
    // so .dynamic is writable during ld.so startup (< 2.35) and protected by PT_GNU_RELRO afterwards.
    let fallback_got_base = l.got + l.imports.len() * 8;
    let start_got_vaddr = fallback_got_base + l.fallback_count() * 8;
    let dyn_vaddr = start_got_vaddr + 8;

    // Collect external symbols: every reachable import with a non-empty Linux name, plus __libc_start_main.
    let mut dynstr = vec![0u8];
    let mut add_str = |s: &str| -> u32 {
        let off = dynstr.len() as u32;
        dynstr.extend_from_slice(s.as_bytes());
        dynstr.push(0);
        off
    };
    let libc_name = add_str("libc.so.6");
    let has_math = l.imports.iter().any(|i| i.is_math());
    let libm_name = if has_math { Some(add_str("libm.so.6")) } else { None };

    // (dynstr_off, st_info, got_vaddr, is_math, version_str, is_weak_ver)
    let mut syms: Vec<(u32, u8, u64, bool, &'static str, bool)> = Vec::with_capacity(l.imports.len() + l.fallback_count() + 1);
    let mut fb_idx = 0usize;
    for (k, &imp) in l.imports.iter().enumerate() {
        let name = imp.symbol_for(platform);
        if name.is_empty() { continue; }
        let name_off = add_str(name);
        if imp.is_weak_linux() {
            // Optional glibc 2.29 symbol (e.g. posix_spawn_file_actions_addchdir_np): resolves to 0 on glibc < 2.29.
            syms.push((name_off, 0x22, (l.got + k * 8) as u64, imp.is_math(), "GLIBC_2.29", true));
        } else if let Some(fast_ver) = imp.linux_fast_version().filter(|_| versioned) {
            // Primary slot: weak fast GLIBC_2.29/2.27 libm symbol (0 on glibc < 2.29/2.27).
            syms.push((name_off, 0x22, (l.got + k * 8) as u64, true, fast_ver, true));
            // Fallback slot: strong baseline libm symbol (GLIBC_2.17 on ARM64, GLIBC_2.2.5 on x86-64).
            syms.push((name_off, 0x12, (fallback_got_base + fb_idx * 8) as u64, true, linux_symbol_version(arch, name), false));
            fb_idx += 1;
        } else {
            let st_info = if matches!(imp, Import::C(CFn::Stdin | CFn::Stdout | CFn::Environ)) { 0x11 } else { 0x12 };
            syms.push((name_off, st_info, (l.got + k * 8) as u64, imp.is_math(), linux_symbol_version(arch, name), false));
            if imp.linux_fast_version().is_some() {
                syms.push((name_off, 0x12, (fallback_got_base + fb_idx * 8) as u64, true, linux_symbol_version(arch, name), false));
                fb_idx += 1;
            }
        }
    }
    debug_assert_eq!(fb_idx, l.fallback_count());
    let start_sym_idx = syms.len() + 1;
    let start_ver = linux_symbol_version(arch, "__libc_start_main");
    syms.push((add_str("__libc_start_main"), 0x12, start_got_vaddr as u64, false, start_ver, false));
    let nsyms = syms.len() + 1; // +1 for STN_UNDEF

    // Collect distinct version requirements per library (libc, then optional libm): (ver, str_off, idx, weak).
    let mut libc_vers: Vec<(&'static str, u32, u16, bool)> = vec![];
    let mut libm_vers: Vec<(&'static str, u32, u16, bool)> = vec![];
    let mut next_ver = 2u16;
    if versioned {
        for &(_, _, _, is_math, ver, weak) in &syms {
            let list = if is_math { &mut libm_vers } else { &mut libc_vers };
            if let Some(existing) = list.iter_mut().find(|v| v.0 == ver) {
                existing.3 &= weak;
            } else {
                list.push((ver, add_str(ver), next_ver, weak));
                next_ver += 1;
            }
        }
    }

    // Build read-only dynamic metadata block (PT_LOAD 2) starting at meta_vaddr.
    let mut meta = Out(Vec::with_capacity(4096));

    // .dynsym
    meta.align(8);
    let dynsym_off = meta.0.len();
    for _ in 0..24 { meta.0.push(0); } // STN_UNDEF
    for &(name_off, st_info, ..) in &syms {
        meta.u32(name_off);
        meta.0.push(st_info);
        meta.0.push(0); // st_other
        meta.u16(0);    // SHN_UNDEF
        meta.u64(0);    // st_value
        meta.u64(0);    // st_size
    }

    // .hash (SysV hash table; 0 defined symbols -> 1 empty bucket)
    meta.align(4);
    let hash_off = meta.0.len();
    meta.u32(1);
    meta.u32(nsyms as u32);
    meta.u32(0);
    for _ in 0..nsyms { meta.u32(0); }

    // .gnu.version and .gnu.version_r
    let (versym_off, verneed_off, verneed_num) = if versioned {
        meta.align(2);
        let vs_off = meta.0.len();
        meta.u16(0); // STN_UNDEF
        for &(_, _, _, is_math, ver, _) in &syms {
            let list = if is_math { &libm_vers } else { &libc_vers };
            let idx = list.iter().find(|v| v.0 == ver).unwrap().2;
            meta.u16(idx);
        }

        meta.align(4);
        let vn_off = meta.0.len();
        let has_libm_vers = !libm_vers.is_empty();
        let vnum = if has_libm_vers { 2u64 } else { 1u64 };
        let write_need = |meta: &mut Out, file_off: u32, vers: &[(&'static str, u32, u16, bool)], has_next: bool| {
            let entry_bytes = 16 + vers.len() as u32 * 16;
            meta.u16(1); // vn_version
            meta.u16(vers.len() as u16); // vn_cnt
            meta.u32(file_off); // vn_file
            meta.u32(16); // vn_aux
            meta.u32(if has_next { entry_bytes } else { 0 }); // vn_next
            for (k, &(ver, str_off, idx, weak)) in vers.iter().enumerate() {
                meta.u32(elf_hash(ver.as_bytes())); // vna_hash
                meta.u16(if weak { 2 } else { 0 }); // vna_flags (VER_FLG_WEAK = 2)
                meta.u16(idx); // vna_other
                meta.u32(str_off); // vna_name
                meta.u32(if k + 1 < vers.len() { 16 } else { 0 }); // vna_next
            }
        };
        write_need(&mut meta, libc_name, &libc_vers, has_libm_vers);
        if has_libm_vers {
            write_need(&mut meta, libm_name.unwrap(), &libm_vers, false);
        }
        (Some(vs_off), Some(vn_off), vnum)
    } else {
        (None, None, 0)
    };

    // .rela.dyn (relative table pointers + GLOB_DAT for all imports and __libc_start_main)
    meta.align(8);
    let rela_off = meta.0.len();
    let rela_count = links.len() + syms.len();
    let rela_size = rela_count * 24;
    // Reserve space; we fill relative addends after l.emit() writes table offsets.
    meta.0.resize(rela_off + rela_size, 0);

    // .dynstr
    let dynstr_off = meta.0.len();
    meta.0.extend_from_slice(&dynstr);
    meta.align(8);

    // .dynamic (placed in PT_LOAD 1 at `dyn_vaddr`, inside the PT_GNU_RELRO window)
    let mut dyn_sec = Out(Vec::with_capacity(18 * 16));
    let mut push_dyn = |tag: u64, val: u64| { dyn_sec.u64(tag); dyn_sec.u64(val); };
    push_dyn(1, libc_name as u64); // DT_NEEDED libc.so.6
    if let Some(m) = libm_name { push_dyn(1, m as u64); } // DT_NEEDED libm.so.6
    push_dyn(4, (meta_vaddr + hash_off) as u64); // DT_HASH
    push_dyn(5, (meta_vaddr + dynstr_off) as u64); // DT_STRTAB
    push_dyn(6, (meta_vaddr + dynsym_off) as u64); // DT_SYMTAB
    push_dyn(7, (meta_vaddr + rela_off) as u64); // DT_RELA
    push_dyn(8, rela_size as u64); // DT_RELASZ
    push_dyn(9, 24); // DT_RELAENT
    push_dyn(10, dynstr.len() as u64); // DT_STRSZ
    push_dyn(11, 24); // DT_SYMENT
    push_dyn(24, 0); // DT_BIND_NOW
    push_dyn(30, 0x8); // DT_FLAGS = DF_BIND_NOW
    push_dyn(0x6fff_fffb, 0x0800_0001); // DT_FLAGS_1 = DF_1_PIE | DF_1_NOW
    if let (Some(vs), Some(vn)) = (versym_off, verneed_off) {
        push_dyn(0x6fff_fff0, (meta_vaddr + vs) as u64); // DT_VERSYM
        push_dyn(0x6fff_fffe, (meta_vaddr + vn) as u64); // DT_VERNEED
        push_dyn(0x6fff_ffff, verneed_num); // DT_VERNEEDNUM
    }
    push_dyn(0, 0); // DT_NULL
    let dyn_size = dyn_sec.0.len();
    assert!(dyn_size <= 18 * 16, ".dynamic overflowed reserved RELRO slot ({dyn_size} bytes)");

    let meta_len = meta.0.len();
    let file_size = meta_file_off + meta_len;
    let mut file = vec![0u8; file_size];

    // Emit code, stubs, strings, and constant tables.
    l.emit(&mut file[..l.total])?;
    file[dyn_vaddr..dyn_vaddr + dyn_size].copy_from_slice(&dyn_sec.0);

    // Fill .rela.dyn now that `l.emit` has written table link offsets into `file`.
    let mut rpos = rela_off;
    let write_rela = |buf: &mut [u8], pos: &mut usize, offset: u64, info: u64, addend: i64| {
        buf[*pos..*pos + 8].copy_from_slice(&offset.to_le_bytes());
        buf[*pos + 8..*pos + 16].copy_from_slice(&info.to_le_bytes());
        buf[*pos + 16..*pos + 24].copy_from_slice(&addend.to_le_bytes());
        *pos += 24;
    };
    for &at in &links {
        let target = u64::from_le_bytes(file[at as usize..at as usize + 8].try_into().unwrap());
        write_rela(&mut meta.0, &mut rpos, at as u64, r_relative, target as i64);
    }
    for (i, &(_, _, got_vaddr, ..)) in syms.iter().enumerate() {
        let sym_idx = (i + 1) as u64;
        write_rela(&mut meta.0, &mut rpos, got_vaddr, (sym_idx << 32) | r_glob_dat, 0);
    }
    debug_assert_eq!(rpos, rela_off + rela_size);
    debug_assert_eq!(start_sym_idx, syms.len());
    file[meta_file_off..].copy_from_slice(&meta.0);

    // Write .interp.
    file[INTERP_OFF..INTERP_OFF + interp.len()].copy_from_slice(interp);

    // Write _start entry trampoline calling __libc_start_main(Start, argc, argv, 0, 0, rtld_fini, stack_end).
    if arch == Arch::X64 {
        let mut e = Vec::with_capacity(64);
        e.extend_from_slice(&[
            0x31, 0xED,             // xor ebp, ebp
            0x49, 0x89, 0xD1,       // mov r9, rdx (rtld_fini)
            0x5E,                   // pop rsi (argc)
            0x48, 0x89, 0xE2,       // mov rdx, rsp (argv)
            0x48, 0x83, 0xE4, 0xF0, // and rsp, -16
            0x50,                   // push rax (pad for 16B alignment)
            0x54,                   // push rsp (stack_end)
            0x31, 0xC9,             // xor ecx, ecx (init)
            0x45, 0x31, 0xC0,       // xor r8d, r8d (fini)
        ]);
        // lea rdi, [rip + disp32(l.start)]
        e.extend_from_slice(&[0x48, 0x8D, 0x3D]);
        let lea_disp_at = ENTRY_START + e.len();
        let d_start = (l.start as i64 - (lea_disp_at as i64 + 4)) as i32;
        e.extend_from_slice(&d_start.to_le_bytes());
        // call qword ptr [rip + disp32(start_got_vaddr)]
        e.extend_from_slice(&[0xFF, 0x15]);
        let call_disp_at = ENTRY_START + e.len();
        let d_got = (start_got_vaddr as i64 - (call_disp_at as i64 + 4)) as i32;
        e.extend_from_slice(&d_got.to_le_bytes());
        e.extend_from_slice(&[0x0F, 0x0B]); // ud2
        debug_assert!(e.len() <= 64);
        file[ENTRY_START..ENTRY_START + e.len()].copy_from_slice(&e);
    } else {
        let entry_words: [u32; 14] = [
            0xd280_001d, // mov x29, #0
            0xd280_001e, // mov x30, #0
            0xaa00_03e5, // mov x5, x0 (rtld_fini)
            0xf940_03e1, // ldr x1, [sp] (argc)
            0x9100_23e2, // add x2, sp, #8 (argv)
            0xd280_0003, // mov x3, #0 (init)
            0xd280_0004, // mov x4, #0 (fini)
            0x9100_03e6, // mov x6, sp (stack_end)
            patch(0x9000_0000, RelocKind::Page21, ENTRY_START + 32, l.start)?,
            patch(0x9100_0000, RelocKind::PageOff12, ENTRY_START + 36, l.start)?,
            patch(0x9000_0010, RelocKind::Page21, ENTRY_START + 40, start_got_vaddr)?,
            0xf940_0210 | ((start_got_vaddr % 4096 / 8) as u32) << 10, // ldr x16, [x16, :lo12:start_got]
            0xd63f_0200, // blr x16
            0xd420_0020, // brk #1
        ];
        for (i, w) in entry_words.iter().enumerate() {
            file[ENTRY_START + i * 4..ENTRY_START + i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
    }

    // Write ELF64 header and 8 program headers.
    let mut hdr = Out(Vec::with_capacity(INTERP_OFF));
    hdr.0.extend_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    hdr.u16(3);         // ET_DYN (PIE)
    hdr.u16(e_machine); // EM_AARCH64 (183) or EM_X86_64 (62)
    hdr.u32(1);         // EV_CURRENT
    hdr.u64(ENTRY_START as u64);
    hdr.u64(EHDR_SIZE as u64); // e_phoff
    hdr.u64(0);   // e_shoff
    hdr.u32(0);   // e_flags
    hdr.u16(EHDR_SIZE as u16);
    hdr.u16(PHDR_SIZE as u16);
    hdr.u16(PHDR_COUNT as u16);
    hdr.u16(0);   // e_shentsize
    hdr.u16(0);   // e_shnum
    hdr.u16(0);   // e_shstrndx
    assert_eq!(hdr.0.len(), EHDR_SIZE);

    let phdr = |o: &mut Out, kind: u32, flags: u32, off: usize, vaddr: usize, filesz: usize, memsz: usize, align: usize| {
        o.u32(kind);
        o.u32(flags);
        o.u64(off as u64);
        o.u64(vaddr as u64);
        o.u64(vaddr as u64);
        o.u64(filesz as u64);
        o.u64(memsz as u64);
        o.u64(align as u64);
    };
    let phdrs_size = PHDR_SIZE * PHDR_COUNT;
    phdr(&mut hdr, 6, 4, EHDR_SIZE, EHDR_SIZE, phdrs_size, phdrs_size, 8); // PT_PHDR
    phdr(&mut hdr, 3, 4, INTERP_OFF, INTERP_OFF, interp.len(), interp.len(), 1); // PT_INTERP
    phdr(&mut hdr, 1, 5, 0, 0, l.got, l.got, page); // PT_LOAD RX
    phdr(&mut hdr, 1, 6, l.got, l.got, l.total - l.got, (l.total - l.got) + heap_aligned, page); // PT_LOAD RW + BSS heap
    phdr(&mut hdr, 1, 4, meta_file_off, meta_vaddr, meta_len, meta_len, page); // PT_LOAD RO dynamic metadata
    phdr(&mut hdr, 2, 6, dyn_vaddr, dyn_vaddr, dyn_size, dyn_size, 8); // PT_DYNAMIC (RW inside RELRO)
    phdr(&mut hdr, 0x6474_e552, 4, l.got, l.got, l.writable - l.got, l.writable - l.got, 1); // PT_GNU_RELRO
    phdr(&mut hdr, 0x6474_e551, 6, 0, 0, 0, 0, 16); // PT_GNU_STACK (RW, non-executable)
    assert_eq!(hdr.0.len(), INTERP_OFF);
    file[..INTERP_OFF].copy_from_slice(&hdr.0);

    Ok(file)
}
