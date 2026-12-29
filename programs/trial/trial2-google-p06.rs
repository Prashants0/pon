use std::collections::BTreeMap;
use std::f64::consts::PI;

trait Shape {
    fn name(&self) -> &str;
    fn kind(&self) -> &'static str;
    fn area(&self) -> f64;
    fn perimeter(&self) -> f64;
}

struct Circle { name: &'static str, r: f64 }
impl Shape for Circle {
    fn name(&self) -> &str { self.name }
    fn kind(&self) -> &'static str { "Circle" }
    fn area(&self) -> f64 { PI * self.r * self.r }
    fn perimeter(&self) -> f64 { 2.0 * PI * self.r }
}

struct Rectangle { name: &'static str, w: f64, h: f64 }
impl Shape for Rectangle {
    fn name(&self) -> &str { self.name }
    fn kind(&self) -> &'static str { "Rectangle" }
    fn area(&self) -> f64 { self.w * self.h }
    fn perimeter(&self) -> f64 { 2.0 * (self.w + self.h) }
}

struct Triangle { name: &'static str, a: f64, b: f64, c: f64 }
impl Shape for Triangle {
    fn name(&self) -> &str { self.name }
    fn kind(&self) -> &'static str { "Triangle" }
    fn area(&self) -> f64 {
        let s = self.perimeter() / 2.0;
        (s * (s - self.a) * (s - self.b) * (s - self.c)).sqrt()
    }
    fn perimeter(&self) -> f64 { self.a + self.b + self.c }
}

struct RegularPoly { name: &'static str, sides: usize, side_len: f64 }
impl Shape for RegularPoly {
    fn name(&self) -> &str { self.name }
    fn kind(&self) -> &'static str { "Polygon" }
    fn area(&self) -> f64 {
        let n = self.sides as f64;
        (n * self.side_len * self.side_len) / (4.0 * (PI / n).tan())
    }
    fn perimeter(&self) -> f64 { self.sides as f64 * self.side_len }
}

fn main() {
    let mut shapes: Vec<Box<dyn Shape>> = vec![
        Box::new(Circle { name: "small-disc", r: 2.5 }),
        Box::new(Circle { name: "platter", r: 5.0 }),
        Box::new(Rectangle { name: "card", w: 4.0, h: 6.0 }),
        Box::new(Rectangle { name: "banner", w: 12.0, h: 3.5 }),
        Box::new(Rectangle { name: "square-tile", w: 5.0, h: 5.0 }),
        Box::new(Triangle { name: "right-345", a: 3.0, b: 4.0, c: 5.0 }),
        Box::new(Triangle { name: "heron-789", a: 7.0, b: 8.0, c: 9.0 }),
        Box::new(RegularPoly { name: "hex-nut", sides: 6, side_len: 3.0 }),
        Box::new(RegularPoly { name: "pent-badge", sides: 5, side_len: 4.0 }),
    ];

    shapes.sort_by(|a, b| b.area().total_cmp(&a.area()).then_with(|| a.name().cmp(b.name())));

    println!("=== Shapes Sorted by Area (Descending) ===");
    println!("{:<14} {:<10} {:>10} {:>10}", "Name", "Kind", "Area", "Perimeter");
    println!("{}", "-".repeat(48));
    for s in &shapes {
        println!("{:<14} {:<10} {:>10.2} {:>10.2}", s.name(), s.kind(), s.area(), s.perimeter());
    }

    let mut groups: BTreeMap<&'static str, Vec<&dyn Shape>> = BTreeMap::new();
    for s in &shapes {
        groups.entry(s.kind()).or_default().push(s.as_ref());
    }

    println!("\n=== Grouped Summary ===");
    println!("{:<10} {:>5} {:>11} {:>11}", "Kind", "Count", "Total Area", "Avg Perim");
    println!("{}", "-".repeat(42));
    let mut grand_area = 0.0;
    let mut grand_perim = 0.0;
    for (kind, items) in &groups {
        let sum_a: f64 = items.iter().map(|s| s.area()).sum();
        let sum_p: f64 = items.iter().map(|s| s.perimeter()).sum();
        grand_area += sum_a;
        grand_perim += sum_p;
        println!("{:<10} {:>5} {:>11.2} {:>11.2}", kind, items.len(), sum_a, sum_p / items.len() as f64);
    }
    println!("{}", "-".repeat(42));
    println!("{:<10} {:>5} {:>11.2} {:>11.2}", "TOTAL", shapes.len(), grand_area, grand_perim / shapes.len() as f64);
}
