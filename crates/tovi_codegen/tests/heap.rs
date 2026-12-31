//! The heap of release builds against a model. The system behind it is made here, as unfriendly as it may
//! be: it puts its blocks between the units of the heap, fills them with nonsense and refuses when told to.
#![cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[cfg(target_arch = "aarch64")]
use tovi_codegen::enc::*;
#[cfg(target_arch = "x86_64")]
use tovi_codegen::x64::enc::*;
use tovi_ir::*;
use std::collections::BTreeMap;
use std::ffi::{c_int, c_void};
use std::sync::{Mutex, MutexGuard};

unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, offset: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
    #[cfg(target_os = "macos")]
    fn sys_icache_invalidate(start: *mut c_void, len: usize);
}

#[cfg(target_arch = "aarch64")]
unsafe fn icache_invalidate(start: *mut c_void, len: usize) {
    #[cfg(target_os = "macos")]
    unsafe { sys_icache_invalidate(start, len); }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    unsafe {
        let mut ctr: u64;
        std::arch::asm!("mrs {}, ctr_el0", out(reg) ctr, options(nomem, nostack, preserves_flags));
        let (dline, iline) = (4usize << ((ctr >> 16) & 0xf), 4usize << (ctr & 0xf));
        let (s, e) = (start as usize, start as usize + len);
        let mut a = s & !(dline - 1);
        while a < e { std::arch::asm!("dc cvau, {}", in(reg) a, options(nostack, preserves_flags)); a += dline; }
        std::arch::asm!("dsb ish", options(nostack, preserves_flags));
        let mut a = s & !(iline - 1);
        while a < e { std::arch::asm!("ic ivau, {}", in(reg) a, options(nostack, preserves_flags)); a += iline; }
        std::arch::asm!("dsb ish", "isb", options(nostack, preserves_flags));
    }
}

const PIECE: usize = 128 << 20;
/// Where the blocks of the system lie, from the start of the window, and how much room they have.
const SYSTEM_AT: usize = 1 << 30;
const SYSTEM: usize = 1 << 30;

#[derive(Default)]
struct System {
    window: usize,
    /// How many pieces the heap may have.
    pieces: usize,
    given: usize,
    watched: bool,
    refuses: bool,
    next: usize,
    /// Size of each block in use.
    blocks: BTreeMap<usize, usize>,
    calls: usize,
}
static SYSTEM_OF: Mutex<System> = Mutex::new(System { window: 0, pieces: 0, given: 0, watched: false, refuses: false, next: 0, blocks: BTreeMap::new(), calls: 0 });
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn system() -> MutexGuard<'static, System> { SYSTEM_OF.lock().unwrap() }

extern "C" fn sys_malloc(n: usize) -> usize {
    let mut s = system();
    s.calls += 1;
    if s.refuses || n > SYSTEM / 2 { return 0 }
    // Blocks are used again only when all the room was used once.
    let size = n.max(1).next_multiple_of(16);
    let (from, end) = (s.window + SYSTEM_AT, s.window + SYSTEM_AT + SYSTEM);
    let mut at = if s.next == 0 || s.next + size > end { from } else { s.next };
    while let Some((&b, &n)) = s.blocks.range(..at + size).next_back() && b + n.next_multiple_of(16) > at { at = b + n.next_multiple_of(16) }
    assert!(at + size <= end, "the test has too little room");
    s.next = at + size;
    s.blocks.insert(at, n);
    unsafe { std::ptr::write_bytes(at as *mut u8, 0xA5, size.min(4096)) };
    at
}
extern "C" fn sys_free(p: usize) {
    let mut s = system();
    s.calls += 1;
    assert!(s.blocks.remove(&p).is_some(), "the system got {p:#x} back, which it did not give");
}
extern "C" fn sys_realloc(p: usize, n: usize) -> usize {
    let old = *system().blocks.get(&p).unwrap_or_else(|| panic!("the system was to resize {p:#x}, which it did not give"));
    let to = sys_malloc(n);
    if to != 0 {
        unsafe { std::ptr::copy_nonoverlapping(p as *const u8, to as *mut u8, old.min(n)) };
        sys_free(p);
    }
    to
}
extern "C" fn sys_getenv(name: *const std::ffi::c_char) -> usize {
    assert_eq!(unsafe { std::ffi::CStr::from_ptr(name) }, c"TOVI_SYSTEM_MALLOC");
    system().watched as usize
}
extern "C" fn sys_mmap(at: usize, n: usize, _: c_int, _: c_int, _: c_int, _: i64) -> usize {
    let mut s = system();
    assert_eq!(n, PIECE);
    if s.pieces == 0 { return usize::MAX }
    s.given += 1;
    if s.given == 1 { return s.window }
    assert_eq!(at, s.window + (s.given - 1) * PIECE);
    // Beyond that, somebody else is where the heap wants to go on.
    if s.given <= s.pieces { at } else { 0x1000 }
}

