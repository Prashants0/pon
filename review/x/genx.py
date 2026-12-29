"""genx.py KIND SEED: one program aimed at a part of the x86-64 --release code generator."""
import random, sys, re
kind, seed = sys.argv[1], int(sys.argv[2]); R = random.Random(kind + str(seed))
INT = ['i8','u8','i16','u16','i32','u32','i64','u64','isize','usize']
B = {t: (64 if 'size' in t else int(t[1:])) for t in INT}
def sg(t): return t[0] == 'i'
def lo(t): return -(1 << B[t]-1) if sg(t) else 0
def hi(t): return (1 << B[t]-1)-1 if sg(t) else (1 << B[t])-1
def lit(t, v):
    v = max(lo(t), min(hi(t), v)); return f'({v}{t})' if v < 0 else f'{v}{t}'
E = sorted({s*(1 << k)+d for k in (0,1,2,3,4,5,7,8,15,16,31,32,33,63,64) for d in (-2,-1,0,1,2) for s in (1,-1)})
def const(t):
    c = [v for v in E if lo(t) <= v <= hi(t)]
    return R.choice(c) if R.random() < .8 else R.randint(lo(t), hi(t))
out = []; w = out.append
w('fn h(a: u64, b: u64) -> u64 { (a ^ b).wrapping_mul(0x9E3779B97F4A7C15).rotate_left(23) }')
CM = ['<','<=','>','>=','==','!=']
def bits(t, e): return f'({e}) as u64' if t in INT else (f'({e}).to_bits() as u64')

def imm():
    main = []
    for n in range(90):
        t = R.choice(INT); k = const(t); K = lit(t, k); j = lit(t, const(t)); s = R.randint(0, B[t]-1)
        f = R.randint(0, 17)
        c = R.choice(CM)
        body = [f'x.wrapping_add({K})', f'x.wrapping_sub({K})', f'x.wrapping_mul({K})', f'x & {K}', f'x | {K}', f'x ^ {K}',
          f'if x {c} {K} {{ {j} }} else {{ x }}', f'if x {c} {K} {{ y }} else {{ x }}', f'(x {c} {K}) as {t}',
          f'if x & {K} != 0 {{ y.wrapping_add(1) }} else {{ x }}', f'if (x & {K}) == {K} {{ y }} else {{ 1 }}',
          f'x.wrapping_div({K if k else lit(t,3)})', f'x.wrapping_rem({K if k else lit(t,7)})', f'(x >> {s}).wrapping_add(y << {B[t]-1-s})',
          f'x.rotate_left({s}) ^ y.rotate_right({R.randint(0,B[t]-1)})', f'{K}.wrapping_sub(x)', f'x.max({K}).min(y)',
          f'x.saturating_add({K}).wrapping_sub(y.saturating_sub({K}))'][f]
        if R.random() < .3: body = f'{{ let z = {body}; if z {R.choice(CM)} {lit(t,const(t))} {{ z.wrapping_mul({lit(t,const(t))}) }} else {{ z ^ y }} }}'
        w(f'#[inline(never)] fn f{n}(x: {t}, y: {t}) -> {t} {{ {body} }}')
        main.append(f'    let mut s = 0u64; for a in v.iter() {{ for b in v.iter() {{ s = h(s, f{n}(*a as {t}, *b as {t}) as u64); }} }} println!("{n} {{}}", s);')
        if R.random() < .5:
            u = R.choice([q for q in INT]); 
            w(f'#[inline(never)] fn c{n}(x: {t}, y: {t}) -> Option<{t}> {{ x.checked_{R.choice(["add","sub","mul"])}({K}).and_then(|z| z.checked_{R.choice(["add","sub","mul"])}(y)) }}')
            main.append(f'    let mut s = 0u64; for a in v.iter() {{ for b in v.iter() {{ s = h(s, match c{n}(*a as {t}, *b as {t}) {{ Some(q) => q as {u} as u64, None => 77 }}); }} }} println!("c{n} {{}}", s);')
    vals = R.sample(E, 45)
    w('fn main() {\n    let o = std::env::args().count() as i64;')
    w('    let v: Vec<i64> = vec![' + ', '.join(f'({((x + (1<<63)) % (1<<64)) - (1<<63)}i64).wrapping_mul(o)' if x != -(1<<63) else 'i64::MIN' for x in vals) + '];')
    for m in main: w(m)
    w('}')

FC = ['0.0','-0.0','1.0','-1.0','0.5','1.5','-2.5','3.25','1e10','-1e19','1e-30','255.0','256.0','-128.5','2147483648.0','4294967295.5','9223372036854775807.0','18446744073709551615.0']
FT = ['f32','f64']
def anyt(): return R.choice(INT + FT*3)

class G:
    """Random expressions over live variables of every kind."""
    def __init__(s): s.v = []
    def pick(s, t):
        c = [n for n, u in s.v if u == t]; return R.choice(c) if c and R.random() < .9 else (lit(t, const(t)) if t in INT else R.choice(FC) + t) if t != 'bool' else R.choice(c + ['true'])
    def cond(s, d):
        r = R.random()
        if d > 0 and r < .25: return f'({s.cond(d-1)} {R.choice(["&&","||","^","&","|"])} {s.cond(d-1)})'
        if d > 0 and r < .35: return f'!{s.cond(d-1)}'
        t = anyt(); return f'({s.e(t, d-1)} {R.choice(CM)} {s.e(t, d-1)})'
    def e(s, t, d):
        if d <= 0: return s.pick(t)
        r = R.randint(0, 99); a = lambda q=t: s.e(q, d-1)
        if r < 12: return f'if {s.cond(d-1)} {{ {a()} }} else {{ {a()} }}' if False else f'(if {s.cond(d-1)} {{ {a()} }} else {{ {a()} }})'
        if r < 24:
            u = anyt(); return f'({a(u)} as {t})'
        if t in FT:
            if r < 70: return f'({a()} {R.choice("+-*/+-*")} {a()})'
            # Rust leaves open which zero min and max give, and the sign of a NaN.
            if r < 76: return f'({a()}.{R.choice(["min","max"])}({a()}) + 0.0)'
            if r < 80: return f'{a()}.copysign({{ let q = {a()}; if q == q {{ q }} else {{ 1.0 }} }})'
            if r < 90: return f'{a()}.{R.choice(["abs","sqrt","floor","ceil","trunc","round"])}()'
            if r < 94: return f'{a()}.mul_add({a()}, {a()})'
            return f'(-{a()})'
        if r < 50: return f'{a()}.wrapping_{R.choice(["add","sub","mul"])}({a()})'
        if r < 60: return f'({a()} {R.choice("&|^")} {a()})'
        if r < 68: return f'{a()}.wrapping_{R.choice(["div","rem"])}({a()} | 1)'
        if r < 76: return f'{a()}.wrapping_{R.choice(["shl","shr"])}({a("u32")})'
        if r < 80: return f'{a()}.rotate_{R.choice(["left","right"])}({a("u32")})'
        if r < 86: return f'{a()}.{R.choice(["min","max"])}({a()})'
        if r < 92: return f'({a()}.{R.choice(["count_ones","leading_zeros","trailing_zeros"])}() as {t})'
        if r < 95: return f'{a()}.{R.choice(["swap_bytes","reverse_bits"])}()'
        return f'(!{a()})'

