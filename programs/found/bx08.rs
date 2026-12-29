// Guarded ranges, strings and slices sharing a fallback. Repeat the rows with disjoint ranges to measure scaling.
fn f(i:i32,s:&str,x:&[i32])->i32 {
    match (i,s,x) {
        (0..=2,"s0",[a,..]) if *a>0 => 0,
        (3..=5,"s1",[a,..]) if *a>0 => 1,
        (6..=8,"s2",[a,..]) if *a>0 => 2,
        _ => -1
    }
}
fn main(){ for i in 0..3 { println!("{}",f(i,"s2",&[1,2])); } }
