// rustc (edition 2024, debug & -O): prints 78
// tovi65 (debug & --release): error[internal-error]: internal compiler error: the type `<#0 as Iterator>.Item` is not known (MAX_DEPTH = 24 in traits.rs; at 64+ maps, error[unknown-type])
fn main() {
    let s: i32 = (0..3)
        .map(|x| x + 1).map(|x| x + 1).map(|x| x + 1).map(|x| x + 1).map(|x| x + 1)
        .map(|x| x + 1).map(|x| x + 1).map(|x| x + 1).map(|x| x + 1).map(|x| x + 1)
        .map(|x| x + 1).map(|x| x + 1).map(|x| x + 1).map(|x| x + 1).map(|x| x + 1)
        .map(|x| x + 1).map(|x| x + 1).map(|x| x + 1).map(|x| x + 1).map(|x| x + 1)
        .map(|x| x + 1).map(|x| x + 1).map(|x| x + 1).map(|x| x + 1).map(|x| x + 1)
        .sum();
    println!("{}", s);
}
