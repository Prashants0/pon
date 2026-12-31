//! Integer kernels as a good middle end would hand them over, with the C they
//! correspond to.
use super::Builder;
use tovi_ir::*;
use tovi_ssa::{Func, Op, Term, Value};

pub struct Kernel { pub name: &'static str, pub funcs: Vec<Func>, pub args: Vec<u64>, pub small: Vec<u64>, pub c: &'static str }

use BinOp::*;
use CmpOp::*;
const U: Ty = Ty::U64;

/// `do { body } while (++i < n)`, entered only if `start < n`. The body gets
/// the counter and the state and returns the new state.
fn count(b: &mut Builder, depth: u32, start: Value, n: Value, state: &[Value], body: impl FnOnce(&mut Builder, Value, &[Value]) -> Vec<Value>) -> Vec<Value> {
    let ty = b.f.ty(start);
    let tys: Vec<Ty> = state.iter().map(|&v| b.f.ty(v)).collect();
    let (head, p) = b.block(&[&[ty], &tys[..]].concat(), depth + 1);
    let enter = b.cur;
    b.at(head);
    let out = body(b, p[0], &p[1..]);
    let i = b.bini(Add, p[0], 1, false);
    let c = b.cmp(Lt, i, n);
    let latch = b.cur;
    let (exit, r) = b.block(&tys, depth);
    b.branch(c, (head, &[&[i], &out[..]].concat()), (exit, &out));
    b.cur = enter;
    let c = b.cmp(Lt, start, n);
    b.branch(c, (head, &[&[start], state].concat()), (exit, state));
    let _ = latch;
    b.at(exit);
    r
}

fn collatz() -> Func {
    let (mut b, p) = Builder::new(0, &[U], U);
    let (one, zero) = (b.konst(U, 1), b.konst(U, 0));
    let r = count(&mut b, 0, one, p[0], &[zero], |b, i, s| {
        let (head, h) = b.block(&[U, U], 2);
        let (out, o) = b.block(&[U], 1);
        let c = b.cmpi(Ne, i, 1);
        b.branch(c, (head, &[i, s[0]]), (out, &[s[0]]));
        b.at(head);
        let (x, n) = (h[0], h[1]);
        let low = b.bini(And, x, 1, false);
        let even = b.cmpi(Eq, low, 0);
        let half = b.bini(Shr, x, 1, false);
        let t = b.bini(Mul, x, 3, false);
        let t = b.bini(Add, t, 1, false);
        let y = b.select(even, half, t);
        let n = b.bini(Add, n, 1, false);
        let c = b.cmpi(Ne, y, 1);
        b.branch(c, (head, &[y, n]), (out, &[n]));
        b.at(out);
        vec![o[0]]
    });
    b.ret(r[0]);
    b.f
}

fn fib() -> Func {
    let (mut b, p) = Builder::new(0, &[U], U);
    let c = b.cmpi(Lt, p[0], 2);
    let (rec, _) = b.block(&[], 0);
    let (out, o) = b.block(&[U], 0);
    b.branch(c, (out, &[p[0]]), (rec, &[]));
    b.at(rec);
    let x = b.bini(Sub, p[0], 1, false);
    let x = b.call(0, &[x], U);
    let y = b.bini(Sub, p[0], 2, false);
    let y = b.call(0, &[y], U);
    let r = b.bin(Add, x, y, false);
    b.jump(out, &[r]);
    b.at(out);
    b.ret(o[0]);
    b.f
}

fn mix() -> Func {
    let (mut b, p) = Builder::new(0, &[U], U);
    let (zero, seed) = (b.konst(U, 0), b.konst(U, 0x9E37));
    let r = count(&mut b, 0, zero, p[0], &[seed], |b, i, s| {
        let zero = b.konst(U, 0);
        count(b, 1, zero, p[0], s, |b, j, s| {
            let mut h = s[0];
            for (op, by) in [(Shl, 13), (Shr, 7), (Shl, 17)] { let t = b.bini(op, h, by, false); h = b.bin(Xor, h, t, false); }
            let m = b.bin(Mul, i, j, false);
            vec![b.bin(Add, h, m, false)]
        })
    });
    b.ret(r[0]);
    b.f
}

fn gcd_sum() -> Func {
    let (mut b, p) = Builder::new(0, &[U], U);
    let (one, zero) = (b.konst(U, 1), b.konst(U, 0));
    let r = count(&mut b, 0, one, p[0], &[zero], |b, i, s| {
        let one = b.konst(U, 1);
        count(b, 1, one, p[0], s, |b, j, s| {
            let (head, h) = b.block(&[U, U], 3);
            let (out, o) = b.block(&[U], 2);
            b.jump(head, &[i, j]);
            b.at(head);
            let r = b.push(Op::RemUnchecked { a: h[0], b: h[1] }, U);
            let c = b.cmpi(Ne, r, 0);
            b.branch(c, (head, &[h[1], r]), (out, &[h[1]]));
            b.at(out);
            vec![b.bin(Add, s[0], o[0], false)]
        })
    });
    b.ret(r[0]);
    b.f
}