def sig(k): return [anyt() for _ in range(k)]
def pressure():
    sigs = []; NF = 7
    for n in range(NF):
        p = sig(R.randint(2, 8)); g = G(); g.v = [(f'p{i}', t) for i, t in enumerate(p)]; ret = anyt()
        w(f'#[inline(never)] fn f{n}({", ".join(f"p{i}: {t}" for i, t in enumerate(p))}) -> {ret} {{')
        nv = R.randint(3, 24)
        for i in range(nv):
            t = anyt(); w(f'    let mut x{i}: {t} = {g.e(t, R.randint(1,2))};'); g.v.append((f'x{i}', t))
        w(f'    let mut i = 0u32; while i < {R.randint(3,9)} {{')
        for _ in range(R.randint(4, 14)):
            j = R.randint(0, nv-1); t = dict(g.v)[f'x{j}']; r = R.random()
            if sigs and r < .22:
                m, (q, rt) = R.choice(list(enumerate(sigs))); w(f'        x{j} = f{m}({", ".join(g.e(u, 1) for u in q)}) as {t};')
            elif r < .4: w(f'        if {g.cond(2)} {{ x{j} = {g.e(t,2)}; }}' + (f' else {{ x{j} = {g.e(t,1)}; }}' if R.random()<.5 else ''))
            elif r < .45: w(f'        if {g.cond(1)} {{ {R.choice(["break","i += 1; continue"])}; }}')
            else: w(f'        x{j} = {g.e(t, R.randint(1,3))};')
        w('        i += 1;\n    }\n    let mut s = i as u64;')
        for i in range(nv):
            t = dict(g.v)[f'x{i}']; w(f'    s = h(s, {nan(t, f"x{i}")});')
        w(f'    s as {ret}\n}}'); sigs.append((p, ret))
    w('fn main() {\n    let o = std::env::args().count() as u64; let mut r = o.wrapping_mul(0x1234_5678_9ABC_DEF1);')
    for n, (p, rt) in enumerate(sigs):
        w(f'    let mut s = 0u64; for k in 0..60u64 {{')
        for i, t in enumerate(p):
            w(f'        r = h(r, k); let a{i} = ' + (f'if r % 5 == 0 {{ (r % 4) as {t} }} else {{ (r >> (r % 60)) as {t} }};' if t in INT else f'if r % 7 == 0 {{ {t}::NAN }} else if r % 11 == 0 {{ {t}::INFINITY }} else {{ ((r >> (r % 64)) as i64 as {t}) / 16.0 }};'))
        w(f'        s = h(s, {nan(rt, f"f{n}(" + ", ".join(f"a{i}" for i in range(len(p))) + ")")}); }} println!("{n} {{}}", s);')
    w('}')
def nan(t, e): return f'{{ let q = {e}; if q != q {{ 7 }} else {{ q.to_bits() as u64 }} }}' if t in FT else f'({e}) as u64'

def nans():
    main = []
    for n in range(70):
        t = R.choice(FT); c, c2 = R.choice(CM), R.choice(CM); k = R.choice(FC) + t; k = f'({k})' if k[0] == '-' else k
        rt = R.choice(['i32','u64','f64','f32','u8']); one, two = ('1.5','2.5') if rt in FT else ('10','20')
        q = R.randint(0, 11); cc = R.choice([f'x {c} y', f'!(x {c} y)', f'x {c} {k}', f'!(x {c} {k})', f'x {c} y && y {c2} z', f'x {c} y || z {c2} {k}', f'(x {c} y) == (y {c2} z)', f'(x {c} y) ^ (y {c2} z)', f'x != x || y {c} z'])
        body = [f'if {cc} {{ {one} }} else {{ {two} }}', f'if {cc} {{ a }} else {{ b }}', f'({cc}) as u8 as {rt}',
          f'{{ let mut i = 0; let mut x = x; while x {c} y && i < 9 {{ x += 1.0; i += 1; }} i as {rt} }}',
          f'if x {c} y {{ if y {c2} z {{ a }} else {{ {one} }} }} else {{ b }}', f'match x.partial_cmp(&y) {{ Some(std::cmp::Ordering::Less) => a, Some(std::cmp::Ordering::Equal) => b, Some(std::cmp::Ordering::Greater) => {one}, None => {two} }}',
          f'(if x {c} y {{ x }} else {{ y }}) as {rt}', f'(if x {c} y {{ y }} else {{ x }}) as {rt}', f'(x.min(y).max(z) + 0.0) as {rt}', f'(if x {c} {k} {{ {k} }} else {{ x }}) as {rt}',
          f'x.clamp(-3.0, 7.5) as {rt}', f'{{ let m = [x, y, z].iter().copied().fold({t}::NAN, |p, q| if p {c} q {{ p }} else {{ q }}); m as {rt} }}'][q]
        w(f'#[inline(never)] fn f{n}(x: {t}, y: {t}, z: {t}, a: {rt}, b: {rt}) -> {rt} {{ {body} }}')
        main.append(f'    let mut s = 0u64; for x in v.iter() {{ for y in v.iter() {{ for z in v.iter() {{ s = h(s, {nan(rt, f"f{n}(*x as {t}, *y as {t}, *z as {t}, {"3" if rt in INT else "3.0"}, {"4" if rt in INT else "4.0"})")}); }} }} }} println!("{n} {{}}", s);')
    w('fn main() {\n    let o = std::env::args().count() as f64;\n    let v: Vec<f64> = vec![f64::NAN * o, -f64::NAN, f64::INFINITY, -f64::INFINITY * o, 0.0, -0.0 * o, 1.0, o, -1.0, 7.5, 1e300, -2147483649.0, 4294967296.0, 1.8446744073709552e19, 5e-324];')
    for m in main: w(m)
    w('}')

