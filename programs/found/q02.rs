// rustc --edition=2024 rejects with E0594 (immutable in pattern guard). Tovi prints 3.
fn main(){match 1 {mut x if match 2 {y if {x+=y;true}=>true,_=>false}=>println!("{x}"),_=>{}}}