/// Counts primes below n by trial division, 32-bit.
fn primes() -> Func {
    let t = Ty::I32;
    let (mut b, p) = Builder::new(0, &[t], t);
    let (two, zero) = (b.konst(t, 2), b.konst(t, 0));
    let r = count(&mut b, 0, two, p[0], &[zero], |b, n, s| {
        let (head, h) = b.block(&[t], 2);
        let (next, _) = b.block(&[], 2);
        let (out, o) = b.block(&[t], 1);
        let c = b.cmpi(Lt, n, 4);
        let (two, zero, one) = (b.konst(t, 2), b.konst(t, 0), b.konst(t, 1));
        b.branch(c, (out, &[one]), (head, &[two]));
        b.at(head);
        let r = b.push(Op::RemUnchecked { a: n, b: h[0] }, t);
        let c = b.cmpi(Eq, r, 0);
        b.branch(c, (out, &[zero]), (next, &[]));
        b.at(next);
        let d = b.bini(Add, h[0], 1, false);
        let q = b.bin(Mul, d, d, false);
        let c = b.cmp(Le, q, n);
        b.branch(c, (head, &[d]), (out, &[one]));
        b.at(out);
        vec![b.bin(Add, s[0], o[0], false)]
    });
    b.ret(r[0]);
    b.f
}

/// Sums the decimal digits of all numbers below n; division by a constant.
fn digits() -> Func {
    let t = Ty::U32;
    let (mut b, p) = Builder::new(0, &[t], t);
    let zero = b.konst(t, 0);
    let r = count(&mut b, 0, zero, p[0], &[zero], |b, n, s| {
        let (head, h) = b.block(&[t, t], 2);
        let (out, o) = b.block(&[t], 1);
        b.jump(head, &[n, s[0]]);
        b.at(head);
        let magic = b.konst(t, 0xCCCC_CCCD);
        let q = b.push(Op::MulHi { a: h[0], b: magic }, t);
        let q = b.bini(Shr, q, 3, false);
        let m = b.bini(Mul, q, 10, false);
        let d = b.bin(Sub, h[0], m, false);
        let s = b.bin(Add, h[1], d, false);
        let c = b.cmpi(Ge, h[0], 10);
        b.branch(c, (head, &[q, s]), (out, &[s]));
        b.at(out);
        vec![o[0]]
    });
    b.ret(r[0]);
    b.f
}

/// Ten words of state that move along each round, as in a hash function.
fn rounds() -> Func {
    let t = Ty::U32;
    let (mut b, p) = Builder::new(0, &[t], t);
    let zero = b.konst(t, 0);
    let init: Vec<Value> = [0x6a09e667u32, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]
        .iter().map(|&c| b.konst(t, c as i32 as i64)).collect();
    let rot = |b: &mut Builder, x: Value, n: i64| { let l = b.bini(Shr, x, n, false); let r = b.bini(Shl, x, 32 - n, false); b.bin(Or, l, r, false) };
    let r = count(&mut b, 0, zero, p[0], &init, |b, i, s| {
        let [a, b_, c, d, e, f, g, h] = s[..] else { unreachable!() };
        let (x, y, z) = (rot(b, e, 6), rot(b, e, 11), rot(b, e, 25));
        let s1 = b.bin(Xor, x, y, false);
        let s1 = b.bin(Xor, s1, z, false);
        let ef = b.bin(And, e, f, false);
        let ne = b.push(Op::Not(e), t);
        let eg = b.bin(And, ne, g, false);
        let ch = b.bin(Xor, ef, eg, false);
        let t1 = b.bini(Add, i, 0x428a2f98, false);
        let t1 = b.bin(Add, t1, h, false);
        let t2 = b.bin(Add, s1, ch, false);
        let t1 = b.bin(Add, t1, t2, false);
        let (x, y, z) = (rot(b, a, 2), rot(b, a, 13), rot(b, a, 22));
        let s0 = b.bin(Xor, x, y, false);
        let s0 = b.bin(Xor, s0, z, false);
        let ab = b.bin(Xor, b_, c, false);
        let maj = b.bin(And, a, ab, false);
        let bc = b.bin(And, b_, c, false);
        let maj = b.bin(Xor, maj, bc, false);
        let t2 = b.bin(Add, s0, maj, false);
        let ne = b.bin(Add, d, t1, false);
        let na = b.bin(Add, t1, t2, false);
        vec![na, a, b_, c, ne, e, f, g]
    });
    let mut h = r[0];
    for &x in &r[1..] { h = b.bin(Xor, h, x, false); }
    b.ret(h);
    b.f
}