/// The routines, linked, and a state for them.
struct Heap { map: usize, len: usize, call: usize, at: [usize; 4], _one: MutexGuard<'static, ()> }

const ROUTINES: [Runtime; 4] = [Runtime::Malloc, Runtime::Realloc, Runtime::Free, Runtime::Refill];
/// What x1 to x15 and x19 to x28 have before a call.
fn pattern(r: usize) -> u64 { 0x1122_3344_5566_7700 + r as u64 }

impl Heap {
    fn new(pieces: usize, watched: bool) -> Heap {
        let one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        SYSTEM_OF.clear_poison();
        let noreserve = if cfg!(target_os = "linux") { 0x4022 } else { 0x1042 };
        let window = unsafe { mmap(std::ptr::null_mut(), SYSTEM_AT + SYSTEM, 3, noreserve, -1, 0) } as usize;
        assert_ne!(window, usize::MAX);
        *system() = System { window, pieces, watched, ..System::default() };

        let all = tovi_codegen::runtime();
        let code_page = Platform::host().page_size();
        let len = HEAP_SIZE + code_page;
        let anon = if cfg!(target_os = "linux") { 0x22 } else { 0x1002 };
        let map = unsafe { mmap(std::ptr::null_mut(), len, 3, anon, -1, 0) } as usize;
        assert_ne!(map, usize::MAX);

        #[cfg(target_arch = "aarch64")]
        let (call, code_at) = {
            let mut words: Vec<u32> = vec![];
            let mut code_at = [0; 4];
            for (k, r) in ROUTINES.iter().enumerate() {
                code_at[k] = words.len() * 4;
                words.extend(all.iter().find(|x| x.0 == *r).unwrap().1.code.arm64());
            }
            // call(function, x0, x1, registers): with a pattern in the others, which are stored afterwards.
            let call = words.len() * 4;
            words.extend([stp_pre(FP, LR, SP, -112), add_imm(true, FP, SP, 0)]);
            for r in 0..5 { words.push(stp(19 + r * 2, 20 + r * 2, SP, 16 + r as i32 * 16)) }
            words.extend([str_x(3, SP, 12), mov(16, 0), mov(0, 1), mov(1, 2), mov(17, 3)]);
            words.extend((2..16).chain(19..29).map(|r| ldr_x(r, 17, r)));
            words.extend([BLR | 16 << 5, ldr_x(17, SP, 12)]);
            words.extend((0..16).chain(19..29).map(|r| str_x(r, 17, r)));
            for r in 0..5 { words.push(ldp(19 + r * 2, 20 + r * 2, SP, 16 + r as i32 * 16)) }
            words.extend([ldp_post(FP, LR, SP, 112), RET]);
            if words.len() % 2 == 1 { words.push(0) }
            let imports = [("_malloc", sys_malloc as *const () as usize), ("_free", sys_free as *const () as usize), ("_realloc", sys_realloc as *const () as usize), ("_getenv", sys_getenv as *const () as usize), ("_mmap", sys_mmap as *const () as usize)];
            let import_at = words.len() * 4;
            for (_, to) in imports { words.extend([0x5800_0050, 0xD61F_0200, to as u32, (to as u64 >> 32) as u32]) } // ldr x16, .+8; br x16
            let text_at = words.len() * 4;
            words.extend(b"TOVI_SYSTEM_MALLOC\0\0\0".chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));

            for (k, r) in ROUTINES.iter().enumerate() {
                for r in &all.iter().find(|x| x.0 == *r).unwrap().1.relocs {
                    let to = match r.target {
                        Target::Runtime(r) => HEAP_SIZE + code_at[ROUTINES.iter().position(|x| *x == r).unwrap()],
                        Target::Import(i) => HEAP_SIZE + import_at + imports.iter().position(|x| x.0 == i.symbol()).unwrap() * 16,
                        Target::Str(0) => HEAP_SIZE + text_at,
                        Target::Heap => 0,
                        t => panic!("{t:?}"),
                    };
                    let from = HEAP_SIZE + code_at[k] + r.at as usize * 4;
                    let pages = ((map + to) >> 12) as i64 - ((map + from) >> 12) as i64;
                    words[code_at[k] / 4 + r.at as usize] |= match r.kind {
                        RelocKind::Branch26 => (to as i64 - from as i64 >> 2) as u32 & 0x3FF_FFFF,
                        RelocKind::Page21 => (pages as u32 & 3) << 29 | (pages as u32 >> 2 & 0x7FFFF) << 5,
                        RelocKind::PageOff12 => (to as u32 & 0xFFF) << 10,
                        RelocKind::Disp32 | RelocKind::RipRel32 => unreachable!("x86-64 reloc in ARM64 heap test"),
                    };
                }
            }
            unsafe {
                let code = (map + HEAP_SIZE) as *mut u32;
                std::ptr::copy_nonoverlapping(words.as_ptr(), code, words.len());
                assert_eq!(mprotect(code.cast(), code_page, 5), 0);
                icache_invalidate(code.cast(), code_page);
            }
            (call, code_at)
        };

