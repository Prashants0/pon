// Running sums of x, y and z in loops with branches, several ways out and loops that follow each other.
#[derive(Clone, Copy, Debug)]
struct Body { x: f64, y: f64, z: f64, m: f64 }

fn force(all: &[Body], i: usize) -> (f64, f64, f64) {
    let b = all[i];
    let (mut fx, mut fy, mut fz) = (0.0, 0.0, 0.0);
    for (j, o) in all.iter().enumerate() {
        if i == j { continue; }
        let (dx, dy, dz) = (o.x - b.x, o.y - b.y, o.z - b.z);
        let d = dx * dx + dy * dy + dz * dz + 0.01;
        let f = o.m / (d * d.sqrt());
        fx += dx * f;
        fy += dy * f;
        fz += dz * f;
    }
    (fx, fy, fz)
}

/// The center of all that come before the first one far away, and of the rest. The second loop goes on with the sums of the first.
fn centers(all: &[[f32; 4]], far: f32) -> ([f32; 4], [f32; 4], usize) {
    let (mut x, mut y, mut z, mut w) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut n = 0;
    for p in all {
        if p[0].abs() > far { break; }
        if p[3] < 0.0 { x -= p[0]; y -= p[1]; z -= p[2]; w -= p[3]; n += 1; continue; }
        x += p[0]; y += p[1]; z += p[2]; w += p[3];
        n += 1;
    }
    let first = [x, y, z, w];
    println!("{n} are near");
    for p in &all[n..] { x += p[0]; y += p[1]; z += p[2]; w += p[3]; }
    (first, [x, y, z, w], n)
}

/// Each number fades and gets something new, so that no order of the operations but the one written gives the same bits.
fn fade(all: &[[f32; 4]], turns: usize) -> [f32; 2] {
    let (mut a, mut b) = (1.0f32, -1.0f32);
    for t in 0..turns {
        for p in all { a = a * 0.75 + p[1]; b = b * 0.75 + p[2]; }
        if t == 2 { a = -a; }
    }
    [a, b]
}

fn main() {
    let bodies: Vec<Body> = (0..9).map(|i| { let t = i as f64; Body { x: t * 1.7 % 5.0, y: t * 2.3 % 7.0, z: t * 0.9 % 3.0, m: 1.0 + t * 0.5 } }).collect();
    for i in 0..bodies.len() {
        let (x, y, z) = force(&bodies, i);
        println!("{x} {y} {z}");
    }
    let points: Vec<[f32; 4]> = (0..23).map(|i| { let t = i as f32; [t * 1.3 % 11.0, t * 0.7 % 3.0, 5.0 - t, t * 0.31 % 2.0 - 0.5] }).collect();
    for far in [0.5, 6.0, 9.5, 100.0] { println!("{:?}", centers(&points, far)); }
    println!("{:?} {:?}", fade(&points, 1), fade(&points, 5));
    println!("{:?} {:?}", centers(&[], 1.0), force(&bodies[..1], 0));
}
