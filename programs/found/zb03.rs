// Kind: wrong result (wrong drop order in both debug and --release)
// Severity: high (wrong drop order when destructuring temporary or local arrays with wildcards)
// rustc --edition 2024 (debug and -O): drops remaining unmoved sub-slices in reverse order:
//   let3: d3, d1, got 2, d2
//   let5: d4, d5, d1, d2, got 3, d3
//   match: got 2, d2, d3, d1
//   local: got 2, d2, d3, d1
// pon55 (debug and --release): drops remaining elements in forward order (d1 then d3; d1, d2, d4, d5).
// Source: crates/pon_front/src/lower/choose.rs (`prepare`/`choose`/`unpack`) and
// crates/pon_front/src/lower/own.rs (`drop_value` for `Kind::Array` iterates forward with `every`).
struct D(i32);
impl Drop for D {
    fn drop(&mut self) {
        println!("d{}", self.0);
    }
}

fn main() {
    println!("let3:");
    {
        let [_, b, _] = [D(1), D(2), D(3)];
        println!("got {}", b.0);
    }
    println!("let5:");
    {
        let [_, _, b, _, _] = [D(1), D(2), D(3), D(4), D(5)];
        println!("got {}", b.0);
    }
    println!("match:");
    {
        match [D(1), D(2), D(3)] {
            [_, b, _] => println!("got {}", b.0),
        }
    }
    println!("local:");
    {
        let a = [D(1), D(2), D(3)];
        let [_, b, _] = a;
        println!("got {}", b.0);
    }
}