        #[cfg(target_arch = "x86_64")]
        let (call, code_at) = {
            let mut bytes: Vec<u8> = vec![];
            let mut code_at = [0; 4];
            for (k, r) in ROUTINES.iter().enumerate() {
                while bytes.len() % 16 != 0 { bytes.push(0x90); }
                code_at[k] = bytes.len();
                bytes.extend_from_slice(all.iter().find(|x| x.0 == *r).unwrap().1.code.x64());
            }
            while bytes.len() % 16 != 0 { bytes.push(0x90); }
            // call(function=rdi, a=rsi, b=rdx, regs=rcx): loads pattern into preserved GPRs,
            // invokes function(a, b), stores all checked GPRs + rax back into regs[0..16].
            let call = bytes.len();
            let checked: [u8; 9] = [RCX, RDX, RBX, R8, R9, R12, R13, R14, R15];
            push(&mut bytes, RBP);
            mov_rr(&mut bytes, true, RBP, RSP);
            alu_ri(&mut bytes, Alu::Sub, true, RSP, 48);
            for (i, &r) in [RBX, R12, R13, R14, R15].iter().enumerate() {
                mov_mr(&mut bytes, true, Mem::base(RBP, -((i as i32 + 1) * 8)), r);
            }
            mov_mr(&mut bytes, true, Mem::base(RBP, -48), RCX);
            mov_rr(&mut bytes, true, R10, RDI);
            mov_rr(&mut bytes, true, RDI, RSI);
            mov_rr(&mut bytes, true, RSI, RDX);
            mov_rr(&mut bytes, true, R11, RCX);
            for &r in &checked {
                mov_rm(&mut bytes, true, r, Mem::base(R11, r as i32 * 8));
            }
            mov_rm(&mut bytes, true, RAX, Mem::base(R11, 0));
            call_reg(&mut bytes, R10);
            mov_rm(&mut bytes, true, R11, Mem::base(RBP, -48));
            mov_mr(&mut bytes, true, Mem::base(R11, 0), RAX);
            for &r in &checked {
                mov_mr(&mut bytes, true, Mem::base(R11, r as i32 * 8), r);
            }
            for (i, &r) in [RBX, R12, R13, R14, R15].iter().enumerate() {
                mov_rm(&mut bytes, true, r, Mem::base(RBP, -((i as i32 + 1) * 8)));
            }
            alu_ri(&mut bytes, Alu::Add, true, RSP, 48);
            pop(&mut bytes, RBP);
            ret(&mut bytes);

            while bytes.len() % 16 != 0 { bytes.push(0x90); }
            let imports = [
                (CFn::Malloc, sys_malloc as *const () as usize),
                (CFn::Free, sys_free as *const () as usize),
                (CFn::Realloc, sys_realloc as *const () as usize),
                (CFn::Getenv, sys_getenv as *const () as usize),
                (CFn::Mmap, sys_mmap as *const () as usize),
            ];
            let import_at = bytes.len();
            for (_, to) in imports {
                mov_imm64(&mut bytes, R11, to as u64);
                jmp_reg(&mut bytes, R11);
                while (bytes.len() - import_at) % 16 != 0 { bytes.push(0x90); }
            }
            let text_at = bytes.len();
            bytes.extend_from_slice(b"TOVI_SYSTEM_MALLOC\0");
            assert!(bytes.len() <= code_page);

            for (k, r) in ROUTINES.iter().enumerate() {
                for rel in &all.iter().find(|x| x.0 == *r).unwrap().1.relocs {
                    let to = match rel.target {
                        Target::Runtime(r) => HEAP_SIZE + code_at[ROUTINES.iter().position(|x| *x == r).unwrap()],
                        Target::Import(Import::C(c)) => HEAP_SIZE + import_at + imports.iter().position(|x| x.0 == c).unwrap() * 16,
                        Target::Str(0) => HEAP_SIZE + text_at,
                        Target::Heap => 0,
                        t => panic!("{t:?}"),
                    };
                    let from = HEAP_SIZE + code_at[k] + rel.at as usize;
                    let disp = i32::try_from(to as i64 - (from as i64 + 4)).unwrap();
                    let at = code_at[k] + rel.at as usize;
                    bytes[at..at + 4].copy_from_slice(&disp.to_le_bytes());
                }
            }
            unsafe {
                let code = (map + HEAP_SIZE) as *mut u8;
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), code, bytes.len());
                assert_eq!(mprotect(code.cast(), code_page, 5), 0);
            }
            (call, code_at)
        };

        Heap { map, len, call: map + HEAP_SIZE + call, at: code_at.map(|a| map + HEAP_SIZE + a), _one: one }
    }

    fn call(&self, which: usize, a: usize, b: usize) -> usize {
        let mut regs: [u64; 29] = std::array::from_fn(pattern);
        let f: extern "C" fn(usize, usize, usize, *mut u64) = unsafe { std::mem::transmute(self.call) };
        f(self.at[which], a, b, regs.as_mut_ptr());
        #[cfg(target_arch = "aarch64")]
        for r in (2..16).chain(19..29) { assert_eq!(regs[r], pattern(r), "{:?}({a:#x}, {b:#x}) changed x{r}", ROUTINES[which]) }
        #[cfg(target_arch = "x86_64")]
        for r in [1usize, 2, 3, 8, 9, 12, 13, 14, 15] { assert_eq!(regs[r], pattern(r), "{:?}({a:#x}, {b:#x}) changed r{r}", ROUTINES[which]) }
        regs[0] as usize
    }
    fn malloc(&self, n: usize) -> usize { self.call(0, n, 0) }
    fn realloc(&self, p: usize, n: usize) -> usize { self.call(1, p, n) }
    fn free(&self, p: usize) { self.call(2, p, 0); }
    /// Bytes that all units ever used have.
    fn units(&self) -> usize { let w = |i| unsafe { *(self.map as *const usize).add(i) }; if w(0) == 0 || w(0) >> 63 != 0 { 0 } else { (w(129) & !1) - w(0) } }
}
impl Drop for Heap {
    fn drop(&mut self) {
        let window = SYSTEM_OF.lock().unwrap_or_else(|e| e.into_inner()).window;
        unsafe { munmap(self.map as *mut c_void, self.len); munmap(window as *mut c_void, SYSTEM_AT + SYSTEM); }
    }
}

struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
    }
    fn below(&mut self, n: usize) -> usize { self.next() as usize % n }
    /// Mostly small, up to 1 MB, often at the edge of a size.
    fn size(&mut self) -> usize {
        let top = [16, 64, 300, 2048, 2100, 9000, 1 << 20][[0, 1, 1, 2, 2, 2, 3, 3, 4, 5, 6][self.below(11)]];
        let n = self.below(top + 1);
        if self.below(3) == 0 { (n.next_multiple_of(16) + self.below(3)).saturating_sub(1).min(1 << 20) } else { n }
    }
}

/// A block of the model: every byte follows from `seed` and its position.
struct Block { at: usize, size: usize, seed: u8 }
impl Block {
    fn byte(&self, i: usize) -> u8 { (i as u8).wrapping_mul(31) ^ (i >> 8) as u8 ^ self.seed }
    /// Of a large block only the ends and some places in between.
    fn places(from: usize, to: usize) -> impl Iterator<Item = usize> { (from..to).filter(move |i| to - from <= 4096 || i - from < 1100 || to - i < 1100 || i % 509 == 0) }
    fn fill(&self, from: usize) { for i in Self::places(from, self.size) { unsafe { *((self.at + i) as *mut u8) = self.byte(i) } } }
    fn check(&self, to: usize) { for i in Self::places(0, to) { assert_eq!(unsafe { *((self.at + i) as *const u8) }, self.byte(i), "byte {i} of {:#x}, {} bytes", self.at, self.size) } }
}

