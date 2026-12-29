use std::f64::consts::PI;

trait Shape {
    fn name(&self) -> &'static str;
    fn area(&self) -> f64;
    fn perimeter(&self) -> f64;
}

struct Circle {
    radius: f64,
}

impl Shape for Circle {
    fn name(&self) -> &'static str {
        "Circle"
    }
    fn area(&self) -> f64 {
        PI * self.radius.powi(2)
    }
    fn perimeter(&self) -> f64 {
        2.0 * PI * self.radius
    }
}

struct Rectangle {
    width: f64,
    height: f64,
}

impl Shape for Rectangle {
    fn name(&self) -> &'static str {
        "Rectangle"
    }
    fn area(&self) -> f64 {
        self.width * self.height
    }
    fn perimeter(&self) -> f64 {
        2.0 * (self.width + self.height)
    }
}

struct RightTriangle {
    base: f64,
    height: f64,
}

impl Shape for RightTriangle {
    fn name(&self) -> &'static str {
        "Right triangle"
    }
    fn area(&self) -> f64 {
        self.base * self.height / 2.0
    }
    fn perimeter(&self) -> f64 {
        self.base + self.height + self.base.hypot(self.height)
    }
}

fn main() {
    let mut shapes: Vec<Box<dyn Shape>> = Vec::new();
    for (a, b) in [(3.0, 4.0), (1.5, 2.0), (2.0, 7.0)] {
        shapes.push(Box::new(Rectangle {
            width: a,
            height: b,
        }));
        shapes.push(Box::new(Circle { radius: a }));
        shapes.push(Box::new(RightTriangle { base: a, height: b }));
    }
    shapes.sort_by(|a, b| {
        a.name()
            .cmp(b.name())
            .then_with(|| a.area().total_cmp(&b.area()))
    });

    println!("{:<16} {:>10} {:>10}", "Shape", "Area", "Perimeter");
    for group in shapes.chunk_by(|a, b| a.name() == b.name()) {
        let mut area = 0.0;
        let mut perimeter = 0.0;
        for shape in group {
            area += shape.area();
            perimeter += shape.perimeter();
            println!(
                "{:<16} {:10.2} {:10.2}",
                shape.name(),
                shape.area(),
                shape.perimeter()
            );
        }
        println!(
            "Subtotal ({})     {area:10.2} {perimeter:10.2}",
            group.len()
        );
    }
}
