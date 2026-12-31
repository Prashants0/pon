// A cloth of points held together by springs.
#[derive(Clone, Copy, Default)]
struct Point { pos: [f64; 3], old: [f64; 3], force: [f64; 3] }

struct Cloth { points: Vec<Point>, width: usize, height: usize }
impl Cloth {
    fn new(width: usize, height: usize) -> Cloth {
        let mut points = vec![];
        for y in 0..height { for x in 0..width { let p = [x as f64, 0.0, y as f64]; points.push(Point { pos: p, old: p, force: [0.0; 3] }); } }
        Cloth { points, width, height }
    }
    fn pull(&mut self, a: usize, b: usize) {
        let (p, q) = (self.points[a].pos, self.points[b].pos);
        let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let f = 40.0 * (len - 1.0) / len;
        for k in 0..3 {
            self.points[a].force[k] += d[k] * f;
            self.points[b].force[k] -= d[k] * f;
        }
    }
    fn step(&mut self, dt: f64) {
        for p in self.points.iter_mut() { p.force = [0.0, -1.0, 0.0]; }
        for y in 0..self.height { for x in 0..self.width {
            let i = y * self.width + x;
            if x + 1 < self.width { self.pull(i, i + 1); }
            if y + 1 < self.height { self.pull(i, i + self.width); }
        } }
        for (i, p) in self.points.iter_mut().enumerate() {
            if i < self.width { continue; }
            for k in 0..3 {
                let now = p.pos[k];
                p.pos[k] = now + (now - p.old[k]) * 0.99 + p.force[k] * dt * dt;
                p.old[k] = now;
            }
        }
    }
}

fn main() {
    let mut c = Cloth::new(30, 30);
    for _ in 0..2000 { c.step(0.01); }
    let mut low = 0.0;
    for p in &c.points { if p.pos[1] < low { low = p.pos[1]; } }
    println!("{low:.9} {:?}", c.points[899].pos);
}
