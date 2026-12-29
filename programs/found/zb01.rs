// Zero-sized elements converted between Box<[()]>, Vec<()>, and Rc<[()]> must not copy len bytes.
use std::rc::Rc;

fn main() {
    let b: Box<[()]> = vec![(); 4].into_boxed_slice();
    let mut v = b.into_vec();
    for _ in 0..20_000_000 {
        v.push(());
    }
    let r: Rc<[()]> = Rc::from(v);
    println!("{}", r.len());
}
