// Vectors with operators: rays that hit spheres and are reflected.
use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Vec3 { x: f64, y: f64, z: f64 }
impl Add for Vec3 { type Output = Vec3; fn add(self, o: Vec3) -> Vec3 { Vec3 { x: self.x + o.x, y: self.y + o.y, z: self.z + o.z } } }
impl Sub for Vec3 { type Output = Vec3; fn sub(self, o: Vec3) -> Vec3 { Vec3 { x: self.x - o.x, y: self.y - o.y, z: self.z - o.z } } }
impl Mul<f64> for Vec3 { type Output = Vec3; fn mul(self, k: f64) -> Vec3 { Vec3 { x: self.x * k, y: self.y * k, z: self.z * k } } }
impl Neg for Vec3 { type Output = Vec3; fn neg(self) -> Vec3 { Vec3 { x: -self.x, y: -self.y, z: -self.z } } }
impl Vec3 {
    fn new(x: f64, y: f64, z: f64) -> Vec3 { Vec3 { x, y, z } }
    fn dot(self, o: Vec3) -> f64 { self.x * o.x + self.y * o.y + self.z * o.z }
    fn cross(self, o: Vec3) -> Vec3 { Vec3::new(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x) }
    fn unit(self) -> Vec3 { self * (1.0 / self.dot(self).sqrt()) }
}
struct Sphere { at: Vec3, radius: f64, light: f64 }

fn hit(from: Vec3, to: Vec3, s: &Sphere) -> Option<f64> {
    let d = from - s.at;
    let b = d.dot(to);
    let c = d.dot(d) - s.radius * s.radius;
    let q = b * b - c;
    if q < 0.0 { return None; }
    let t = -b - q.sqrt();
    if t > 1e-6 { Some(t) } else { None }
}

fn trace(mut from: Vec3, mut to: Vec3, spheres: &[Sphere]) -> f64 {
    let mut light = 0.0;
    let mut weight = 1.0;
    for _ in 0..4 {
        let mut best: Option<(f64, usize)> = None;
        for (i, s) in spheres.iter().enumerate() {
            if let Some(t) = hit(from, to, s) {
                if best.is_none_or(|b| t < b.0) { best = Some((t, i)); }
            }
        }
        let Some((t, i)) = best else { return light + weight * (0.5 + 0.5 * to.y); };
        let s = &spheres[i];
        let at = from + to * t;
        let normal = (at - s.at) * (1.0 / s.radius);
        light += weight * s.light;
        weight *= 0.6;
        to = (to - normal * (2.0 * to.dot(normal))).unit();
        from = at;
    }
    light
}

fn main() {
    let mut spheres = Vec::new();
    for i in 0..12 {
        let f = i as f64;
        spheres.push(Sphere { at: Vec3::new((f * 1.7) % 6.0 - 3.0, (f * 2.3) % 4.0 - 2.0, 5.0 + (f * 0.9) % 3.0), radius: 0.4 + (f * 0.13) % 0.5, light: (f * 0.31) % 1.0 });
    }
    let up = Vec3::new(0.0, 1.0, 0.0);
    let ahead = Vec3::new(0.1, 0.05, 1.0).unit();
    let right = up.cross(ahead).unit();
    let top = ahead.cross(right);
    let mut sum = 0.0;
    let n = 400;
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f64 / n as f64 - 0.5, y as f64 / n as f64 - 0.5);
            sum += trace(Vec3::new(0.0, 0.0, 0.0), (ahead + right * u + top * v).unit(), &spheres);
        }
    }
    println!("{sum:.9}");
}
