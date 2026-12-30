// A `Result` whose parts both own something.
#[derive(Debug)]
struct D(String);
impl Drop for D {
    fn drop(&mut self) {
        println!("d{}", self.0)
    }
}
fn d(s: &str) -> D {
    D(s.into())
}
fn main() {
    let r: Result<D, D> = Err(d("1"));
    let q = r.map_err(|e| {
        println!("m");
        e
    });
    let p: Result<D, D> = Ok(d("2"));
    let a = [q, p];
    for x in a {
        match x {
            Ok(d) => println!("ok {d:?}"),
            Err(d) => println!("err {d:?}"),
        }
    }
}
