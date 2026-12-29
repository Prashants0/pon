use std::collections::BTreeMap;

fn main() {
    let m1 = BTreeMap::from([(0usize, 10), (1, 20)]);
    let mut r1 = 0usize..=0;
    let _ = r1.next_back();
    let m2 = BTreeMap::from([(0u8, 10), (255u8, 20)]);
    let mut r2 = 255u8..=255;
    let _ = r2.next();
    println!("{:?} {:?}", m1.range(r1).collect::<Vec<_>>(), m2.range(r2).collect::<Vec<_>>());
}