def vec():
    main = []; T = INT + FT
    for n in range(34):
        t = R.choice(T); k = R.randint(0, 11); I = t in INT
        ops = ['wrapping_add','wrapping_sub','wrapping_mul'] if I else '+-*/'
        def b(a, c):
            if I and R.random() < .3: return f'({a} {R.choice("&|^")} {c})'
            o = R.choice(ops); return f'{a}.{o}({c})' if I else f'({a} {o} {c})'
        def ex(L, d): return R.choice(L) if d == 0 else b(ex(L, d-1), ex(L, R.randint(0, d-1)))
        d = R.randint(1, 3); u = R.choice([x for x in INT if B[x] >= 32]); c = R.choice(CM); K = lit(t, const(t)) if I else '1.5'
        if k == 0: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ let n = d.len().min(a.len()).min(b.len()); for i in 0..n {{ d[i] = {ex(["a[i]","b[i]","s","q"], d)}; }} n as u64 }}'
        elif k == 1: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ for i in 0..d.len().min(a.len()) {{ d[i] = {ex(["d[i]","a[i]","s"], d)}; }} 0 }}'
        elif k == 2: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ for x in d.iter_mut() {{ *x = {ex(["(*x)","s","q"], d)}; }} 1 }}'
        elif k == 3 and I: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ let mut r: {t} = s; for i in 0..a.len().min(b.len()) {{ r = r.wrapping_add({ex(["a[i]","b[i]","s"], d)}); }} r as u64 }}'
        elif k == 4 and I: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ let mut r: {u} = 1; for x in a.iter() {{ r = r.wrapping_add(*x as {u}); }} r as u64 }}'
        elif k == 5 and I: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ let mut r = 0usize; for x in a.iter() {{ if *x {c} s {{ r += 1; }} }} r as u64 * 1000 + a.iter().filter(|x| **x {R.choice(CM)} {K}).count() as u64 }}'
        elif k == 6 and I: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ let m = a.iter().copied().{R.choice(["min","max"])}().unwrap_or(s); let mut z = q; for x in b.iter() {{ z = z.{R.choice(["min","max"])}(*x); }} (m as u64) ^ (z as u64).rotate_left(9) }}'
        elif k == 7: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ let m = d.len() / 2; d[..m].fill(s); for i in m..d.len() {{ d[i] = q; }} 2 }}'
        elif k == 8: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ let n = d.len(); let g = (a.len() % 5 + 1).min(n); if a.len() % 2 == 0 {{ d.copy_within(g.., 0); }} else {{ d.copy_within(..n - g, g); }} for i in {R.randint(1,3)}..n {{ d[i] = d[i - 1]; if i % 7 == 6 {{ d[i] = s; }} }} 3 }}'
        elif k == 9: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ let g = {R.randint(1,4)}; for i in g..d.len() {{ d[i] = {b("d[i - g]", "s")}; }} for i in 0..d.len().saturating_sub(g) {{ d[i] = {b("d[i + g]","d[i]")}; }} 4 }}'
        elif k == 10 and I: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ let mut r: {t} = 0; let mut i = 0; while i + 2 < a.len() {{ r = r.wrapping_add({ex(["a[i]","a[i + 1]","a[i + 2]","s"], d)}); i += 1; }} let mut z = 0usize; for i in 0..a.len() {{ z = z.wrapping_add(i {R.choice("&|^")} (s as usize)); }} (r as u64) ^ (z as u64).rotate_left(17) }}'
        else: f = f'(d: &mut [{t}], a: &[{t}], b: &[{t}], s: {t}, q: {t}) -> u64 {{ for i in 0..d.len() {{ d[i] = (i as {t}); }} d.reverse(); let m = d.len().min(a.len()); d[..m].copy_from_slice(&a[..m]); {bits(t, "d.iter().copied().last().unwrap_or(s)")} }}'
        w(f'#[inline(never)] fn f{n}{f}')
        mk = (lambda z: f'(({z}) as {t})') if I else (lambda z: f'((({z}) % 1000) as {t} / 8.0)')
        main.append(f'''    {{ let mut s = 0u64; let a: Vec<{t}> = (0..90u64).map(|i| {mk("h(i, o) >> (i % 40)")}).collect(); let b: Vec<{t}> = (0..90u64).map(|i| {mk("h(i + 100, o)")}).collect(); let mut d: Vec<{t}> = vec![{'0' if I else '0.0'}; 90];
      for n in 0..70usize {{ for p in 0..4usize {{ for i in 0..90 {{ d[i] = b[89 - i]; }}
        let r = f{n}(&mut d[p..p + n], &a[p * 3 % 5..p * 3 % 5 + n], &b[p / 2..p / 2 + n], a[n], b[p]); s = h(s, r); for x in d.iter() {{ s = h(s, {nan(t, "*x")}); }} }} }} println!("{n} {{}}", s); }}''')
    w('fn main() {\n    let o = std::env::args().count() as u64;')
    for m in main: w(m)
    w('}')