/// Bounds and branches: clamp, absolute value, two-sided tests.
fn clamp() -> Func {
    let t = Ty::I64;
    let (mut b, p) = Builder::new(0, &[t], t);
    let (zero, seed) = (b.konst(t, 0), b.konst(t, 12345));
    let r = count(&mut b, 0, zero, p[0], &[seed, zero, zero], |b, _, s| {
        let x = b.bini(Mul, s[0], 6364136223846793005, false);
        let x = b.bini(Add, x, 1442695040888963407, false);
        let v = b.bini(Shr, x, 40, false);
        let neg = b.cmpi(Lt, v, 0);
        let m = b.push(Op::Neg { a: v, trap: false, loc: tovi_ssa::Loc { func: SymId(0), pos: Pos::default() } }, t);
        let a = b.select(neg, m, v);
        let big = b.cmpi(Gt, a, 5_000_000);
        let lim = b.konst(t, 5_000_000);
        let a = b.select(big, lim, a);
        let lo = b.cmpi(Ge, v, 1000);
        let hi = b.cmpi(Lt, v, 3_000_000);
        let both = b.bin(And, lo, hi, false);
        let n = b.cast(both, t);
        let n = b.bin(Add, s[2], n, false);
        vec![x, b.bin(Add, s[1], a, false), n]
    });
    let m = b.bini(Mul, r[2], 1_000_003, false);
    let v = b.bin(Xor, r[1], m, false);
    b.ret(v);
    b.f
}

/// Calls in a loop with a lot of state around them.
fn calls() -> Vec<Func> {
    let (mut b, p) = Builder::new(0, &[U], U);
    let zero = b.konst(U, 0);
    let init: Vec<Value> = (1..=5).map(|c| b.konst(U, c)).collect();
    let r = count(&mut b, 0, zero, p[0], &init, |b, i, s| {
        let x = b.bin(Xor, i, s[0], false);
        let x = b.call(1, &[x, s[1]], U);
        let y = b.bin(Add, s[2], x, false);
        let z = b.call(1, &[y, i], U);
        let w = b.bin(Xor, s[3], z, false);
        let q = b.bin(Add, s[4], w, false);
        vec![x, y, z, w, q]
    });
    let mut h = r[0];
    for &x in &r[1..] { h = b.bin(Xor, h, x, false); }
    b.ret(h);
    let (mut g, q) = Builder::new(1, &[U, U], U);
    let m = g.bini(Mul, q[0], 0x9E37_79B9, false);
    let s = g.bini(Shr, m, 29, false);
    let m = g.bin(Xor, m, s, false);
    let m = g.bin(Add, m, q[1], false);
    g.ret(m);
    vec![b.f, g.f]
}

/// Overflow checks on everything, as in a debug build.
fn checked() -> Func {
    let t = Ty::I64;
    let (mut b, p) = Builder::new(0, &[t], t);
    let zero = b.konst(t, 0);
    let (head, h) = b.block(&[t, t], 1);
    let (exit, r) = b.block(&[t], 0);
    let c = b.cmpi(Gt, p[0], 0);
    b.branch(c, (head, &[zero, zero]), (exit, &[zero]));
    b.at(head);
    let i = h[0];
    let q = b.bin(Mul, i, i, true);
    let m = b.bini(And, q, 1023, false);
    let s = b.bin(Add, h[1], m, true);
    let s = b.bini(Sub, s, 400, true);
    let i = b.bini(Add, i, 1, true);
    let c = b.cmp(Lt, i, p[0]);
    b.branch(c, (head, &[i, s]), (exit, &[s]));
    b.at(exit);
    b.end(Term::Return(Some(r[0])));
    b.f
}

/// Modular exponentiation, summed; a real 64-bit remainder in the loop.
fn modpow() -> Func {
    let (mut b, p) = Builder::new(0, &[U], U);
    let (one, zero) = (b.konst(U, 1), b.konst(U, 0));
    let r = count(&mut b, 0, one, p[0], &[zero], |b, i, s| {
        let (head, h) = b.block(&[U, U, U], 2);
        let (out, _) = b.block(&[], 1);
        let one = b.konst(U, 1);
        let m = b.konst(U, 1_000_000_007);
        let e = b.bini(Add, i, 100, false);
        b.jump(head, &[i, e, one]);
        b.at(head);
        let bit = b.bini(And, h[1], 1, false);
        let odd = b.cmpi(Ne, bit, 0);
        let t = b.bin(Mul, h[2], h[0], false);
        let t = b.push(Op::RemUnchecked { a: t, b: m }, U);
        let acc = b.select(odd, t, h[2]);
        let sq = b.bin(Mul, h[0], h[0], false);
        let sq = b.push(Op::RemUnchecked { a: sq, b: m }, U);
        let e = b.bini(Shr, h[1], 1, false);
        let c = b.cmpi(Ne, e, 0);
        b.branch(c, (head, &[sq, e, acc]), (out, &[]));
        b.at(out);
        vec![b.bin(Add, s[0], acc, false)]
    });
    b.ret(r[0]);
    b.f
}

