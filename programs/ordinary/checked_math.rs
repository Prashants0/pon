use std::collections::HashMap;
use std::hint::black_box;
use std::mem::{self, Discriminant};
use std::num::{IntErrorKind, NonZeroI32, NonZeroU32, NonZeroUsize, Saturating, Wrapping};

#[derive(Debug)]
enum Op {
    Add(i32),
    Sub(i32),
    Mul(NonZeroI32),
    Reset,
}

#[repr(i32)]
enum Level {
    Low = -10,
    Mid = 0,
    High = 25,
}

struct Guard {
    id: u32,
}

impl Drop for Guard {
    fn drop(&mut self) {
        println!("guard {} dropped", self.id);
    }
}

fn hash_bytes(bytes: &[u8]) -> u32 {
    let mut h = Wrapping(2166136261u32);
    let prime = Wrapping(16777619u32);
    for &b in bytes {
        h ^= Wrapping(b as u32);
        h *= prime;
    }
    let mixed = h ^ (h >> 16);
    black_box(mixed.0)
}

fn clamp_energy(events: &[i32]) -> i32 {
    let mut acc = Saturating(50i32);
    for &delta in events {
        if delta >= 0 {
            acc += Saturating(delta);
        } else {
            acc -= Saturating(-delta);
        }
    }
    acc.0
}

fn parse_positive_stride(text: &str) -> Result<NonZeroUsize, IntErrorKind> {
    text.parse::<NonZeroUsize>().map_err(|e| *e.kind())
}

fn main() {
    // 1. Wrapping arithmetic + black_box
    let h1 = hash_bytes(b"tovi-std");
    let h2 = hash_bytes(b"tovi-std!");
    println!("hashes={h1:x} {h2:x}");

    // 2. Saturating arithmetic
    let e1 = clamp_energy(&[100, i32::MAX, -20]);
    let e2 = clamp_energy(&[-100, i32::MIN + 1, 5]);
    println!("energy={e1} {e2}");

    // 3. NonZero types and ParseIntError::kind
    for raw in ["8", "0", "", "abc", "-3", "999999999999999999999999"] {
        println!("stride({raw:?})={:?}", parse_positive_stride(raw));
    }
    let base = NonZeroU32::new(4).unwrap();
    let step = NonZeroU32::new(3).unwrap();
    println!(
        "nz: pow2={} prod={:?} sat={} min={} max={}",
        base.is_power_of_two(),
        base.checked_mul(step),
        base.saturating_pow(20),
        NonZeroU32::MIN,
        NonZeroU32::MAX
    );

    // 4. mem::discriminant + HashMap keyed by Discriminant<Op>
    let ops = [
        Op::Add(5),
        Op::Add(9),
        Op::Sub(2),
        Op::Mul(NonZeroI32::new(-3).unwrap()),
        Op::Reset,
        Op::Add(1),
    ];
    let mut counts: HashMap<Discriminant<Op>, usize> = HashMap::new();
    let mut acc = 0i32;
    for op in &ops {
        *counts.entry(mem::discriminant(op)).or_insert(0) += 1;
        match op {
            Op::Add(n) => acc += *n,
            Op::Sub(n) => acc -= *n,
            Op::Mul(n) => acc *= n.get(),
            Op::Reset => acc = 0,
        }
    }
    println!(
        "op_counts: add={} sub={} mul={} reset={} acc={}",
        counts[&mem::discriminant(&Op::Add(0))],
        counts[&mem::discriminant(&Op::Sub(0))],
        counts[&mem::discriminant(&Op::Mul(NonZeroI32::new(1).unwrap()))],
        counts[&mem::discriminant(&Op::Reset)],
        acc
    );
    println!(
        "levels: {:?} {:?} {:?}",
        mem::discriminant(&Level::Low),
        mem::discriminant(&Level::Mid),
        mem::discriminant(&Level::High)
    );

    // 5. mem::needs_drop + mem::forget
    println!(
        "needs_drop: i32={} NonZeroU32={} Op={} Guard={} [Guard;0]={}",
        mem::needs_drop::<i32>(),
        mem::needs_drop::<NonZeroU32>(),
        mem::needs_drop::<Op>(),
        mem::needs_drop::<Guard>(),
        mem::needs_drop::<[Guard; 0]>()
    );
    let g1 = Guard { id: 1 };
    let g2 = Guard { id: 2 };
    mem::forget(g1);
    drop(g2);
}
