// Tovi refuses each `send` here: "`impl Fn` does not implement `Send`".
// Right (rustc 2024): valid, prints 1 2 3; the auto traits of the hidden type show through.
// Tovi never says a wrong yes here (it looks only at what is written behind `impl`), but the answer reads as a fact
// about the type. A program that gives the result of such a function to a thread will meet it often.
// Root cause: a hidden type is a type of its own that `auto_answer` does not look into (`else { return No }`).
// If it is to stay so: `error[unsupported]` with "write `impl Fn() -> i32 + Send`" helps, which Tovi accepts.
fn send<T: Send>(x: T) -> T { x }
fn one() -> impl Fn() -> i32 { || 1 }
fn two(n: i32) -> impl Fn() -> i32 { move || n }
fn three() -> impl Iterator<Item = i32> { (0..3).map(|x| x + 1) }
fn main() {
    println!("{}", send(one())());
    println!("{}", send(two(2))());
    let i = three();
    println!("{}", send(move || i.last().unwrap())());
}
