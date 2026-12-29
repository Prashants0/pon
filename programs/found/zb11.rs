// zb11: String + &str + { return } and let-else with diverging None?.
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

fn h() -> Result<(), i32> {
    let Some(_x) = None::<i32> else {
        Err(7)?
    };
    Ok(())
}

fn main() {
    f();
    println!("{:?} {:?}", g(), h());
}
