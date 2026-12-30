// The force on each body is summed up in local variables, in f64 and in f32.
#[derive(Clone, Copy)]
struct Body { x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64, m: f64 }
#[derive(Clone, Copy)]
struct Vec3 { x: f32, y: f32, z: f32 }

fn step(all: &mut [Body], dt: f64) {
    for i in 0..all.len() {
        let b = all[i];
        let (mut fx, mut fy, mut fz) = (0.0, 0.0, 0.0);
        for o in all.iter() {
            let (dx, dy, dz) = (o.x - b.x, o.y - b.y, o.z - b.z);
            let d = dx * dx + dy * dy + dz * dz + 0.01;
            let f = o.m / (d * d.sqrt());
            fx += dx * f;
            fy += dy * f;
            fz += dz * f;
        }
        all[i].vx += fx * dt; all[i].vy += fy * dt; all[i].vz += fz * dt;
    }
    for b in all.iter_mut() { b.x += b.vx * dt; b.y += b.vy * dt; b.z += b.vz * dt; }
}

fn field(points: &[Vec3], charge: &[f32], at: Vec3) -> Vec3 {
    let (mut x, mut y, mut z) = (0.0f32, 0.0f32, 0.0f32);
    for (p, q) in points.iter().zip(charge) {
        let (dx, dy, dz) = (at.x - p.x, at.y - p.y, at.z - p.z);
        let k = q / (dx * dx + dy * dy + dz * dz + 0.5);
        x += dx * k; y += dy * k; z += dz * k;
    }
    Vec3 { x, y, z }
}

fn center(points: &[Vec3]) -> Vec3 {
    let (mut x, mut y, mut z) = (0.0f32, 0.0f32, 0.0f32);
    for p in points { x += p.x; y += p.y; z += p.z; }
    let n = points.len() as f32;
    Vec3 { x: x / n, y: y / n, z: z / n }
}

fn main() {
    let which = std::env::args().nth(1).unwrap_or_default();
    if which != "b" {
        let mut all: Vec<Body> = (0..300).map(|i| { let t = i as f64; Body { x: t * 1.7 % 50.0, y: t * 2.3 % 70.0, z: t * 0.9 % 30.0, vx: 0.0, vy: 0.0, vz: 0.0, m: 1.0 + t % 3.0 } }).collect();
        for _ in 0..100 { step(&mut all, 0.01); }
        println!("{} {} {}", all[7].x, all[7].y, all[7].z);
    }
    if which != "a" {
        let points: Vec<Vec3> = (0..500).map(|i| { let t = i as f32; Vec3 { x: t * 0.7 % 20.0, y: t * 1.3 % 20.0, z: t * 2.1 % 20.0 } }).collect();
        let charge: Vec<f32> = (0..500).map(|i| (i % 5) as f32 - 1.5).collect();
        let mut s = Vec3 { x: 0.0, y: 0.0, z: 0.0 };
        for _ in 0..20 { for p in &points { let f = field(&points, &charge, *p); s.x += f.x; s.y += f.y; s.z += f.z; } }
        let mut c = center(&points);
        for i in 0..20000 { let d = center(&points[i % 7..]); c.x += d.x; c.y -= d.y; c.z += d.z; }
        println!("{} {} {} {} {} {}", s.x, s.y, s.z, c.x, c.y, c.z);
    }
}