pub fn all() -> Vec<Kernel> {
    let k = |name, f: Func, arg: u64, small: u64, c| Kernel { name, funcs: vec![f], args: vec![arg], small: vec![small], c };
    let mut v = vec![
        k("collatz", collatz(), 300_000, 1000, "u64 k(u64 n){u64 s=0;for(u64 i=1;i<n;i++){u64 x=i;while(x!=1){x=x%2==0?x/2:x*3+1;s++;}}return s;}"),
        k("fib", fib(), 32, 12, "u64 k(u64 n){if(n<2)return n;return k(n-1)+k(n-2);}"),
        k("mix", mix(), 4000, 40, "u64 k(u64 n){u64 h=0x9E37;for(u64 i=0;i<n;i++)for(u64 j=0;j<n;j++){h^=h<<13;h^=h>>7;h^=h<<17;h+=i*j;}return h;}"),
        k("gcd", gcd_sum(), 1000, 40, "u64 k(u64 n){u64 s=0;for(u64 i=1;i<n;i++)for(u64 j=1;j<n;j++){u64 a=i,b=j;while(b){u64 t=a%b;a=b;b=t;}s+=a;}return s;}"),
        k("primes", primes(), 200_000, 500, "int k(int n){int s=0;for(int i=2;i<n;i++){int p=1;for(int d=2;d*d<=i;d++)if(i%d==0){p=0;break;}s+=p;}return s;}"),
        k("digits", digits(), 2_000_000, 1000, "u32 k(u32 n){u32 s=0;for(u32 i=0;i<n;i++){u32 x=i;for(;;){s+=x%10;if(x<10)break;x/=10;}}return s;}"),
        k("rounds", rounds(), 5_000_000, 100, "#define R(x,n) ((x)>>(n)|(x)<<(32-(n)))\nu32 k(u32 n){u32 a=0x6a09e667,b=0xbb67ae85,c=0x3c6ef372,d=0xa54ff53a,e=0x510e527f,f=0x9b05688c,g=0x1f83d9ab,h=0x5be0cd19;for(u32 i=0;i<n;i++){u32 t1=h+(R(e,6)^R(e,11)^R(e,25))+((e&f)^(~e&g))+0x428a2f98u+i;u32 t2=(R(a,2)^R(a,13)^R(a,22))+((a&b)^(a&c)^(b&c));h=g;g=f;f=e;e=d+t1;d=c;c=b;b=a;a=t1+t2;}return a^b^c^d^e^f^g^h;}"),
        k("clamp", clamp(), 20_000_000, 1000, "s64 k(s64 n){u64 x=12345;s64 s=0,c=0;for(s64 i=0;i<n;i++){x=x*6364136223846793005ull+1442695040888963407ull;s64 v=(s64)x>>40;s64 a=v<0?-v:v;if(a>5000000)a=5000000;c+=v>=1000&&v<3000000;s+=a;}return s^c*1000003;}"),
        k("checked", checked(), 40_000_000, 1000, "s64 k(s64 n){s64 s=0,q;for(s64 i=0;i<n;){if(__builtin_mul_overflow(i,i,&q))__builtin_trap();q&=1023;if(__builtin_add_overflow(s,q,&s))__builtin_trap();if(__builtin_sub_overflow(s,400,&s))__builtin_trap();if(__builtin_add_overflow(i,1,&i))__builtin_trap();}return s;}"),
        k("modpow", modpow(), 100_000, 200, "u64 k(u64 n){u64 s=0;for(u64 i=1;i<n;i++){u64 b=i,e=i+100,r=1;do{if(e&1)r=r*b%M;b=b*b%M;e>>=1;}while(e);s+=r;}return s;}"),
    ];
    v.push(Kernel {
        name: "calls", funcs: calls(), args: vec![10_000_000], small: vec![100],
        c: "__attribute__((noinline)) u64 g(u64 a,u64 b){u64 m=a*0x9E3779B9ull;m^=m>>29;return m+b;}\nu64 k(u64 n){u64 a=1,b=2,c=3,d=4,e=5;for(u64 i=0;i<n;i++){u64 x=g(i^a,b);u64 y=c+x;u64 z=g(y,i);u64 w=d^z;e+=w;a=x;b=y;c=z;d=w;}return a^b^c^d^e;}",
    });
    v
}
