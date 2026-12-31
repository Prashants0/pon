// Fault (Medium): Constant-table load folding emits an ill-typed `Op::Const(42)`
// with `ty = Ty::Bool`, violating `tovi_ssa::verify` (`c >> node.ty.bits() == 0`).
// Place: crates/tovi_opt/src/walk.rs:1100-1114.
//
// How to see it:
//   Lower and optimize `f` through `tovi_opt::optimize` (in either debug or release)
//   and run `tovi_ssa::verify::verify(&func)`.
//   Fails with: `b0: Value(..) is badly typed: Node { op: Const(42), ty: Bool }`.
//   (The `Bounds(2, 2)` node stays in `b1`, so `walk` still visits the following
//   `Load(Ty::Bool, TableAddr(0), 2)`, reads byte `42` from `T.1`, and hoists
//   `Const(42): Bool` into block 0.)

const T: ([bool; 2], u8) = ([true, false], 42);

fn two() -> usize { 2 }

fn f(flag: bool) -> bool {
    let i = two();
    if flag { T.0[i] } else { false }
}

fn main() {
    println!("{}", f(false));
}
