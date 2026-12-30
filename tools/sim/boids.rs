// Birds that keep together, in f32.
#[derive(Clone, Copy)]
struct Bird { x: f32, y: f32, z: f32, vx: f32, vy: f32, vz: f32 }

fn step(birds: &mut [Bird], next: &mut Vec<Bird>) {
    next.clear();
    for (i, b) in birds.iter().enumerate() {
        let (mut cx, mut cy, mut cz) = (0.0f32, 0.0f32, 0.0f32);
        let (mut ax, mut ay, mut az) = (0.0f32, 0.0f32, 0.0f32);
        let (mut sx, mut sy, mut sz) = (0.0f32, 0.0f32, 0.0f32);
        let mut n = 0.0f32;
        for (j, o) in birds.iter().enumerate() {
            if i == j { continue; }
            let (dx, dy, dz) = (o.x - b.x, o.y - b.y, o.z - b.z);
            let d = dx * dx + dy * dy + dz * dz;
            if d < 25.0 {
                cx += o.x; cy += o.y; cz += o.z;
                ax += o.vx; ay += o.vy; az += o.vz;
                let k = 1.0 / (d + 0.1);
                sx -= dx * k; sy -= dy * k; sz -= dz * k;
                n += 1.0;
            }
        }
        let mut r = *b;
        if n > 0.0 {
            r.vx += (cx / n - b.x) * 0.01 + (ax / n - b.vx) * 0.05 + sx * 0.02;
            r.vy += (cy / n - b.y) * 0.01 + (ay / n - b.vy) * 0.05 + sy * 0.02;
            r.vz += (cz / n - b.z) * 0.01 + (az / n - b.vz) * 0.05 + sz * 0.02;
        }
        r.x += r.vx * 0.1; r.y += r.vy * 0.1; r.z += r.vz * 0.1;
        next.push(r);
    }
    birds.copy_from_slice(next);
}

fn main() {
    let mut birds: Vec<Bird> = (0..400).map(|i| {
        let f = i as f32;
        Bird { x: f * 0.7 % 20.0, y: f * 1.3 % 20.0, z: f * 2.1 % 20.0, vx: f % 3.0 - 1.0, vy: f % 5.0 - 2.0, vz: f % 7.0 - 3.0 }
    }).collect();
    let mut next = Vec::new();
    for _ in 0..200 { step(&mut birds, &mut next); }
    let mut s = 0.0f32;
    for b in &birds { s += b.x + b.y + b.z; }
    println!("{s} {} {} {}", birds[3].x, birds[3].y, birds[3].z);
}