def mem():
    ns = 4; S = []
    for k in range(ns):
        fs = []
        for i in range(R.randint(1, 7)):
            t = anyt(); fs.append((f'm{i}', t, R.choice([0, 0, 0, 1, 3, 5, 9, 17, 40, 130, 600])))
        S.append(fs); w('#[derive(Clone, Copy)] struct S%d { %s }' % (k, ', '.join(f'{n}: ' + (f'[{t}; {c}]' if c else t) for n, t, c in fs)))
        w(f'#[inline(never)] fn mk{k}(r: u64) -> S{k} {{ S{k} {{ ' + ', '.join(f'{n}: ' + (f'[(r % 97) as {t}; {c}]' if c else f'(r >> {R.randint(0,40)}) as u16 as {t}') for n, t, c in fs) + ' } }')
        def use(x): return ' '.join((f's = h(s, {nan(t, f"{x}.{n}[(r % {c}) as usize]")}); s = h(s, {nan(t, f"{x}.{n}[{c-1}]")});' if c else f's = h(s, {nan(t, f"{x}.{n}")});') for n, t, c in fs)
        w(f'#[inline(never)] fn us{k}(x: S{k}, a: f64, r: u64, y: S{k}, b: i8) -> u64 {{ let mut s = b as u64 ^ a.to_bits(); {use("x")} {use("y")} s }}')
        w(f'#[inline(never)] fn mu{k}(mut x: S{k}, r: u64) -> (S{k}, u64) {{ let y = x; ' + ' '.join((f'let i = (r % {c}) as usize; x.{n}[i] = (r >> 3) as {t}; x.{n}[{c} - 1 - i] = {R.choice(["7","127","0"])} as {t};' if c else f'x.{n} = (r & 63) as {t};') for n, t, c in fs) + f' (x, us{k}(y, 1.5, r, x, -3)) }}')
        w(f'#[inline(never)] fn ar{k}(v: &mut [S{k}], r: u64) -> u64 {{ let mut s = 0u64; let l = v.len(); for i in 0..l {{ let j = (i + r as usize) % l; let t = v[i]; v[i] = v[j]; v[j] = t; if i > 1 {{ v[i - 2] = v[i]; }} let x = &v[(i + 1) % l]; {use("x")} }} s }}')
        w(f'#[inline(never)] fn bi{k}(r: u64) -> u64 {{ let mut b = [[0u8; {R.choice([3, 100, 129, 5000])}]; {R.choice([2, 9, 40])}]; let mut z = [mk{k}(r); 3]; let l = b.len(); let m = b[0].len(); for i in 0..200usize {{ b[(i * 7 + r as usize) % l][(i * 13) % m] ^= i as u8; z[i % 3] = mk{k}(i as u64 + r); }} let mut s = 0u64; for q in b.iter() {{ for e in q.iter() {{ s = h(s, *e as u64); }} }} for x in z.iter() {{ {use("x")} }} s }}')
    w('fn main() {\n    let o = std::env::args().count() as u64;')
    for k in range(ns):
        w(f'    let mut s = 0u64; for i in 0..40u64 {{ let r = h(i, o); let x = mk{k}(r); let (y, z) = mu{k}(x, r); s = h(s, z); s = h(s, us{k}(y, i as f64, r, x, i as i8)); let g: fn(S{k}, f64, u64, S{k}, i8) -> u64 = us{k}; s = h(s, g(x, 0.5, r, y, 1)); let mut v = vec![x, y, mk{k}(r + 1), y, x]; s = h(s, ar{k}(&mut v, r % 1000)); s = h(s, bi{k}(r % 100)); }} println!("{k} {{}}", s);')
    w('}')

def idx():
    main = []
    for n in range(40):
        t = R.choice(INT + FT); mu = R.choice([1,2,3,4,5,8,9]); ad = R.choice([0,1,2,7,15,16,31,32,127,128,129,300]); it = R.choice(['u8','u16','u32','u64','usize','i32'])
        z = '0' if t in INT else '0.0'
        body = R.choice([f'v[(i as usize) * {mu} + {ad}]', f'{{ let k = (i as usize) * {mu}; v[k + {ad}] {"^ v[k]" if t in INT else "+ v[k]"} }}', f'{{ v[(i as usize) * {mu} + {ad}] = {"v[i as usize]" if R.random()<.5 else "5 as "+t}; v[(i as usize) + {ad}] }}',
           f'{{ let mut l = [{z}; 700]; let k = (i as usize) * {mu}; l[k + 3] = v[k]; l[(i as usize) + {ad}] = 9 as {t}; l[k + 3] {"^ l[" if t in INT else "- l["}(i as usize) + {ad}] }}',
           f'v[v.len() - 1 - (i as usize) * {mu}]', f'v[(i as usize * {mu}).wrapping_sub({min(ad,3)}) % v.len()]'])
        w(f'#[inline(never)] fn f{n}(v: &mut [{t}], i: {it}) -> {t} {{ {body} }}')
        main.append(f'    {{ let mut v: Vec<{t}> = (0..900u64).map(|i| (h(i, o) >> 50) as {t}).collect(); let mut s = 0u64; for i in 0..65u64 {{ s = h(s, {nan(t, f"f{n}(&mut v, i as {it})")}); }} for x in v.iter() {{ s = h(s, {nan(t,"*x")}); }} println!("{n} {{}}", s); }}')
    w('fn main() {\n    let o = std::env::args().count() as u64;')
    for m in main: w(m)
    w('}')

def panics():
    """Leaf functions that panic with every number of live values; the argument chooses which one."""
    main = []
    for n in range(16):
        k = R.randint(1, 8); p = sig(k); g = G(); g.v = [(f'p{i}', t) for i, t in enumerate(p)]; m = R.randint(0, 12)
        w(f'#[inline(never)] fn f{n}({", ".join(f"p{i}: {t}" for i, t in enumerate(p))}, z: usize) -> u64 {{' if k < 8 else f'#[inline(never)] fn f{n}({", ".join(f"p{i}: {t}" for i, t in enumerate(p[:7]))}, z: usize) -> u64 {{')
        g.v = g.v[:7]
        for i in range(m): t = anyt(); w(f'    let x{i}: {t} = {g.e(t,2)};'); g.v.append((f'x{i}', t))
        t = R.choice([x for x in INT]); a = R.choice([f'let t = [1u8, 2, 3]; let r = t[z] as u64;', f'let r = 100u64 / (z as u64 - 3 + z as u64 % 1);', f'if z == 3 {{ panic!("at {{}} {{}}", z, {g.pick("f64")}); }} let r = 1u64;', f'assert!(z != 3, "no {{}}", {g.pick(t)}); let r = 2u64;', f'let o: Option<u64> = if z == 3 {{ None }} else {{ Some(4) }}; let r = o.unwrap();', f'let o: Result<u64, String> = if z == 3 {{ Err(format!("{{:?}}", {g.pick("f32")})) }} else {{ Ok(4) }}; let r = o.expect("bad");', f'assert_eq!(z % 4, {g.pick("usize")} / 1000000 * 0 + z % 3); let r = 9u64;'])
        w('    ' + a.replace('z as u64 - 3 + z as u64 % 1', '(z as u64).wrapping_sub(3)')); w('    let mut s = r;')
        for q, t in g.v: w(f'    s = h(s, {nan(t, q)});')
        w('    s\n}')
        ar = ', '.join(f'(o + {R.randint(0,300)}) as {t}' for t in p[:7]); main.append(f'    if k == {n} || k == 99 {{ println!("{n} {{}}", f{n}({ar}, 0)); println!("{{}} {{:.3}}", f{n}({ar}, 2), (o as f64).sin()); println!("{{}}", f{n}({ar}, z)); }}')
    w('fn main() {\n    let o = 5u64; let k: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(99); let z: usize = std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(1);')
    for m in main: w(m)
    w('}')
