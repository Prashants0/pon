// Kind: wrong result (wrong drop order in both debug and --release)
// Severity: high (affects fn, closure, block, if-branch, and match-arm tail expressions)
// rustc --edition 2024 (debug and -O): drops tail-expression temporary `d3` before unfinished arg `d6`:
//   fn:
//   d3
//   d6
//   d2
//   d4
//   block:
//   d3
//   d6
//   d2
//   closure:
//   d3
//   d6
//   d2
//   d4
// pon55 (debug and --release): drops `d6` before `d3` in all three.
// Source: crates/pon_front/src/lower.rs (`Lower::block` before tail `b.c`) and
// crates/pon_front/src/lower/own.rs (`own_temporary` moves temporaries before `flight` values even
// inside a block tail expression, whereas edition 2024 drops them in reverse evaluation order).
struct D(i32);
impl Drop for D {
    fn drop(&mut self) {
        println!("d{}", self.0);
    }
}
impl D {
    fn r(&self) -> i32 {
        self.0
    }
}
fn d(n: i32) -> D {
    D(n)
}
fn f3(a: D, _b: i32, _c: D) -> D {
    a
}

fn in_fn(x: D) -> D {
    let _l = d(2);
    f3(x, d(3).r(), {
        if true {
            return d(4);
        }
        d(9)
    })
}

fn in_block() {
    let _v = {
        let x = d(6);
        let _l = d(2);
        f3(x, d(3).r(), {
            if true {
                return;
            }
            d(9)
        })
    };
}

fn main() {
    println!("fn:");
    let _ = in_fn(d(6));
    println!("block:");
    in_block();
    println!("closure:");
    let cl = |x: D| -> D {
        let _l = d(2);
        f3(x, d(3).r(), {
            if true {
                return d(4);
            }
            d(9)
        })
    };
    let _ = cl(d(6));
}
