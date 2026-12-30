"""Random programs whose results go from call to call: `r = r.mul(&b)`, swaps, copies read later, addresses compared, structs in structs and arrays,
early ways out, recursion, enums, values with Drop (in the order they go), a call that panics at some time."""
from runner import main
import os
SMALL = float(os.environ.get('SMALL', '.5'))
BIG = [['f64'] * 4, ['f64'] * 6, ['u64'] * 4, ['[f64; 9]'], ['u64'] * 9, ['[u64; 40]'], ['[u64; 4]', 'u32'], ['f64'] * 16, ['u64', '[u8; 24]', 'u32'], ['[f32; 16]'], ['u64', 'Option<u32>', 'f64', 'f64']]
FIELDS = [['f64'] * 3, ['f64'] * 4, ['u64', 'u64'], ['u64'] * 3, ['f64', 'u32', 'u8'], ['u32'] * 3, ['u8', 'u64', 'u8'], ['[u64; 4]'], ['[f64; 9]'], ['[u32; 7]', 'u16'], ['u64'] * 9, ['[u64; 40]'], ['f32'] * 4, ['u64', '[u8; 5]', 'u32'], ['u64', 'Option<u32>'], ['i128', 'u8'], ['u64']]
def gen(r):
    out = []; names = []; eq = r.random() < .5; small = r.random() < SMALL
    EQ = lambda a, b: f'std::ptr::eq({a}, {b})' if eq else f'({a}.sum() == {b}.sum())'
    for q in range(3):
        fl = r.choice(BIG if small else FIELDS); drop = not eq and r.random() < .6; T = f'T{q}'; F = [(f'f{i}', t) for i, t in enumerate(fl)]
        inl = lambda: r.choice(['#[inline(never)]', '#[inline(never)]', '#[inline(never)]', ''])
        def comb(t, a, b, i):
            num = lambda t, a, b: {'f64': f'{a} * 0.5 + {b} + {i}.0', 'f32': f'{a} * 0.5 + {b} + {i}.0', 'Option<u32>': f'match ({a}, {b}) {{ (Some(x), Some(y)) if x != y => Some(x ^ y), (Some(x), _) => {{ if x % 3 == 0 {{ None }} else {{ Some(x / 2) }} }}, (None, y) => y.or(Some({i + 1})) }}'}.get(t, f'{a}.wrapping_mul(3).wrapping_add({b}).rotate_left(1) ^ {i}')
            if t[0] == '[': e, n = t[1:-1].split('; '); return f'{{ let mut o = [{e}::default(); {n}]; for j in 0..{n} {{ o[j] = {num(e, a + "[j]", b + f"[(j + {i + 1}) % {n}]")}; }} o }}'
            return num(t, a, b)
        def mk(t, i):
            num = lambda t: {'f64': f'(n * {i + 2}) as f64 * 0.25', 'f32': f'(n * {i + 2}) as f32 * 0.25', 'Option<u32>': f'if n % 2 == 0 {{ None }} else {{ Some(n as u32) }}'}.get(t, f'(n * {i * 7 + 3}) as {t}')
            if t[0] == '[': e, n = t[1:-1].split('; '); return f'{{ let mut o = [{e}::default(); {n}]; for j in 0..{n} {{ let n = n + j; o[j] = {num(e)}; }} o }}'
            return num(t)
        def hsh(t, a):
            num = lambda t, a: {'f64': f'{a}.to_bits()', 'f32': f'{a}.to_bits() as u64', 'Option<u32>': f'{a}.map_or(77, |x| x as u64)'}.get(t, f'{a} as u64')
            if t[0] == '[': e, n = t[1:-1].split('; '); return f'for j in 0..{n} {{ h = h.wrapping_mul(31).wrapping_add({num(e, a + "[j]")}); }}'
            return f'h = h.wrapping_mul(31).wrapping_add({num(t, a)});'
        # Other fields than its own, so that the order of writes and reads shows
        same = [[j for j, (_, u) in enumerate(F) if u == t] for _, t in F]
        lit = lambda a, b: f'{T} {{ ' + ', '.join(f'{n}: {comb(t, f"{a}.f{r.choice(same[i])}", f"{b}.f{r.choice(same[i])}", i)}' for i, (n, t) in enumerate(F)) + ' }'
        k = r.randrange(3, 9)
        methods = f'''impl {T} {{
    {inl()} fn new(n: usize) -> Self {{ {T} {{ {", ".join(f"{n}: {mk(t, i)}" for i, (n, t) in enumerate(F))} }} }}
    {inl()} fn mul(&self, b: &Self) -> Self {{ fuse(); {lit("self", "b")} }}
    {inl()} fn add(self, b: &Self) -> Self {{ fuse(); {lit("self", "b")} }}
    {inl()} fn one(&self) -> Self {{ {lit("self", "self")} }}
    {inl()} fn mix(a: &Self, b: &Self, c: &Self) -> Self {{ let t = a.mul(c); if {EQ('a', 'b')} {{ return t; }} t.mul(b) }}
    {inl()} fn same(&self, b: &Self) -> Self {{ let k = {EQ('self', 'b')} as usize; let mut o = {lit("self", "b")}; if k == 1 {{ o = Self::new(1); }} o }}
    {inl()} fn long(&self, b: &Self, n: usize) -> Self {{ if n == 0 {{ return self.one(); }} let t = self.mul(b); if n % 3 == 0 {{ return b.long(&t, n - 1); }} let u = t.long(self, n - 1); u.mul(&t) }}
    {inl()} fn may(&self, n: usize) -> Option<Self> {{ if n % 3 == 1 {{ None }} else {{ Some(self.mul(self)) }} }}
    {inl()} fn res(&self, n: usize) -> Result<Self, u64> {{ if n % 4 == 1 {{ Err(self.sum()) }} else {{ Ok(self.one()) }} }}
    {inl()} fn pair(&self, b: &Self) -> (Self, Self) {{ (self.mul(b), b.mul(self)) }}
    {inl()} fn turn(&mut self, b: &Self) {{ let t = self.mul(b); *self = t; }}
    {inl()} fn pick<'a>(&'a self, b: &'a Self, n: usize) -> &'a Self {{ if n % 2 == 0 {{ self }} else {{ b }} }}
    {inl()} fn sum(&self) -> u64 {{ let mut h = 7u64; {" ".join(hsh(t, "self." + n) for n, t in F)} h }}
}}'''
        decl = ('' if drop else '#[derive(Clone, Copy)] ') + r.choice(['', '', '#[repr(C)] ']) + f'struct {T} {{ {", ".join(f"{n}: {t}" for n, t in F)} }}'
        if drop: decl += f'\nimpl Drop for {T} {{ fn drop(&mut self) {{ note(self.sum()); }} }}'
        wrap = ('' if drop else '#[derive(Clone, Copy)] ') + f'struct W{q} {{ n: usize, a: {T}, b: {T} }}'
        for g in range(9 if small else 3):
            few = small
            V = ['r', 's', 't']; lab = [0]
            ref = lambda: r.choice(['r', 'r', 's', 't', 'b', 'b', 'c']) if few else r.choice(['r', 'r', 's', 't', 'b', 'w.a', 'w.b', 'v[k % 3]', 'v[1]'])
            dst = lambda: r.choice(['r', 'r', 's', 't']) if few else r.choice(['r', 'r', 'r', 's', 's', 't', 'w.a', 'w.b', 'v[k % 3]', 'v[1]'])
            def step(d):
                x, y, z = dst(), ref(), ref(); c = r.randrange(30)
                if few and c in (12, 13, 19, 21, 28, 29) or few and r.random() < .3: c = r.choice([0, 0, 0, 0, 7, 8, 9, 10, 16, 23, 25 if not drop else 24])
                if few and c == 15: return 'std::mem::swap(&mut r, &mut s);'
                if c < 7: return f'{x} = {y}.mul(&{z});'
                if c == 7: return f'{x} = {x}.mul(&{x});'
                if c == 8: return f'{x} = {T}::mix(&{y}, &{r.choice([y, z])}, &{ref()});'
                if c == 9: return f'{x} = {y}.same(&{r.choice([y, z])});'
                if c == 10: return f'{x} = {y}.long(&{z}, k % 5);'
                if c == 11: return f'if let Some(x) = {y}.may(k) {{ {x} = x; }}' + (f' else {{ {step(0)} }}' if r.random() < .4 else '')
                if c == 12: return f'match {y}.res(k) {{ Ok(x) => {x} = x, Err(e) => h ^= e }}'
                if c == 13: return f'let (p, q) = {y}.pair(&{z}); {x} = p; h ^= q.sum();' if r.random() < .5 else f'{{ let (p, q) = {y}.pair(&{z}); {r.choice(["r = p; s = q;", "s = p; r = q;", "t = q.mul(&p);"])} }}'
                if c == 14: return f'{r.choice(V)}.turn(&b);'
                if c == 15: return 'std::mem::swap(&mut r, &mut s);' if r.random() < .5 else 'std::mem::swap(&mut w.a, &mut t);'
                if c == 16: return f'h = h.rotate_left(5) ^ {y}.sum();'
                if c == 17: return f'{x} = {y}.pick(&{z}, k).one();'
                if c == 18 and d: return f'if k % {r.randint(2, 4)} == {r.randint(0, 1)} {{ {steps(d - 1)} }}' + (f' else {{ {steps(d - 1)} }}' if r.random() < .5 else '')
                if c == 19 and d: lab[0] += 1; return f'for j in 0..k % 4 {{ h ^= j as u64; {steps(d - 1)} }}'
                if c == 20: return r.choice(['if k == 6 { break; }', 'if k == 5 { return h ^ r.sum(); }', 'if h % 7 == 0 { continue; }', 'if k == 4 { return s.sum(); }'])
                if c == 21: return f'let p = &{y}; let q = p.mul(p); h ^= p.sum(); {x} = q;' if '[' not in x or True else ''
                if c == 22: return f'{x} = {T}::new(k).mul(&{z});'
                if c == 23 and drop: return f'let u = {y}.mul(&{z}); let o = std::mem::replace(&mut {r.choice(V)}, u); h ^= o.sum(); ' + (f'{x} = o;' if r.random() < .5 else '')
                if c == 24 and drop: return f'let o = std::mem::replace(&mut {r.choice(V)}, b.one()); {x} = o.add(&b);'
                if drop: return f'{x} = {y}.one().add(&b);'
                if c == 23: return f'let o = r; r = r.mul(&{z}); h ^= o.sum();' + (f' s = o;' if r.random() < .5 else '')
                if c == 24: return r.choice(['let o = r; r = s; s = o;', 'let o = r; r = s; s = t; t = o;', 'let o = (r, s); r = o.1; s = o.0.mul(&o.1);'])
                if c == 25: return f'{x} = {y};'
                if c == 26: return f'let o = {y}; let p = o; {x} = p.mul(&o);'
                if c == 27: return f'let mut o = {y}; o.turn(&{z}); {x} = o.add(&{ref()});'
                if c == 28: i, (n, t) = r.choice(list(enumerate(F))); return f'let o = {y}; {r.choice(V)}.{n} = {z}.{n}; {x} = o.mul(&{ref()});'
                return f'{r.choice(V)} = {T} {{ {F[0][0]}: {y}.{F[0][0]}, ..{z} }};'
            steps = lambda d: ' '.join('{ ' + s + ' }' if s.startswith('let') else s for s in (step(d) for _ in range(r.randint(1, 4))))
            if small:
                turn = steps(0) if r.random() < .6 else steps(1); keep = r.choice(['h ^= r.sum();', '', '', 'if k == n / 2 { return h ^ s.sum(); }', 'h = h.rotate_left(3) ^ s.sum();'])
                out.append(('', f'''#[inline(never)] fn g{q}_{g}(k0: usize, n: usize) -> u64 {{
    let mut h = 1u64; let b = {T}::new(k0 + 5); let c = {T}::new(k0 + 1); let mut r = {r.choice(['b.one()', T + '::new(k0)', 'b.mul(&c)'])}; let mut s = {r.choice(['c.one()', T + '::new(2)'])}; let mut t = b.mul(&s);
    for k in 0..n {{ {turn} {keep} }}
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}}''')); names.append(f'g{q}_{g}'); continue
            arr = f'[{T}::new(k0 + 2), {T}::new(3), {T}::new(k0 + 9)]'
            out.append(('', f'''#[inline(never)] fn g{q}_{g}(k0: usize, n: usize) -> u64 {{
    let mut h = 1u64; let b = {T}::new(k0 + 5); let mut r = {T}::new(k0); let mut s = {T}::new(2); let mut t = b.one();
    let mut v = {arr}; let mut w = W{q} {{ n: 3, a: {T}::new(8), b: b.mul(&r) }};
    for k in 0..n {{ {steps(2)} {steps(1)} w.n ^= k; }}
    h ^= w.n as u64 ^ v[0].sum() ^ v[1].sum().rotate_left(1) ^ v[2].sum().rotate_left(2) ^ w.a.sum().rotate_left(3) ^ w.b.sum().rotate_left(4);
    h.wrapping_add(r.sum()).rotate_left(9).wrapping_add(s.sum()).rotate_left(9) ^ t.sum()
}}''')); names.append(f'g{q}_{g}')
        out.append(('', '\n'.join([decl, methods, wrap])))
    calls = '\n'.join(f'        println!("{n} {{k}} {{:x}} {{:x}}", {n}(k, k * 3), LOG.load(Relaxed));' for n in names)
    text = f'''use std::sync::atomic::{{AtomicU64, Ordering::Relaxed}};
static LOG: AtomicU64 = AtomicU64::new(1); static FUSE: AtomicU64 = AtomicU64::new(u64::MAX); static LOUD: AtomicU64 = AtomicU64::new(0);
#[inline(never)] fn note(x: u64) {{ LOG.store(LOG.load(Relaxed).wrapping_mul(1099511628211) ^ x, Relaxed); if LOUD.load(Relaxed) == 1 {{ println!("drop {{x:x}}"); }} }}
#[inline(never)] fn fuse() {{ let f = FUSE.load(Relaxed); if f == 0 {{ panic!("fuse"); }} FUSE.store(f - 1, Relaxed); }}
{chr(10).join(o[1] for o in out)}
fn main() {{
    for k in 0..4 {{
{calls}
    }}
    FUSE.store({r.randint(1, 25)}, Relaxed);
    println!("{{:x}}", {r.choice(names)}(3, 9));
}}
'''
    if eq:
        text = '\n'.join(l for l in text.split('\n') if not l.startswith(('use std::sync', 'static LOG', '#[inline(never)] fn note', '#[inline(never)] fn fuse', '    FUSE.')))
        text = text.replace('fuse(); ', '').replace('LOG.load(Relaxed)', '0')
    return text
if __name__ == '__main__': main(gen)
