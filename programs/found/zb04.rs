// zb04: imported unit variant of a multi-variant enum is refutable in let/fn/for/closure patterns (E0005).
enum E {
    V,
    W,
}
use E::V;

fn take(V: E) {
    println!("fn ok");
}

fn main() {
    let V = E::W;
    take(E::W);
    for V in [E::V, E::W] {
        println!("for ok");
    }
    let f = |V: E| println!("closure ok");
    f(E::W);
}
