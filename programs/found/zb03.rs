// zb03: drop order of remaining array elements after destructuring with wildcards.
struct D(i32);
impl Drop for D {
    fn drop(&mut self) {
        println!("d{}", self.0);
    }
}
enum E {
    A(i32, [D; 3]),
    B(D),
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
    println!("nested:");
    {
        let [[_, b], [c, _], [_, _]] = [[D(1), D(2)], [D(3), D(4)], [D(5), D(6)]];
        println!("got {}{}", b.0, c.0);
    }
    println!("cond_miss:");
    {
        let a = [(0, D(1)), (0, D(2)), (2, D(3)), (0, D(4)), (0, D(5))];
        if let [_, _, (1, _b), _, _] = a {
            println!("hit");
        }
    }
    println!("enum:");
    {
        let e = E::A(1, [D(1), D(2), D(3)]);
        if let E::A(1, [_, _b, _]) = e {
            println!("hit");
        }
    }
}