def heap():
    """Values that live across allocations of every size: classes, growth over 2048, large blocks, shrinking, frees in every order."""
    w('#[derive(Clone, Debug, PartialEq)] struct N { a: u64, s: String, k: Vec<N>, b: Option<Box<[u16; 40]>> }')
    w('fn sum(n: &N) -> u64 { let mut t = h(n.a, n.s.len() as u64); for c in n.s.bytes() { t = h(t, c as u64); } if let Some(b) = &n.b { t = h(t, b[(n.a % 40) as usize] as u64); } for x in n.k.iter() { t = h(t, sum(x)); } t }')
    w('fn tree(d: u32, r: u64) -> N { let mut k = Vec::new(); if d > 0 { for i in 0..r % 4 { k.push(tree(d - 1, h(r, i))); } } N { a: r, s: "x".repeat((r % 70) as usize), k, b: if r % 3 == 0 { Some(Box::new([(r % 9999) as u16; 40])) } else { None } } }')
    F = 8
    for n in range(F):
        g = G(); k = R.randint(3, 7); p = sig(k); g.v = [(f'p{i}', t) for i, t in enumerate(p)]; t = R.choice(INT + FT + ['u8']); u = R.choice(INT)
        w(f'#[inline(never)] fn f{n}({", ".join(f"p{i}: {q}" for i, q in enumerate(p))}, r: u64) -> u64 {{')
        m = R.randint(2, 16)
        for i in range(m): q = anyt(); w(f'    let mut x{i}: {q} = {g.e(q, 1)};'); g.v.append((f'x{i}', q))
        z = '1' if t in INT else '0.5'
        w(f'    let mut v: Vec<{t}> = Vec::new(); let mut l: Vec<Vec<{u}>> = Vec::new(); let mut st = String::new(); let mut s = r;')
        w(f'    for i in 0..{R.choice([20, 60, 300, 700])}u64 {{')
        for _ in range(R.randint(3, 7)):
            j = R.randint(0, m-1); q = dict(g.v)[f'x{j}']; e = [f'v.push({g.pick(t)});', f'let b = Box::new({g.pick(q)}); x{j} = *b;', f'l.push(vec![{g.pick(u)}; (h(i, r) % {R.choice([3, 40, 300, 900])}) as usize]);',
                f'if l.len() > {R.randint(1,20)} {{ let y = l.swap_remove((i % 3) as usize); s = h(s, y.len() as u64); if let Some(e) = y.last() {{ s = h(s, *e as u64); }} }}',
                f'st.push_str("{"ab" * R.randint(0,9)}"); if st.len() > {R.choice([40, 2040, 5000])} {{ s = h(s, st.len() as u64); st = st[st.len() / 2..].to_string(); st.shrink_to_fit(); }}',
                f'x{j} = {g.e(q, 2)};', f'if i % {R.randint(5, 50)} == 4 {{ v.truncate(v.len() / 3); v.shrink_to_fit(); }}', f'let c = v.clone(); if c.len() > 2 {{ let a = c[(i % c.len() as u64) as usize]; s = h(s, {nan(t, "a")}); }}',
                f'let mut c = l.clone(); c.sort_by(|a, b| {{ let q = [a.len(), b.len(), i as usize]; let w = vec![q[0]; 3]; w[(q[2] % 3)].cmp(&q[1]).then(b.len().cmp(&a.len())) }}); for y in c.iter() {{ s = h(s, y.len() as u64); }}',
                f'if i % 9 == 0 {{ let y = tree(3, h(r, i)); let c = y.clone(); drop(y); s = h(s, sum(&c)); }}', f'let y = format!("{{}} {{:?}}", {g.pick(u)}, {g.pick("f32")}); s = h(s, y.len() as u64);'][R.choice([0,0,1,1,2,2,3,3,4,5,5,6,7,8,9,10])]
            w('        ' + e)
        w('    }')
        w(f'    for e in v.iter() {{ s = h(s, {nan(t, "*e")}); }} for y in l.iter() {{ for e in y.iter() {{ s = h(s, *e as u64); }} }} for c in st.bytes() {{ s = h(s, c as u64); }}')
        for i in range(m): w(f'    s = h(s, {nan(dict(g.v)[f"x{i}"], f"x{i}")});')
        w('    s\n}')
        g.sig = p; globals().setdefault('HS', []).append(p)
    w('fn main() {\n    let o = std::env::args().count() as u64;')
    for n, p in enumerate(HS):
        ar = ', '.join(f'(h(r, {i}) >> {R.randint(0,60)}) as {t}' for i, t in enumerate(p)); w(f'    for r in 0..12u64 {{ let r = r * o; println!("{n} {{}}", f{n}({ar}, r)); }}')
    w('}')

