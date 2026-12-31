// Results of the system and numbers as text: every conversion that goes through a function with `...`
use std::hint::black_box;
use std::collections::HashMap;
fn main() {
    for x in [0.1f64, 1e300, -2.5e-300, f64::MAX, f64::MIN_POSITIVE, 5e-324, 123456789.125, f64::NAN, f64::INFINITY, -0.0] {
        let x = black_box(x);
        println!("{x} {x:?} {x:e} {x:.3} {x:10.2}| {x:+} {x:<12.1}| {x:012.4}");
        println!("{:?} {:?} {:?} {:?} {:?}", x.sin(), x.cos(), x.exp(), x.ln(), x.tan());
        println!("{:?} {:?} {:?} {:?}", x.powf(1.5), x.hypot(3.0), x.atan2(2.0), x.cbrt());
        let y = x as f32; println!("{y} {y:?} {:?} {:?} {:?}", y.sin(), y.cos(), y.powi(3));
    }
    for s in ["1e5", "0.1", "-7.25", "abc", "1e400", "nan", "4.9e-324", "", "+3"] { println!("{:?} {:?}", s.parse::<f64>(), s.parse::<f32>()); }
    let mut m = HashMap::new(); for i in 0..2000u64 { *m.entry(i * 7919 % 613).or_insert(0) += i; }
    let mut k: Vec<_> = m.into_iter().collect(); k.sort(); println!("{:?}", &k[..20]);
    println!("{:?} {:?}", std::fs::read("no such file"), std::fs::File::open("no/such/folder/x").map_err(|e| (e.kind(), e.raw_os_error())).err());
    let p = std::env::temp_dir().join("pon_dw6.txt"); std::fs::write(&p, vec![7u8; 300000]).unwrap();
    println!("{} {:?}", std::fs::read(&p).unwrap().len(), std::fs::metadata(&p).unwrap().len()); std::fs::remove_file(&p).unwrap(); println!("{}", p.exists());
    std::process::exit(black_box(-7));
}
