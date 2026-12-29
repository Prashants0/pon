// rustc --edition=2024 rejects with E0507 (move out of guard binding). Pon accepts, exits 0.
fn main(){match String::from("x"){x if match 1{y if {let z=x;true}=>true,_=>false}=>{},_=>{}}}