def slots():
    """Arrays on the stack: vector loops over one and two of them, frames around 1 to 5 pages, recursion."""
    main = []
    for n in range(14):
        t = R.choice(INT + FT); I = t in INT; N = R.choice([16, 24, 33, 64, 100, 257]); c = R.choice(CM); u = R.choice([x for x in INT if B[x] >= 32])
        op = (lambda a, b: f'{a}.{R.choice(["wrapping_add","wrapping_sub","wrapping_mul"])}({b})') if I else (lambda a, b: f'({a} {R.choice("+-*/")} {b})')
        z = '0' if I else '0.0'; g = R.randint(0, 4)
        L = [f'for i in 0..{N} {{ a[i] = {op("a[i]", "b[i]")}; }}', f'for i in 0..m {{ b[i] = {op("a[i]", "s")}; }}', f'for i in 0..{N - g} {{ a[i] = b[i + {g}]; }}', f'a[..m].fill(s);', f'for x in b.iter_mut() {{ *x = {op("*x", "s")}; }}'.replace('*x.', '(*x).'),
             f'for i in 0..{N} {{ c[i] = {op("a[i]", op("b[i]", "s"))}; }}', f'for i in {g}..{N} {{ a[i - {g}] = {op("c[i]", "a[i]")}; }}']
        if I: L += [f'let mut z = 0{u}; for x in a.iter() {{ z = z.wrapping_add(*x as {u}); }} r = h(r, z as u64);', f'let mut z: {t} = 0; for i in 0..m {{ z = z.wrapping_add({op("a[i]","b[i]")}); }} r = h(r, z as u64);',
             f'r = h(r, a.iter().filter(|x| **x {c} s).count() as u64);', f'r = h(r, a[..m].iter().copied().min().unwrap_or(s) as u64); r = h(r, b.iter().copied().max().unwrap_or(s) as u64);', f'for i in 0..{N} {{ if a[i] {c} b[i] {{ r = h(r, i as u64); }} }}']
        body = ' '.join(R.choice(L) for _ in range(R.randint(3, 7)))
        w(f'#[inline(never)] fn f{n}(m: usize, s: {t}, o: u64) -> u64 {{ let mut a = [{z}{t}; {N}]; let mut b = [{z}{t}; {N}]; let mut c = [{z}{t}; {N}]; let mut r = o; for i in 0..{N} {{ a[i] = (h(i as u64, o) >> 50) as {t}; b[i] = (h(o, i as u64) >> 58) as {t}; }} for q in 0..3u64 {{ {body} c[(q as usize) % {N}] = s; }} for i in 0..{N} {{ r = h(r, {nan(t, "a[i]")}); r = h(r, {nan(t, "b[i]")}); r = h(r, {nan(t, "c[i]")}); }} r }}')
        main.append(f'    for m in [0usize, 1, 7, 15, 16] {{ println!("{n} {{}}", f{n}(m, {"m as " + t}, o)); }}')
    for n in range(8):
        k = R.choice([4096, 8192, 12288, 16384, 20480]) + R.choice([-300, -200, -150, -128, -112, -96, -80, -64, -56, -48, -40, -32, -24, -16, -8, 0, 8, 16, 100])
        w(f'#[inline(never)] fn d{n}(k: u64, x: u64, y: f64) -> u64 {{ let mut b = [x as u8; {k}]; b[(k * 97 % {k}) as usize] = 3; b[0] ^= 1; b[{k-1}] ^= 2; if k == 0 {{ return h(x, y.to_bits()) ^ b[{k-1}] as u64; }} let r = d{n}(k - 1, h(x, k), y + 0.5); h(r, b[(x % {k}) as usize] as u64 + b[0] as u64 * 7 + b[{k-1}] as u64) }}')
        main.append(f'    println!("d{n} {{}}", d{n}(150, o, 0.25)); if std::env::args().nth(1).as_deref() == Some("{n}") {{ println!("{{}}", d{n}(u64::MAX, o, 0.5)); }}')
    w('fn main() {\n    let o = std::env::args().take(1).count() as u64;')
    for m in main: w(m)
    w('}')
