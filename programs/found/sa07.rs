// PANIC LOCATION, both modes. Both exit 101, but Tovi reports column 55 on the caller line (past its end), rustc 30.
// Place: std.tovi div_ceil. Library method positions leak into the caller. Also reproduced with ilog(1) and smaller widths.
fn f(x:u128){println!("{}",x.div_ceil(0));}
fn main(){f(1);}
