// zb02: drop order of tail expressions with early exits (edition 2024).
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
fn f4(_a: i32, _b: D, _c: i32, _d: D) -> i32 {
    0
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

fn nested_in_tail() -> D {
    f3(d(1), d(2).r(), f3(d(3), d(4).r(), { return d(9) }))
}

fn cond_in_tail() {
    if f4(d(1).r(), d(2), d(3).r(), { return }) == 0 {}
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
    println!("nested:");
    let _ = nested_in_tail();
    println!("cond:");
    cond_in_tail();
}
