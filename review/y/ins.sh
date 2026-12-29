P=$1; for n in xl02 y/ins; do rustc -O --edition 2024 -Awarnings review/$n.rs -o /tmp/r; /tmp/r; for k in "" 0 1 2; do PON_RACHECK=$k $P build --no-daemon --release review/$n.rs -o /tmp/p; /tmp/p; echo "$n force [$k] code $?"; done; $P build --no-daemon review/$n.rs -o /tmp/p; /tmp/p; done
echo; cat > /tmp/z.rs <<'X'
fn main() { let k = std::env::args().count() as f64; let (p, m) = (0.0 * k, -0.0 * k); println!("{:?} {:?} {:?} {:?} {:?} {:?}", p.max(m), m.max(p), p.min(m), m.min(p), m.max(0.0), (-0.0f64).max(p)); let z = (k - 1.0) / (k - 1.0); println!("{:?} {:?}", z.is_sign_negative(), 1.0f64.copysign(z)); }
X
rustc --edition 2024 /tmp/z.rs -o /tmp/zd; rustc -O --edition 2024 /tmp/z.rs -o /tmp/zr; $P build --no-daemon /tmp/z.rs -o /tmp/zp; $P build --no-daemon --release /tmp/z.rs -o /tmp/zq; for i in zd zr zp zq; do echo $i; /tmp/$i; done
