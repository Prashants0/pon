//! Optimized SSA to ARM64: instruction selection, register allocation, emission.
//! See "Optimizer" in docs/DESIGN.md.
//!
//! 1. `cfg`: dominators, loops, block frequencies and layout.
//! 2. `isel`: one backward pass turns SSA into instructions over virtual
//!    registers, folding operands into their users.
//! 3. `ra`: a greedy allocator with eviction by spill weight and splitting
//!    along loops, calls and blocks. See there for why and how.
//! 4. `out`: moves, frame, branches, trap stubs, encoding.
//!
//! `check` verifies the result of 3 and 4 in tests.
//!
//! Functions follow the conventions in `pon_codegen`, so code from both tiers
//! can be mixed freely.
mod cfg;
mod check;
mod enc;
mod isel;
mod out;
mod ra;

use pon_ir::{CompiledFn, Platform};
use pon_ssa::Func;
use std::cell::Cell;

const NONE: u32 = u32::MAX;

#[derive(Default)]
struct Emitter { cfg: cfg::Cfg, isel: isel::Isel, ra: ra::Ra, out: out::Out }

thread_local! {
    /// Only buffers are kept between functions; each step clears its own.
    static EMITTER: Cell<Option<Box<Emitter>>> = const { Cell::new(None) };
}

impl Emitter {
    /// Returns the block where the frame should be set up, if not the entry.
    fn graph(&mut self, f: &Func) -> Option<u32> {
        self.cfg.build(f);
        // Addresses of slots may be needed anywhere, so they need the frame
        // from the start.
        if !f.slots.is_empty() { return None; }
        // In functions that make calls, the frame may be set up after an
        // early exit. Decided now, so that values can be split there.
        let calls = |b: u32| f.blocks.get(b as usize).is_some_and(|b| b.nodes.iter().any(|&v| isel::is_call(f, v)));
        out::frame_block(&self.cfg, calls).filter(|&b| b != 0)
    }

    fn run(&mut self, f: &Func, linux: bool) -> CompiledFn {
        let frame = self.graph(f);
        self.isel.linux = linux;
        self.out.linux = linux;
        self.isel.run(f, &self.cfg, frame);
        self.ra.run(f, &self.cfg, &self.isel, frame);
        self.out.run(f, &self.cfg, &self.isel, &self.ra, frame)
    }
}

/// Pure, deterministic and thread-safe.
pub fn emit(f: &Func) -> CompiledFn {
    emit_for(f, Platform::host())
}

fn arm64(f: &Func, platform: Platform) -> CompiledFn {
    let mut e = EMITTER.take().unwrap_or_default();
    e.out.lse = platform.has_lse();
    let c = e.run(f, platform.os() == pon_ir::Os::Linux);
    EMITTER.set(Some(e));
    c
}

/// Emit optimized SSA `f` for `platform`.
pub fn emit_for(f: &Func, platform: Platform) -> CompiledFn {
    match platform {
        Platform::MacArm64 | Platform::LinuxArm64 => arm64(f, platform),
        other => unimplemented!("pon_emit does not support target {} yet", other.triple()),
    }
}

/// `emit`, followed by a proof that every instruction finds its operands in
/// the registers it reads. For tests; much slower.
#[doc(hidden)]
pub fn emit_checked(f: &Func) -> Result<CompiledFn, String> { emit_limited(f, 0) }

/// `emit_checked` with the allocator's fallbacks for huge functions (1) or
/// for reaching its work limit (2).
#[doc(hidden)]
pub fn emit_limited(f: &Func, force: u32) -> Result<CompiledFn, String> {
    let mut e = Emitter::default();
    e.out.lse = Platform::host().has_lse();
    e.ra.force = force;
    e.out.trace = Some(check::Trace::default());
    let c = e.run(f, Platform::host().os() == pon_ir::Os::Linux);
    let t = e.out.trace.as_ref().unwrap();
    check::check(t, &e.cfg, &e.isel).map_err(|m| format!("{m}\n{}", check::dump(t, &e.cfg, &e.isel)))?;
    Ok(c)
}

/// Seconds spent in each of the four steps.
#[doc(hidden)]
pub fn timings(f: &Func) -> [f64; 4] {
    let mut e = EMITTER.take().unwrap_or_default();
    let now = std::time::Instant::now;
    let t0 = now();
    let frame = e.graph(f);
    let t1 = now();
    e.isel.linux = Platform::host().os() == pon_ir::Os::Linux;
    e.out.linux = e.isel.linux;
    e.isel.run(f, &e.cfg, frame);
    let t2 = now();
    e.ra.run(f, &e.cfg, &e.isel, frame);
    let t3 = now();
    std::hint::black_box(e.out.run(f, &e.cfg, &e.isel, &e.ra, frame));
    let t4 = now();
    EMITTER.set(Some(e));
    [t1 - t0, t2 - t1, t3 - t2, t4 - t3].map(|d| d.as_secs_f64())
}
