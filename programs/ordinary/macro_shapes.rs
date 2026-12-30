//! Shapes: `dyn` objects registered by a macro, with tests that compare floats.
use std::f64::consts::PI;
use std::fmt::{self, Debug};

trait Shape: Debug {
    fn area(&self) -> f64;
    fn perimeter(&self) -> f64;
    fn name(&self) -> &'static str;
    fn scaled(&self, by: f64) -> Box<dyn Shape>;
}

macro_rules! shape {
    ($name:ident { $($field:ident),+ } area: $area:expr, perimeter: $per:expr $(, also: { $($extra:item)* })?) => {
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name { $(pub $field: f64),+ }
        impl $name {
            pub fn new($($field: f64),+) -> Self {
                $(debug_assert!($field >= 0.0, "{} of {} is {}", stringify!($field), stringify!($name), $field);)+
                Self { $($field),+ }
            }
            $($($extra)*)?
        }
        impl Shape for $name {
            fn area(&self) -> f64 { let $name { $($field),+ } = *self; $area }
            fn perimeter(&self) -> f64 { let Self { $($field),+ } = *self; $per }
            fn name(&self) -> &'static str { stringify!($name) }
            fn scaled(&self, by: f64) -> Box<dyn Shape> { Box::new($name { $($field: self.$field * by),+ }) }
        }
    };
}

shape!(Circle { r } area: PI * r * r, perimeter: 2.0 * PI * r);
shape!(Rect { w, h } area: w * h, perimeter: 2.0 * (w + h), also: {
    /// All sides the same.
    pub fn square(side: f64) -> Self { Self::new(side, side) }
    pub fn is_square(&self) -> bool { self.w == self.h }
});
shape!(Triangle { a, b, c } area: {
    let s = (a + b + c) / 2.0;
    (s * (s - a) * (s - b) * (s - c)).sqrt()
}, perimeter: a + b + c);

macro_rules! make {
    ($name:expr, $args:expr; $($kind:ident($($x:ident),+)),+) => {
        match ($name, $args) {
            $((n, &[$($x),+]) if n.eq_ignore_ascii_case(stringify!($kind)) => Ok(Box::new($kind::new($($x),+)) as Box<dyn Shape>),)+
            (n, a) => Err(format!("no shape {n} with {} numbers", a.len())),
        }
    };
}
fn parse(line: &str) -> Result<Box<dyn Shape>, String> {
    let mut words = line.split_ascii_whitespace();
    let kind = words.next().ok_or("empty line")?;
    let numbers = words.map(|w| w.parse::<f64>().map_err(|e| format!("{w}: {e}"))).collect::<Result<Vec<_>, _>>()?;
    make!(kind, numbers.as_slice(); Circle(r), Rect(w, h), Triangle(a, b, c))
}

struct Table<'a>(&'a [Box<dyn Shape>]);
impl fmt::Display for Table<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        macro_rules! row { ($($cell:expr),+ => $($w:literal)+) => { writeln!(f, concat!("|", $("{:>", $w, "}|"),+), $($cell),+) }; }
        row!("shape", "area", "around" => 10 9 9)?;
        for s in self.0 {
            row!(s.name(), format!("{:.3}", s.area()), format!("{:.2}", s.perimeter()) => 10 9 9)?;
        }
        Ok(())
    }
}

fn main() {
    let mut all = Vec::new();
    for line in "circle 1\nrect 2 3.5\nTRIANGLE 3 4 5\nrect 2\nblob 1\ncircle x\n\nrect 1 1".split('\n') {
        match parse(line) {
            Ok(s) => all.push(s),
            Err(e) => println!("{line:?}: {e}"),
        }
    }
    all.sort_by(|a, b| b.area().partial_cmp(&a.area()).unwrap());
    print!("{}", Table(&all));
    let twice: Vec<_> = all.iter().map(|s| s.scaled(2.0)).collect();
    println!("{}", Table(&twice));
    println!("{:?} {}", twice[0], Rect::square(2.0).is_square());
    let total: f64 = all.iter().map(|s| s.area()).sum();
    println!("{total:.5}");
}

#[cfg(test)]
mod tests {
    use super::*;
    macro_rules! assert_close {
        ($a:expr, $b:expr $(,)?) => { assert_close!($a, $b, 1e-9) };
        ($a:expr, $b:expr, $e:expr $(,)?) => { match (&$a, &$b) { (a, b) => assert!((*a - *b).abs() <= $e, "`{}` is {a:?}, not {b:?}", stringify!($a)) } };
    }
    #[test]
    fn areas() {
        assert_close!(Triangle::new(3.0, 4.0, 5.0).area(), 6.0);
        assert_close!(Circle::new(1.0).perimeter(), 6.28, 0.01);
        assert_close!(Rect::square(3.0).scaled(0.5).area(), 2.25,);
    }
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "r of Circle is -1")]
    fn negative() { Circle::new(-1.0); }
}
