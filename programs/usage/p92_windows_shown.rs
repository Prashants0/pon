fn main() {
    let x = [1u8, 2, 3, 4]; let mut w = x.array_windows::<2>(); println!("{w:?}"); w.next(); println!("{w:?}"); w.next_back(); println!("{w:?} {:?}", w.clone()); w.next(); println!("{w:?}"); println!("{:?}", x.array_windows::<9>()); println!("{:#?}", x.array_windows::<4>());
    let mut y = [1, 1, 2, 3, 3]; let mut c = y.chunk_by_mut(|a, b| a == b); println!("{c:?}"); c.next(); println!("{c:?}"); c.next_back(); println!("{c:?}"); c.next(); println!("{c:?}"); c.next(); println!("{c:?}");
    let mut c = y.chunk_by(|a, b| a == b); println!("{c:?}"); c.next(); println!("{c:?}"); c.next_back(); println!("{c:?}"); c.next(); println!("{c:?}"); 
}