fn random(seed: u64, steps: usize, pieces: usize, watched: bool) {
    let heap = Heap::new(pieces, watched);
    let mut r = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut live: Vec<Block> = vec![];
    let mut most = 200;
    for step in 0..steps {
        if step % 5000 == 0 { most = 1 + r.below(1500) }
        let seed = r.next() as u8;
        if live.is_empty() || live.len() < most && r.below(5) < 3 {
            let size = r.size();
            let b = Block { at: if r.below(4) == 0 { heap.realloc(0, size) } else { heap.malloc(size) }, size, seed };
            assert!(b.at != 0 && b.at % 16 == 0, "{:#x}", b.at);
            b.fill(0);
            live.push(b);
        } else if r.below(3) == 0 {
            let k = r.below(live.len());
            let b = &mut live[k];
            let size = match r.below(4) { 0 => r.size(), 1 => b.size + b.size / 2, 2 => b.size * 2, _ => b.size + r.below(40) }.min(1 << 20);
            // Filled up to here only in places, if it was a large one.
            b.check(b.size);
            let refuses = r.below(20) == 0;
            system().refuses = refuses;
            let at = heap.realloc(b.at, size);
            system().refuses = false;
            if at == 0 { assert!(refuses); b.check(b.size); continue }
            assert_eq!(at % 16, 0);
            b.at = at;
            let kept = b.size.min(size);
            for i in Block::places(0, b.size).filter(|i| *i < kept) { assert_eq!(unsafe { *((at + i) as *const u8) }, b.byte(i), "byte {i} after realloc from {} to {size}", b.size) }
            (b.size, b.seed) = (size, seed);
            b.fill(0);
        } else {
            let b = live.swap_remove(r.below(live.len()));
            b.check(b.size);
            unsafe { std::ptr::write_bytes(b.at as *mut u8, 0xDD, b.size) };
            heap.free(b.at);
        }
        heap.free(0);
    }
    for b in live { b.check(b.size); heap.free(b.at) }
    assert!(system().blocks.is_empty(), "the system did not get everything back");
    assert_eq!(heap.units() == 0, watched || pieces == 0);
}

