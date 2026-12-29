#[derive(Clone, Copy)]
enum Padding {
    Zero,
    Clamp,
}

struct Image {
    w: usize,
    h: usize,
    px: Vec<f64>,
}

impl Image {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![0.0; w * h] }
    }

    fn sample(&self, x: isize, y: isize, pad: Padding) -> f64 {
        match pad {
            Padding::Zero => {
                if x < 0 || y < 0 || x >= self.w as isize || y >= self.h as isize {
                    0.0
                } else {
                    self.px[y as usize * self.w + x as usize]
                }
            }
            Padding::Clamp => {
                let cx = x.clamp(0, self.w as isize - 1) as usize;
                let cy = y.clamp(0, self.h as isize - 1) as usize;
                self.px[cy * self.w + cx]
            }
        }
    }

    fn convolve3x3(&self, kernel: &[[f64; 3]; 3], pad: Padding) -> Self {
        let mut out = Self::new(self.w, self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                let mut sum = 0.0;
                for ky in 0..3 {
                    for kx in 0..3 {
                        let sx = x as isize + kx as isize - 1;
                        let sy = y as isize + ky as isize - 1;
                        sum += self.sample(sx, sy, pad) * kernel[ky][kx];
                    }
                }
                out.px[y * self.w + x] = sum;
            }
        }
        out
    }

    fn stats(&self) -> (f64, f64, f64) {
        let min = self.px.iter().copied().fold(f64::INFINITY, f64::min);
        let max = self.px.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mean = self.px.iter().sum::<f64>() / self.px.len() as f64;
        (min, max, mean)
    }
}

fn main() {
    let mut img = Image::new(8, 8);
    for y in 0..8 {
        for x in 0..8 {
            img.px[y * 8 + x] = if (2..6).contains(&x) && (2..6).contains(&y) {
                200.0
            } else {
                20.0
            };
        }
    }

    let blur = [
        [1.0 / 16.0, 2.0 / 16.0, 1.0 / 16.0],
        [2.0 / 16.0, 4.0 / 16.0, 2.0 / 16.0],
        [1.0 / 16.0, 2.0 / 16.0, 1.0 / 16.0],
    ];
    let sobel_x = [
        [-1.0, 0.0, 1.0],
        [-2.0, 0.0, 2.0],
        [-1.0, 0.0, 1.0],
    ];
    let sharpen = [
        [0.0, -1.0, 0.0],
        [-1.0, 5.0, -1.0],
        [0.0, -1.0, 0.0],
    ];

    for (name, kernel, pad) in [
        ("blur-clamp", blur, Padding::Clamp),
        ("blur-zero", blur, Padding::Zero),
        ("sobel-x", sobel_x, Padding::Clamp),
        ("sharpen", sharpen, Padding::Clamp),
    ] {
        let res = img.convolve3x3(&kernel, pad);
        let (mn, mx, avg) = res.stats();
        println!("{name:10}: min={mn:7.2} max={mx:7.2} mean={avg:7.2}");
    }
}