def fold():
    """Loads used in compares and arithmetic, chains of bool, casts that keep the register, sums of u32, divisions."""
    main = []
    S = [R.choice(INT) for _ in range(6)]; F = ['f32', 'f64']
    w('#[derive(Clone, Copy, Debug)] struct P { ' + ', '.join(f'p{i}: {t}' for i, t in enumerate(S)) + ', g: f32, d: f64, b: bool, c: char, n: [u8; 5] }')
    def field(t): return [f'p{i}' for i, u in enumerate(S) if u == t]
    for n in range(26):
        t = R.choice(S + INT); u = R.choice(INT); T = R.choice(F); c = lambda: R.choice(CM); g = 'g' if T == 'f32' else 'd'
        k = lambda q=t: lit(q, const(q))
        m = lambda q=t: R.choice([f'a[i]', f'a[i + 1]', f'a[i % 7]', f'l[i & 3]', f'l[2]', f'(*z)', f'a[i * 2 % a.len()]'] + [f'ps[i % ps.len()].{x}' for x in field(t)] * 2 + [f'q.{x}' for x in field(t)]) if q == t else k(q)
        fm = lambda: R.choice([f'e[i]', f'e[i + 1]', f'j[i & 3]', f'(*y)', f'ps[i % ps.len()].{g}', f'q.{g}'])
        A = lambda: R.choice(['add', 'sub', 'mul', 'add', 'sub'])
        cond = lambda: '(' + R.choice([f'x {c()} {m()}', f'{m()} {c()} x', f'{m()} {c()} {k()}', f'{m()} {c()} {m()}', f'f {c()} {fm()}', f'{fm()} {c()} f', f'{fm()} {c()} {fm()}', f'ps[i % ps.len()].b', f'ps[i % ps.len()].c {c()} \'k\'', f'q.n[i % 5] {c()} {R.randint(0, 255)}']) + ')'
        chain = lambda: '(' + R.choice([' | ', ' || ', ' & ', ' && ', ' ^ ']).join(cond() for _ in range(R.randint(2, 4))) + ')'
        ch = lambda: f'(matches!(ps[i % ps.len()].c, \'a\'..=\'z\' | \'A\'..=\'F\' | \'_\' | \'0\'..=\'9\') {R.choice(["|", "&", "!="])} {cond()})'
        any_ = lambda: R.choice([cond, chain, ch])()
        st = lambda: R.choice([
            f'if {any_()} {{ s = s.wrapping_add({k("u64")}); }} else {{ x = x.wrapping_{A()}({m()}); }}',
            f'x = x.wrapping_{A()}({m()});', f'x = {m()}.wrapping_{A()}(x);', f'x {R.choice("&|^")}= {m()};', f'x = {m()} {R.choice("&|^")} {m()};',
            f'f = f {R.choice("+-*/")} {fm()};', f'f = {fm()} {R.choice("+-*/")} f;', f'f = {fm()} {R.choice("+-*")} {fm()};',
            f'a[i % 5] = a[i % 5].wrapping_{A()}(x);', f'{{ let old = a[i]; a[i + 1] = x; x = x.wrapping_{A()}(old); }}', f'{{ let old = e[i]; e[i + 1] = f; f = f {R.choice("+-*")} old; }}',
            f's = h(s, ({any_()}) as u64);', f'{{ let t = {any_()}; if t {{ s = s.wrapping_add(3); }} s ^= t as u64; }}', f'{{ let t = {any_()}; s ^= if t {{ 5 }} else {{ s >> 3 }}; o[i & 3] = t; }}',
            f's = s.wrapping_add({m()} as {u} as u64);', f's = s.wrapping_add((x as u8 as char as u32 as {u} as i64 as i32 as u32) as u64);', f's = h(s, ps[i % ps.len()].c as u32 as u64); if ps[i % ps.len()].c as u32 as u8 > 90 {{ s ^= 9; }}',
            f's ^= (x as i32 as u32 as u64).wrapping_add({m()} as i64 as i32 as i64 as u64);', f's ^= x as {u} as i32 as {R.choice(INT)} as u64;',
            f'x = x.wrapping_{R.choice(["div", "rem"])}({m()} | 1);', f'if let Some(v) = x.checked_{R.choice(["div", "rem", "add", "sub", "mul"])}({m()}) {{ x = v; s ^= 1; }}', f's = (s {R.choice("/%")} (({m()} as u64) | 1)) ^ (s << 7);', f's = ((s as i64).wrapping_{R.choice(["div", "rem"])}(({m()} as i64) | 1)) as u64 ^ (s << 9);',
            f'*z = z.wrapping_{A()}(x);', f'break_if!({any_()});'])
        body = ' '.join(st() for _ in range(R.randint(3, 8))).replace('break_if!(', 'if s & 63 == 0 && (').replace(');', ');') 
        body = re.sub(r'if s & 63 == 0 && \((.*?)\);$', r's ^= 1;', body) if 'if s & 63 == 0' in body else body
        body = body.replace('if s & 63 == 0 && (', 's ^= 2 * u64::from(')
        w(f'#[inline(never)] fn f{n}(a: &mut [{t}], e: &mut [{T}], ps: &[P], q: &P, z: &mut {t}, y: &{T}, (mut x, mut f): ({t}, {T}), mut s: u64) -> u64 {{ let l = [a[1], x, a[3], a[2]]; let j = [e[1], f, e[3], e[2]]; let mut o = [false; 4]; for i in 0..a.len() - 1 {{ {body} }} s = h(s, x as u64); s = h(s, if f == f {{ f.to_bits() as u64 }} else {{ 7 }}); s ^ (l[1] as u64) ^ (j[1] {c()} f) as u64 ^ o[1] as u64 }}')
        main.append(f'    {{ let mut a: Vec<{t}> = v.iter().map(|x| *x as {t}).collect(); let mut e: Vec<{T}> = v.iter().map(|x| *x as {T} / 3.0).collect(); let mut z = {k()}; let mut s = 1; for (i, x) in v.iter().enumerate() {{ s = h(s, f{n}(&mut a, &mut e, &ps, &ps[i], &mut z, &{R.choice(FC)}, (*x as {t}, *x as {T}), s)); }} println!("{n} {{s}} {{z}} {{}}", a.iter().fold(0u64, |s, x| h(s, *x as u64))); }}')
    for n in range(4):
        r = R.choice(['u64', 'usize', 'u64']); N = R.choice([31, 32, 33, 40, 64, 97, 200]); g = R.randint(0, 5)
        L = [f'let mut s = {const(r) if R.random() < .3 else 0}{r}; for x in a {{ s = s.wrapping_add(*x as {r}); }} s as u64', f'a.iter().map(|x| *x as {r}).sum::<{r}>() as u64', f'let mut s = 0{r}; for i in {g}..a.len() {{ s += a[i] as {r}; }} s as u64', f'let mut b = [0u32; {N}]; for i in 0..{N} {{ b[i] = a[i % a.len()] ^ i as u32; }} let mut s = 0{r}; for x in b.iter() {{ s += *x as {r}; }} s as u64']
        w(f'#[inline(never)] fn s{n}(a: &[u32]) -> u64 {{ {R.choice(L)} }}')
        main.append(f'    for m in [6, {N}, 32, 64, 71, 160, 163, 500] {{ let a: Vec<u32> = (0..m).map(|i| if i % 3 == 0 {{ u32::MAX }} else {{ h(i as u64, o as u64) as u32 }}).collect(); println!("s{n} {{}}", s{n}(&a)); }}')
    vals = R.sample(E, 24)
    w('fn main() {\n    let o = std::env::args().take(1).count() as i64;')
    w('    let v: Vec<i64> = vec![' + ', '.join(f'({((x + (1<<63)) % (1<<64)) - (1<<63)}i64).wrapping_mul(o)' if (x + (1<<63)) % (1<<64) else 'i64::MIN' for x in vals) + '];')
    w('    let ps: Vec<P> = v.iter().enumerate().map(|(i, x)| P { ' + ', '.join(f'p{i}: (*x >> {R.choice([0,0,1,7])}) as {t}' for i, t in enumerate(S)) + ", g: if i == 5 { f32::NAN } else { *x as f32 }, d: if i == 9 { f64::NAN } else { *x as f64 * 0.5 }, b: x & 5 == 1, c: (32 + (h(*x as u64, 5) % 95) as u8) as char, n: [i as u8, *x as u8, 200, 90, 7] }).collect();")
    for m in main: w(m)
    w('}')
