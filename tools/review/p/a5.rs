// which of these stops in debug
fn main() { let v = vec![(); usize::MAX]; let k = usize::MAX - 70; let w: usize = std::env::args().count(); let _ = w;
    println!("{:?}", v.get(k)); println!("{:?}", v[..k].last()); println!("{:?}", v[..k].iter().next_back()); println!("{:?}", v[k..].first()); println!("{:?}", v[..k].split_last().map(|x| x.1.len())); println!("{:?}", v.iter().skip(k).next());
    println!("{:?}", v[..k].iter().enumerate().next_back()); println!("{:?}", v.chunks(k).next().map(|c| c.len())); println!("{:?}", v.windows(k).next().map(|c| c.len())); println!("{:?}", v.rchunks(k).next().map(|c| c.len()));
    println!("{}", v[..k].to_vec().len()); println!("{:?}", v[..k].iter().rev().next()); println!("{:?}", v.iter().nth(k)); println!("{:?}", v.iter().nth_back(k)); let mut m = v.clone(); m.truncate(k); println!("{:?}", m.iter_mut().nth(k - 1)); println!("{}", m.into_iter().len()); }