#[test]
fn like_the_model() { for seed in 1..7 { random(seed, 20_000, 4, false) } }
/// With the variable, or without an address for the window, the system does everything.
#[test]
fn system_does_everything() { for seed in 1..4 { random(seed, 4_000, 4, true); random(seed + 10, 4_000, 0, false) } }

/// Where the next piece should be is somebody else: what is there goes on, the rest comes from the system.
#[test]
fn no_more_pieces() {
    let heap = Heap::new(1, false);
    let blocks: Vec<usize> = (0..70_000).map(|_| heap.malloc(2048)).collect();
    let ours = blocks.iter().filter(|b| **b < system().window + PIECE).count();
    assert_eq!((ours, system().blocks.len()), (PIECE / 2048, 70_000 - PIECE / 2048));
    for b in &blocks { heap.free(*b) }
    assert!(system().blocks.is_empty());
    let again: Vec<usize> = (0..60_000).map(|_| heap.malloc(2048)).collect();
    assert!(system().blocks.is_empty());
    for b in again { heap.free(b) }
}
#[test]
fn several_pieces() {
    let heap = Heap::new(3, false);
    let blocks: Vec<usize> = (0..70_000).map(|k| { let b = heap.malloc(2040); unsafe { *(b as *mut usize) = k; } b }).collect();
    assert!(system().blocks.is_empty() && system().given == 2);
    for (k, b) in blocks.iter().enumerate() { assert_eq!(unsafe { *(*b as *const usize) }, k); heap.free(*b) }
}

/// Waves of different sizes use the units of the ones before.
#[test]
fn waves_do_not_add_up() {
    let heap = Heap::new(4, false);
    let mut r = Random(77);
    let wave = 4 << 20;
    for round in 0..100 {
        let size = 1 + r.below(2048);
        let mut blocks: Vec<usize> = (0..wave / size.next_multiple_of(16)).map(|_| heap.malloc(size)).collect();
        // Sometimes a few live on, spread over all units.
        let stay: Vec<usize> = if round % 5 == 0 { blocks.iter().copied().step_by(1000).collect() } else { vec![] };
        let mut k = 0;
        blocks.retain(|_| { k += 1; stay.is_empty() || k % 1000 != 1 });
        for b in blocks { heap.free(b) }
        for b in stay { heap.free(b) }
    }
    assert!(heap.units() < wave * 3 / 2, "{} bytes of units for waves of {wave}", heap.units());
}

#[test]
fn growing_stays_in_place_within_a_size() {
    let heap = Heap::new(1, false);
    let p = heap.malloc(17);
    assert_eq!((heap.realloc(p, 32), heap.realloc(p, 1), system().calls), (p, p, 0));
    assert_ne!(heap.realloc(p, 33), p);
    // The last one freed is the next one given.
    assert_eq!(heap.malloc(20), p);
}
#[test]
fn too_much_is_refused() {
    let heap = Heap::new(1, false);
    let p = heap.malloc(100);
    assert_eq!((heap.malloc(isize::MAX as usize), heap.realloc(p, isize::MAX as usize), heap.malloc(usize::MAX)), (0, 0, 0));
    heap.free(p);
    assert_eq!(heap.malloc(100), p);
}

/// A block of no bytes is one of 16, so it takes a waiting one and leaves the others where they are.
#[test]
fn nothing_has_an_address() {
    let heap = Heap::new(1, false);
    let held: Vec<usize> = (0..100).map(|_| heap.malloc(16)).collect();
    for &p in &held { heap.free(p) }
    let units = heap.units();
    let mut all = vec![];
    for i in 0..100 { all.push(if i % 2 == 0 { heap.malloc(0) } else { heap.realloc(0, 0) }) }
    assert_eq!(heap.units(), units, "100 blocks were free");
    all.sort_unstable();
    let mut same = held.clone();
    same.sort_unstable();
    assert_eq!(all, same, "each of them was used again, once");
    for &p in &all { heap.free(p) }
    for _ in 0..5000 {
        let p = heap.malloc(0);
        assert_ne!(p, 0);
        heap.free(p);
    }
    assert_eq!(heap.units(), units);
}
