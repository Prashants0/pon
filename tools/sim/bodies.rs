// Planets, with vectors in arrays, all pairs, and Newton's laws (leapfrog).
struct System { pos: Vec<[f64; 3]>, vel: Vec<[f64; 3]>, mass: Vec<f64>, acc: Vec<[f64; 3]> }

impl System {
    fn accelerate(&mut self) {
        let n = self.pos.len();
        for a in self.acc.iter_mut() { *a = [0.0; 3]; }
        for i in 0..n {
            for j in i + 1..n {
                let dx = self.pos[j][0] - self.pos[i][0];
                let dy = self.pos[j][1] - self.pos[i][1];
                let dz = self.pos[j][2] - self.pos[i][2];
                let r2 = dx * dx + dy * dy + dz * dz + 1e-4;
                let k = 1.0 / (r2 * r2.sqrt());
                let (mi, mj) = (self.mass[i], self.mass[j]);
                self.acc[i][0] += dx * k * mj;
                self.acc[i][1] += dy * k * mj;
                self.acc[i][2] += dz * k * mj;
                self.acc[j][0] -= dx * k * mi;
                self.acc[j][1] -= dy * k * mi;
                self.acc[j][2] -= dz * k * mi;
            }
        }
    }
    fn step(&mut self, dt: f64) {
        for i in 0..self.pos.len() {
            for k in 0..3 { self.vel[i][k] += self.acc[i][k] * dt * 0.5; self.pos[i][k] += self.vel[i][k] * dt; }
        }
        self.accelerate();
        for i in 0..self.pos.len() { for k in 0..3 { self.vel[i][k] += self.acc[i][k] * dt * 0.5; } }
    }
    fn energy(&self) -> f64 {
        let mut e = 0.0;
        for i in 0..self.pos.len() {
            let v = self.vel[i];
            e += 0.5 * self.mass[i] * (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
            for j in i + 1..self.pos.len() {
                let (p, q) = (self.pos[i], self.pos[j]);
                let d = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2) + 1e-4).sqrt();
                e -= self.mass[i] * self.mass[j] / d;
            }
        }
        e
    }
}

fn main() {
    let n = 60;
    let mut s = System { pos: vec![], vel: vec![], mass: vec![], acc: vec![[0.0; 3]; n] };
    for i in 0..n {
        let f = i as f64;
        s.pos.push([(f * 1.3).sin() * 5.0, (f * 0.7).cos() * 5.0, f * 0.1 - 3.0]);
        s.vel.push([(f * 0.3).cos() * 0.1, (f * 1.1).sin() * 0.1, 0.0]);
        s.mass.push(0.1 + f % 3.0 * 0.05);
    }
    println!("{:.12}", s.energy());
    s.accelerate();
    for _ in 0..3000 { s.step(0.001); }
    println!("{:.12}", s.energy());
}
