// Kind: valid Rust refused (`error[no-value]` / `error[missing-return]` instead of accepting or `unsupported`)
// Severity: low-medium
// rustc --edition 2024 (debug and -O): accepts and prints `d2`, `d1`, `end` (exit 0).
// pon55: rejects `String + &str + { return }` with `error[no-value]: this never produces a value, so
// it cannot be used here`, and rejects `let Some(_) = ... else { None? };` with `error[missing-return]`.
struct D(i32);
impl Drop for D {
    fn drop(&mut self) {
        println!("d{}", self.0);
    }
}
impl D {
    fn s(&self) -> &str {
        "x"
    }
}

fn f() {
    let _s = String::from("a") + D(1).s() + {
        let _ = D(2);
        return;
    };
}

fn g() -> Option<()> {
    let Some(_x) = None::<i32> else {
        None?
    };
    Some(())
}

fn main() {
    f();
    let _ = g();
    println!("end");
}
