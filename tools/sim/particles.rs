// Particles that fall, are slowed by air and bounce off the walls of a box.
#[derive(Clone, Copy)]
struct Particle { x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64, mass: f64 }

fn step(ps: &mut Vec<Particle>, dt: f64) {
    for p in ps.iter_mut() {
        let drag = 0.02 / p.mass;
        p.vx -= p.vx * drag * dt;
        p.vy -= p.vy * drag * dt;
        p.vz -= (9.81 + p.vz * drag) * dt;
        p.x += p.vx * dt;
        p.y += p.vy * dt;
        p.z += p.vz * dt;
        if p.x < 0.0 { p.x = -p.x; p.vx = -p.vx; }
        if p.x > 10.0 { p.x = 20.0 - p.x; p.vx = -p.vx; }
        if p.y < 0.0 { p.y = -p.y; p.vy = -p.vy; }
        if p.y > 10.0 { p.y = 20.0 - p.y; p.vy = -p.vy; }
        if p.z < 0.0 { p.z = -p.z; p.vz = -p.vz * 0.9; }
    }
}

fn energy(ps: &[Particle]) -> f64 {
    let mut e = 0.0;
    for p in ps { e += 0.5 * p.mass * (p.vx * p.vx + p.vy * p.vy + p.vz * p.vz) + p.mass * 9.81 * p.z; }
    e
}

fn main() {
    let mut ps = Vec::new();
    for i in 0..1000 {
        let f = i as f64;
        ps.push(Particle { x: f % 10.0, y: f * 0.37 % 10.0, z: f * 0.11 % 10.0, vx: f % 7.0 - 3.0, vy: f % 5.0 - 2.0, vz: f % 3.0 - 1.0, mass: 1.0 + f % 4.0 });
    }
    println!("{:.9}", energy(&ps));
    for _ in 0..10000 { step(&mut ps, 0.001); }
    println!("{:.9}", energy(&ps));
}