def narrow():
    """Chains of 8 and 16-bit values and bool: every operation meets every other one, with garbage above the bits."""
    main = []; NT = ['i8', 'u8', 'i16', 'u16']; AR = ['add', 'sub', 'mul']
    for n in range(30):
        T = [R.choice(NT) for _ in range(3)]; live = [('x', T[0]), ('y', T[1]), ('z', T[2])]; body = []
        def val(t):
            c = [a for a, u in live if u == t]
            if c and R.random() < .75: return R.choice(c)
            c = [f'({a} as {t})' for a, u in live if u != 'bool' or t != 'bool']
            if t == 'bool':
                a, u = R.choice([q for q in live if q[1] != 'bool']); return f'({a} {R.choice(CM)} {lit(u, const(u))})'
            return R.choice(c) if R.random() < .85 else lit(t, const(t))
        def op(t):
            a, b = val(t), val(t); sh = R.randint(0, B[t] - 1); u = R.choice(NT)
            return R.choice([f'{a}.wrapping_{R.choice(AR)}({b})'] * 5 + [f'({a} {R.choice("&|^")} {b})'] * 3 + [f'({a} << {sh})', f'({a} >> {sh})', f'{a}.wrapping_shl({val("u8")} as u32)', f'({a} >> ({val("u8")} as u32 & {B[t]-1}))',
                f'(if {val("bool")} {{ {a} }} else {{ {b} }})', f'(if {val(u)} {R.choice(CM)} {val(u)} {{ {a} }} else {{ {b} }})', f'!{a}', f'{a}.wrapping_neg()', f'{a}.rotate_left({sh})', f'{a}.{R.choice(["min", "max"])}({b})',
                f'{a}.wrapping_{R.choice(["div", "rem"])}({b} | 1)', f'{a}.checked_{R.choice(AR)}({b}).unwrap_or({val(t)})', f'{a}.saturating_{R.choice(AR)}({b})', f'{a}.wrapping_{R.choice(AR)}({lit(t, const(t))})', f'({a} & {lit(t, const(t))})', f'(({a} as {R.choice(INT)}) as {t})', f'({a}.count_ones() as {t})'])
        def cmp_():
            t = R.choice(NT); a, b = val(t), val(t)
            return R.choice([f'({a} {R.choice(CM)} {b})'] * 3 + [f'({a} {R.choice(CM)} {lit(t, const(t))})'] * 2 + [f'({a} & {lit(t, const(t))} {R.choice(["==", "!="])} 0)'] * 2 + [f'({val("bool")} {R.choice(["&", "|", "^", "&&", "||", "==", "!=", "<"])} {val("bool")})', f'!{val("bool")}'])
        k = 0
        for _ in range(R.randint(5, 14)):
            r = R.random(); k += 1; t = R.choice(T + NT)
            if r < .5: body.append(f'let v{k} = {op(t)};'); live.append((f'v{k}', t))
            elif r < .65: body.append(f'let v{k} = {cmp_()};'); live.append((f'v{k}', 'bool'))
            elif r < .72: body.append(f'x = {op(T[0])};')
            elif r < .78: body.append(f'if {cmp_()} {{ y = {op(T[1])}; }}')
            elif r < .82: body.append(f'if {cmp_()} {{ s = h(s, {val(R.choice(NT))} as u64); }} else {{ z = {op(T[2])}; }}')
            elif r < .86: body.append(f's = s.wrapping_add({val(R.choice(NT))} as {R.choice(INT)} as u64);')
            elif r < .89: body.append(f'b[{val("u8")} as usize % 9] = {val("u8")}; y ^= b[{val("u8")} as usize & 7] as {T[1]};')
            elif r < .92: body.append(f's ^= g[{val("u8")} as usize] as u64;')
            elif r < .95: body.append(f'd += {val(R.choice(NT))} as {R.choice(FT)} as f64;')
            elif r < .97: body.append(f's = h(s, k({val("i8")}, {val("u16")}, {val("bool")}));')
            else: body.append(f'w[i & 3] = {val("i16")}; s = s.wrapping_add(w[(i + 1) & 3] as u64);')
        a, u = R.choice([q for q in live if q[1] in NT]); body.append(f's = h(s, {a} as u64);')
        w(f"#[inline(never)] fn f{n}(mut x: {T[0]}, mut y: {T[1]}, mut z: {T[2]}, g: &[i8; 256], mut s: u64) -> {R.choice(['u64'])} {{ let mut b = [3u8; 9]; let mut w = [0i16; 4]; let mut d = 0.0f64; for i in 0..3usize {{ {' '.join(body)} z = z.wrapping_add(i as {T[2]}); }} s = h(s, d.to_bits()); h(s, x as u64 ^ (y as u64) << 1 ^ (z as u64) << 2) ^ b[2] as u64 }}")
        rt = R.choice(NT)
        w(f'#[inline(never)] fn r{n}(x: {T[0]}, y: {T[1]}) -> {rt} {{ (x as {rt}).wrapping_{R.choice(AR)}(y as {rt}) {R.choice(["", "", "^ 5", ">> 1"])} }}')
        main.append(f'    let mut s = 0u64; for a in v.iter() {{ for c in v.iter() {{ s = f{n}(*a as {T[0]}, *c as {T[1]}, (*a >> 3) as {T[2]}, &g, s); s = h(s, r{n}(*a as {T[0]}, *c as {T[1]}) as u64); }} }} println!("{n} {{}}", s);')
    w('#[inline(never)] fn k(a: i8, b: u16, c: bool) -> u64 { (a as i64 as u64) ^ ((b as u64) << 9) ^ ((c as u64) << 40) }')
    vals = R.sample(E, 24)
    w('fn main() {\n    let o = std::env::args().take(1).count() as i64; let mut g = [0i8; 256]; for i in 0..256 { g[i] = (i as u8).wrapping_mul(37) as i8; }')
    w('    let v: Vec<i64> = vec![' + ', '.join(f'({((x + (1<<63)) % (1<<64)) - (1<<63)}i64).wrapping_mul(o)' if (x + (1<<63)) % (1<<64) else 'i64::MIN' for x in vals) + '];')
    for m in main: w(m)
    w('}')
globals()[kind](); print('\n'.join(out))
