// A number of one variant lies where another has a length: made in registers by one of two ways, then stored.
#[derive(Debug, Clone, Copy)]
enum Op<'a> { Push(i64), Load(usize), Binary(&'a str), Print }
#[inline(never)]
fn value(token: &str, known: &[&str], code: &mut Vec<Op>) -> Result<(), String> {
    let op = if let Ok(number) = token.parse() { Op::Push(number) } else {
        let slot = known.iter().position(|k| *k == token);
        Op::Load(slot.ok_or_else(|| format!("no {token}"))?)
    };
    code.push(op);
    Ok(())
}
#[inline(never)]
fn plain(c: bool, x: i64, y: usize, code: &mut Vec<Op>) { let op = if c { Op::Push(x) } else { Op::Load(y) }; code.push(op); }
fn main() {
    let mut code = vec![Op::Print, Op::Binary("+")];
    println!("{:?}", value("7", &["a", "b"], &mut code)); println!("{:?}", value("b", &["a", "b"], &mut code)); println!("{:?}", value("c", &["a", "b"], &mut code));
    plain(true, 5, 6, &mut code); plain(false, 5, 6, &mut code);
    println!("{code:?}");
}
