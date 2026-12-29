"""Writes edge programs for x86-64 into the folder given. Every program is compared with rustc debug."""
import random, sys, os
out = sys.argv[1]; os.makedirs(out, exist_ok=True)
R = random.Random(20261229)
def w(name, text): open(f'{out}/{name}.rs', 'w').write(text)
INTS = [('i8', 8, 1), ('u8', 8, 0), ('i16', 16, 1), ('u16', 16, 0), ('i32', 32, 1), ('u32', 32, 0), ('i64', 64, 1), ('u64', 64, 0),
        ('isize', 64, 1), ('usize', 64, 0), ('i128', 128, 1), ('u128', 128, 0)]
def limits(b, s): return (-(1 << b - 1), (1 << b - 1) - 1) if s else (0, (1 << b) - 1)
def edges(b, s, extra=4):
    lo, hi = limits(b, s); v = {lo, lo + 1, hi, hi - 1, 0, 1, 2, 3, 7, 10}
    if s: v |= {-1, -2, -3, -7, -10}
    for k in (7, 8, 15, 16, 31, 32, 63, 64, b // 2, b - 1, b - 2):
        for d in (-1, 0, 1):
            for x in ((1 << k) + d, -(1 << k) + d):
                if lo <= x <= hi and (b < 128 or d == 0): v.add(x)
    for _ in range(extra): v.add(R.randint(lo, hi))
    v = sorted(v)
    if len(v) > 34: v = sorted(set(R.sample(v, 30)) | {lo, hi, 0, 1, lo + 1})
    return v
def lit(x, t): return f'{t}::MIN' if x < 0 and x == -(1 << int({'isize': '64'}.get(t, t[1:])) - 1) else str(x)

for t, b, s in INTS:
    v = edges(b, s)
    arr = ', '.join(lit(x, t) for x in v)
    neg = 'if let Some(_) = a.checked_neg() { print!(" {}", -a); }' if s else ''
    w(f'ops_{t}', f'''// all operators of {t} at its edges
fn values() -> Vec<{t}> {{ vec![{arr}] }}
#[inline(never)] fn add(a: {t}, b: {t}) -> {t} {{ a + b }}
#[inline(never)] fn sub(a: {t}, b: {t}) -> {t} {{ a - b }}
#[inline(never)] fn mul(a: {t}, b: {t}) -> {t} {{ a * b }}
#[inline(never)] fn div(a: {t}, b: {t}) -> {t} {{ a / b }}
#[inline(never)] fn rem(a: {t}, b: {t}) -> {t} {{ a % b }}
fn main() {{
    let v = values();
    for &a in &v {{
        print!("{{a}} {{:?}} {{:x}} {{:b}}", a, a, a);
        {neg}
        println!(" {{}} {{}} {{}} {{}} {{}} {{}}", !a, a.leading_zeros(), a.trailing_zeros(), a.count_ones(), a.swap_bytes(), a.reverse_bits());
        for &b in &v {{
            print!("{{b}}: {{}} {{}} {{}}", a.wrapping_add(b), a.wrapping_sub(b), a.wrapping_mul(b));
            print!(" {{}} {{}} {{}}", a & b, a | b, a ^ b);
            print!(" {{}}{{}}{{}}{{}}{{}}{{}}", (a < b) as u8, (a <= b) as u8, (a > b) as u8, (a >= b) as u8, (a == b) as u8, (a != b) as u8);
            if let Some(x) = a.checked_add(b) {{ print!(" +{{}} {{}}", add(a, b), x == a + b); }}
            if let Some(x) = a.checked_sub(b) {{ print!(" -{{}} {{}}", sub(a, b), x == a - b); }}
            if let Some(x) = a.checked_mul(b) {{ print!(" *{{}} {{}}", mul(a, b), x == a * b); }}
            if let Some(x) = a.checked_div(b) {{ print!(" /{{}} {{}}", div(a, b), x == a / b); }}
            if let Some(x) = a.checked_rem(b) {{ print!(" %{{}} {{}}", rem(a, b), x == a % b); }}
            if b != 0 {{ print!(" w{{}} {{}}", a.wrapping_div(b), a.wrapping_rem(b)); }}
            println!(" s{{}} {{}} {{}} {{}}", a.saturating_add(b), a.saturating_sub(b), a.min(b), a.max(b));
        }}
        for n in 0..{b}u32 {{
            print!("{{}} {{}} {{}} {{}} ", a << n, a >> n, a.rotate_left(n), a.rotate_right(n));
        }}
        for n in [{b}u32, {b + 1}, {2 * b}, {2 * b + 3}, 255, 256, u32::MAX] {{ print!("{{}} {{}} {{}} ", a.wrapping_shl(n), a.wrapping_shr(n), a.rotate_left(n)); }}
        println!();
    }}
}}
''')
    # one trap per process: operator, a and b are arguments
    lo, hi = limits(b, s)
    w(f'trap_{t}', f'''// traps of {t}
fn main() {{
    let args: Vec<String> = std::env::args().collect();
    let a: {t} = args[2].parse().unwrap();
    let op = args[1].as_str();
    let n: i64 = if op.starts_with("sh") {{ args[3].parse().unwrap() }} else {{ 0 }};
    let b: {t} = if op.starts_with("sh") {{ 1 }} else {{ args[3].parse().unwrap() }};
    let mut c = a;
    let r: {t} = match op {{
        "add" => a + b,
        "sub" => a - b,
        "mul" => a * b,
        "div" => a / b,
        "rem" => a % b,
        "adds" => {{ c += b; c }}
        "muls" => {{ c *= b; c }}
        "one" => a + 1,
        "less" => a - 1,
        "three" => a * 3,
        {'"neg" => -a, "abs" => a.abs(),' if s else ''}
        "shl8" => a << (n as i8), "shr8" => a >> (n as i8),
        "shlu" => a << (n as u8), "shru" => a >> (n as u8),
        "shl32" => a << (n as i32), "shr32" => a >> (n as i32),
        "shl64" => a << n, "shr64" => a >> n,
        "shlo" => {{ c <<= n as u16; c }}
        _ => a.pow(b as u32),
    }};
    println!("{{r}}");
}}
''')
    small = sorted({lo, lo + 1, hi, hi - 1, 0, 1, 2, 3, hi // 2, hi // 2 + 1, 10} | ({-1, -2, lo // 2, lo // 2 - 1} if s else set()))
    lines = []
    for op in ('add', 'sub', 'mul', 'div', 'rem', 'adds', 'muls'):
        for x in small:
            for y in small:
                if op in ('div', 'rem') and not (y == 0 or y == -1): continue
                if op in ('adds', 'muls') and R.random() > .25: continue
                lines.append((op, x, y))
    for x in small:
        for op in ('one', 'less', 'three') + (('neg', 'abs') if s else ()): lines.append((op, x, 0))
        for op in ('pow',):
            for y in (0, 1, 2, 7, 9): lines.append((op, x, y))
    for x in (1, hi, lo):
        for op in ('shl8', 'shr8', 'shlu', 'shru', 'shl32', 'shr32', 'shl64', 'shr64', 'shlo'):
            for y in (0, b - 1, b, b + 1, -1, 64, 128, 256, 1 << 32):
                if op[3:] == '8' and not -128 <= y <= 127 or op[3:] == '32' and y >= 1 << 32: continue
                lines.append((op, x, y))
    if b == 128: lines = [l for l in lines if R.random() < .6]
    open(f'{out}/trap_{t}.args', 'w').write('\n'.join(' '.join(map(str, l)) for l in lines))

# casts
names = [t for t, *_ in INTS]
body = ''
for t, b, s in INTS:
    v = edges(b, s, 8)
    body += f'    let v: Vec<{t}> = vec![{", ".join(lit(x, t) for x in v)}];\n    for a in v {{ print!("{t} {{a}}:");'
    for u in names: body += f' print!(" {{}}", a as {u});'
    body += ' print!(" {} {} {:?} {:?}", (a as f32).to_bits(), (a as f64).to_bits(), a as f32, a as f64);'
    if t == 'u8': body += ' print!(" {:?}", a as char);'
    body += ' println!(); }\n'
w('casts_int', f'fn main() {{\n{body}    for c in [\'a\', \'\\0\', \'\\u{{10ffff}}\', \'é\'] {{ println!("{{}} {{}} {{}} {{}} {{}}", c as u8, c as i8, c as u16, c as u32, c as i128); }}\n    for c in [true, false] {{ println!("{{}} {{}} {{}}", c as u8, c as i64, c as u128); }}\n}}\n')
for f, fb, ib in (('f32', 32, 'u32'), ('f64', 64, 'u64')):
    pat = []
    man, exp = (23, 8) if fb == 32 else (52, 11)
    bias = (1 << exp - 1) - 1
    for k in (-1, 0, 1, 6, 7, 8, 9, 15, 16, 17, 23, 24, 30, 31, 32, 33, 52, 53, 62, 63, 64, 65, 126, 127, 128, 129, 1000):
        if k + bias >= (1 << exp) - 1: continue
        base = (k + bias) << man
        for d in (0, 1, 2, -1, -2, 1 << man - 1, (1 << man - 1) + 1, 3 << man - 2):
            for sg in (0, 1 << fb - 1): pat.append(base + d | sg)
    inf = ((1 << exp) - 1) << man
    for x in (0, 1, 2, (1 << man) - 1, 1 << man, inf - 1, inf, inf + 1, inf | 1 << man - 1, inf | (1 << man) - 1): pat += [x, x | 1 << fb - 1]
    pat += [R.getrandbits(fb) for _ in range(600)] + [(R.randint(bias - 5, bias + 70) << man) | R.getrandbits(man) | R.getrandbits(1) << fb - 1 for _ in range(600)]
    conv = ''.join(f' print!(" {{}}", a as {u});' for u in names)
    other = 'f64' if f == 'f32' else 'f32'
    nums = ', '.join(map(str, pat))
    w(f'casts_{f}', f'fn main() {{\n    let v: Vec<{ib}> = vec![{nums}];\n    for b in v {{ let a = {f}::from_bits(b); print!("{{b}}:");{conv}\n        let o = a as {other}; if o.is_nan() {{ println!(" nan"); }} else {{ println!(" {{}}", o.to_bits()); }} }}\n}}\n')
    # printing, and parsing back
    fm = [R.getrandbits(fb) for _ in range(3000)] + [R.randint(0, 5000) for _ in range(50)] + pat[:400]
    fm += [(R.randint(bias - 20, bias + 60) << man) | R.getrandbits(man) for _ in range(1500)]
    w(f'print_{f}', f'''fn main() {{
    let mut s: u64 = 88172645463325252;
    let v: Vec<{ib}> = vec![{', '.join(map(str, fm))}];
    for (i, b) in v.into_iter().enumerate() {{ let a = {f}::from_bits(b);
        println!("{{}} {{:?}} {{:.0}} {{:.1}} {{:.3}} {{:.17}}", a, a, a, a, a, a);
        println!("{{:e}} {{:10.2}}|{{:<12.3}}|{{:+}}|{{:08.1}}", a, a, a, a, a);
        println!("{{}}", a);
        let t = format!("{{a}}"); let back: {f} = t.parse().unwrap(); if back.to_bits() != b && !a.is_nan() {{ println!("BACK {{b}}"); }}
        s ^= s << 13; s ^= s >> 7; s ^= s << 17;
        if i % 3 == 0 {{ let n = (s % 100000000) as {f} / 1000.0; println!("{{}} {{:?}} {{:.2}}", n, n, n); }}
    }}
    for i in 0..400 {{ let a = i as {f} / 8.0; println!("{{:.0}} {{:.1}} {{:.2}} {{}}", a, a, a, a); }}
}}
''')
    sp = [0, 1 << fb - 1, 1, inf, inf | 1 << fb - 1, inf | 1 << man - 1, inf - 1, bias << man, bias << man | 1 << fb - 1, (bias + 1) << man, (bias - 1) << man, (bias - 1) << man | 1 << fb - 1,
          (bias << man) + (1 << man - 1), (bias + 1 << man) + (1 << man - 2), (bias + man << man) + 1, (bias + man - 1 << man) + 1, (bias - 1 << man) - 1] + [R.getrandbits(fb) for _ in range(12)] + [(R.randint(bias - 3, bias + 6) << man) | R.getrandbits(man) | R.getrandbits(1) << fb - 1 for _ in range(14)]
    w(f'math_{f}', f'''fn show(n: &str, a: {f}) {{ if a.is_nan() {{ print!(" {{n}}nan"); }} else {{ print!(" {{n}}{{}}", a.to_bits()); }} }}
fn main() {{
    let v: Vec<{f}> = [{', '.join(map(str, sp))}].iter().map(|&b: &{ib}| {f}::from_bits(b)).collect();
    for &a in &v {{
        show("a", a);
        show("neg", -a); show("abs", a.abs()); show("floor", a.floor()); show("ceil", a.ceil()); show("trunc", a.trunc()); show("round", a.round());
        show("sqrt", a.sqrt()); show("fract", a.fract()); show("signum", a.signum()); show("recip", 1.0 / a);
        println!(" {{}} {{}} {{}} {{}}", a.is_nan(), a.is_finite(), a.is_sign_negative(), a == a);
        for &b in &v {{
            show("", a + b); show("", a - b); show("", a * b); show("", a / b); show("%", a % b);
            print!(" {{}}{{}}{{}}{{}}{{}}{{}}", (a < b) as u8, (a <= b) as u8, (a > b) as u8, (a >= b) as u8, (a == b) as u8, (a != b) as u8);
            let k = if a < b {{ 1 }} else if a >= b {{ 2 }} else {{ 3 }}; let l = if !(a > b) {{ 1 }} else {{ 2 }}; let m = if a != b && !(a <= b) {{ 1 }} else {{ 2 }};
            let mut n = 0; while a < b && n < 2 {{ n += 1; }}
            print!(" {{k}}{{l}}{{m}}{{n}} {{:?}} {{:?}}", a.partial_cmp(&b), a.total_cmp(&b));
            if !a.is_nan() && !b.is_nan() && a != b {{ show("min", a.min(b)); show("max", a.max(b)); }}
            show("fma", a.mul_add(b, 1.5)); show("fma", b.mul_add(1.25, a)); println!();
        }}
    }}
}}
''')

# calls: signatures of every mixture, values kept over calls, deep expressions
SC = ['i8', 'u8', 'i16', 'u16', 'i32', 'u32', 'i64', 'u64', 'usize', 'f32', 'f64', 'bool', 'char', 'i128', 'u128']
ST = {'P1': [('a', 'u8'), ('b', 'f32')], 'P2': [('a', 'f64'), ('b', 'f64'), ('c', 'f64')], 'P3': [('a', 'i64'), ('b', 'u16'), ('c', 'i8'), ('d', 'f32'), ('e', 'u64')],
      'P4': [('a', 'i128'), ('b', 'u8')], 'P5': [('a', 'i32'), ('b', 'i32')], 'P6': [('a', 'f32'), ('b', 'f32')], 'P7': [('a', 'u64')] + [(c, 'i32') for c in 'bcdefgh']}
def value(t, depth=0):
    if t in ST: return t + ' { ' + ', '.join(f'{n}: {value(u)}' for n, u in ST[t]) + ' }'
    if t.startswith('('): return '(' + ', '.join(value(u) for u in t[1:-1].split(', ')) + ')'
    if t == 'bool': return R.choice(['true', 'false'])
    if t == 'char': return repr(R.choice('aZ9é')).replace('"', "'")
    if t[0] == 'f': return f'{R.randint(-4000, 4000) / 8!r}{t}' if R.random() < .5 else f'{R.randint(1, 99)}.25{t}'
    b = {'usize': 64}.get(t) or int(t[1:]); lo, hi = limits(b, t[0] == 'i'); x = R.choice([lo, hi, 0, 1, R.randint(lo, hi)])
    return f'{t}::MIN' if x == lo and lo < 0 else f'({x}{t})' if x < 0 else f'{x}{t}'
progs = 6
for p in range(progs):
    text = ''
    for n, f in ST.items(): text += f'#[derive(Clone, Copy, Debug, PartialEq)] struct {n} {{ {", ".join(f"{a}: {t}" for a, t in f)} }}\n'
    text += 'fn mix(h: u64, b: u64) -> u64 { (h ^ b).wrapping_mul(0x100000001b3).rotate_left(23) }\n'
    main = ''
    for k in range(70):
        n = R.randint(0, 8 if k % 3 == 0 else 4)
        pool = SC + list(ST) + ['(u8, f64)', '(i64, i64)', '(f32, i128)'] if k % 3 else R.choice([['f64', 'f32'], ['i64', 'u8', 'f64'], ['i8', 'u16', 'f32'], ['bool', 'f64', 'i32'], ['u8', 'f64', 'char', 'i32']])
        ts = [R.choice(pool) for _ in range(n)]
        ret = R.choice(SC + (list(ST) + ['(u8, f64)', '(i64, i64)'] if k % 3 else []) + ['f64', 'f32'])
        ps = ', '.join(f'x{i}: {t}' for i, t in enumerate(ts))
        same = [i for i, t in enumerate(ts) if t == ret]
        res = f'x{R.choice(same)}' if same else value(ret)
        text += f'#[inline(never)] fn f{k}({ps}) -> {ret} {{\n    let mut h = {R.getrandbits(60)}u64;\n'
        for i, t in enumerate(ts): text += f'    println!("{{:?}}", x{i});\n' if R.random() < .5 else f'    h = mix(h, format!("{{:?}}", x{i}).len() as u64);\n'
        ints = [f'(x{i} as i64)' for i, t in enumerate(ts) if t in SC and t not in ('char',) and t[0] != 'f' and t != 'bool']
        fl = [f'(x{i} as f64)' for i, t in enumerate(ts) if t in ('f32', 'f64')]
        if ints:
            e = ints[0]
            for _ in range(R.randint(3, 14)): e = f'({e}).{R.choice(["wrapping_add", "wrapping_sub", "wrapping_mul"])}({R.choice(ints)}{R.choice([" ^ ", " | ", " & "])}{R.randint(1, 1 << 40)})' if R.random() < .6 else f'({R.choice(ints)} >> {R.randint(0, 63)}).wrapping_add({e})'
            text += f'    println!("{{}}", {e});\n'
        if fl:
            e = fl[0]
            for _ in range(R.randint(3, 20)): e = f'({R.choice(fl)} * {R.randint(1, 9)}.5 {R.choice("+-*")} ({e}))' if R.random() < .5 else f'(({e}) {R.choice("+-*/")} ({R.choice(fl)} {R.choice("+-")} 0.375))'
            text += f'    println!("{{:?}}", {e});\n'
        text += f'    println!("{{h}}");\n    {res}\n}}\n'
        args = ', '.join(value(t) for t in ts)
        main += f'    println!("{k}: {{:?}}", f{k}({args}));\n'
        if n <= 6 and (k % 3 == 0 or n <= 2) and not {'i128', 'u128'} & {ret, *ts}:
            main += f'    let g: fn({", ".join(ts)}) -> {ret} = f{k}; println!("{{:?}}", g({", ".join(value(t) for t in ts)}));\n'
        if k % 5 == 0 and n < 8:
            main += f'    {{ let c = |{ps}| {{ println!("{{keep}}"); f{k}({", ".join(f"x{i}" for i in range(n))}) }}; println!("{{:?}}", c({", ".join(value(t) for t in ts)})); }}\n'
    text += f'fn main() {{\n    let keep = String::from("kept"); let k1 = 1.5f64; let k2 = 77u64; let k3 = -3i8; let k4 = 2.5f32; let k5 = i128::MIN + 5;\n{main}    println!("{{keep}} {{k1}} {{k2}} {{k3}} {{k4}} {{k5}}");\n}}\n'
    w(f'calls_{p}', text)

# frames
for size in (4000, 4096, 4097, 8192, 16384, 65536, 1000000, 7000000):
    w(f'frame_{size}', f'''#[inline(never)] fn work(n: usize) -> u64 {{ let mut a = [0u8; {size}]; a[n % {size}] = 3; a[{size} - 1] = 9; let mut s = 0u64; let mut i = 0; while i < {size} {{ s += a[i] as u64 * (i as u64 + 1); i += {max(1, size // 5000)}; }} s + a[0] as u64 }}
#[inline(never)] fn pass(a: [u64; {min(size, 65536) // 8}]) -> [u64; {min(size, 65536) // 8}] {{ let mut b = a; b[1] += a[{min(size, 65536) // 8} - 1]; b }}
fn main() {{ println!("{{}} {{}}", work(5), work({size} + 100)); let mut a = [7u64; {min(size, 65536) // 8}]; a[2] = 1; let b = pass(a); println!("{{}} {{}} {{}} {{}}", b[0], b[1], b[2], b[{min(size, 65536) // 8} - 1]); }}
''')

# panics with values to drop, at many places
w('unwind', """struct D(&'static str, u64);
impl Drop for D { fn drop(&mut self) { println!("drop {} {}", self.0, self.1); } }
fn hit(k: &mut i64) -> u64 { *k -= 1; if *k == 0 { panic!("hit at last") } *k as u64 }
#[inline(never)] fn many(a: D, b: D, k: &mut i64, x: f64, y: f64, z: u8, w: D) -> D { let s = String::from("text"); let c = D("c", hit(k) + b.1); let big = [z; 9000]; hit(k); drop(b); let e = D("e", hit(k) + big[s.len()] as u64); if x < y { hit(k); return w } hit(k); a.1.min(c.1).min(e.1); a }
fn deep(n: u32, k: &mut i64) -> u64 { let d = D("deep", n as u64); if n == 0 { return hit(k) } let r = deep(n - 1, k) + hit(k); r + d.1 }
enum E { One(D), Two(D, D), None }
fn closure(k: &mut i64) -> Vec<D> { let own = D("own", 1); let mut f = |i: u64| { let t = D("t", i + own.1); hit(k); t }; let mut v = vec![]; for i in 0..3 { v.push(f(i)); } v }
struct S { a: D, b: Option<D>, c: Box<D>, v: Vec<D> }
fn build(k: &mut i64) -> S { S { a: { hit(k); D("sa", 1) }, b: { hit(k); Some(D("sb", 2)) }, c: { hit(k); Box::new(D("sc", 3)) }, v: { hit(k); vec![D("v1", 4), D("v2", hit(k)), D("v3", hit(k))] } } }
fn main() {
    let arg: Vec<String> = std::env::args().collect(); let mut n: i64 = arg[1].parse().unwrap(); let k = &mut n;
    let first = D("first", 0);
    let r = many(D("a", 1), D("b", 2), k, 1.5, 2.5, 7, D("w", 3)); println!("r {}", r.1);
    let (h1, h2) = (D("b2", hit(k)), D("w2", hit(k))); let q = many(D("a2", 1), h1, k, 2.5, 1.5, 8, h2); println!("q {}", q.1);
    println!("{}", deep(4, k));
    for i in 0..3 { let e = match i { 0 => E::One(D("one", hit(k))), 1 => E::Two(D("two", hit(k)), D("three", hit(k))), _ => E::None }; hit(k); if let E::Two(x, _) = e { hit(k); println!("{}", x.1); } }
    let v = closure(k); hit(k); println!("{}", v.len());
    let mut s = build(k); hit(k); s.a = D("again", hit(k)); s.b = None; hit(k); let c = s.c; hit(k); println!("{} {} {}", c.1, s.v.len(), s.a.1);
    let mut words = vec![String::from("x"), String::from("y")]; words.push(format!("{}", hit(k))); println!("{}", words.join("-"));
    println!("end {} {}", first.1, k);
}
""")
open(f'{out}/unwind.args', 'w').write('\n'.join(map(str, range(1, 62))))
w('overflow', """fn down(n: u64, a: [u64; 40]) -> u64 { let mut b = a; b[(n % 40) as usize] += n; if n == u64::MAX { return 0 } down(n + 1, b) + b[3] }
fn main() { println!("before"); println!("{}", down(0, [1; 40])); }
""")
w('overflow_big', """fn down(n: u64) -> u64 { let mut b = [n; 30000]; b[(n % 30000) as usize] += n; if n == u64::MAX { return 0 } down(n + b[7] / (b[7] + 1) + 1) + b[3] }
fn main() { println!("before"); println!("{}", down(0)); }
""")
# atomics in every order, one width after the other, with neighbours that must stay
T = [('I8', 'i8'), ('U8', 'u8'), ('I16', 'i16'), ('U16', 'u16'), ('I32', 'i32'), ('U32', 'u32'), ('I64', 'i64'), ('U64', 'u64'), ('Isize', 'isize'), ('Usize', 'usize')]
body = ''
for a, t in T:
    body += f'    {{ let c = [Atomic{a}::new({t}::MIN), Atomic{a}::new({t}::MAX), Atomic{a}::new({t}::MAX)]; let x = &c[1];\n'
    b = {'isize': 64, 'usize': 64}.get(t) or int(t[1:]); s = t[0] == 'i'
    for i in range(60):
        v = lit(R.choice(edges(b, s)), t); o = R.choice(['Relaxed', 'Acquire', 'Release', 'AcqRel', 'SeqCst'])
        f = R.choice(['fetch_add', 'fetch_sub', 'fetch_and', 'fetch_or', 'fetch_xor', 'fetch_nand', 'fetch_min', 'fetch_max', 'swap'])
        body += f'        println!("{{}} {{}}", x.{f}({v}, {o}), x.load({R.choice(["Relaxed", "Acquire", "SeqCst"])}));\n'
        if i % 6 == 0: body += f'        x.store({v}, {R.choice(["Relaxed", "Release", "SeqCst"])}); println!("{{:?}} {{:?}}", x.compare_exchange({v}, 5, {o}, Relaxed), x.compare_exchange({v}, 6, SeqCst, Acquire)); fence(SeqCst);\n'
    body += '        println!("{} {}", c[0].load(SeqCst), c[2].load(SeqCst)); }\n'
w('atomic', 'use std::sync::atomic::{*, Ordering::*};\nfn main() {\n' + body + '    let b = AtomicBool::new(true); println!("{} {} {} {}", b.fetch_and(false, SeqCst), b.fetch_or(true, SeqCst), b.fetch_xor(true, AcqRel), b.swap(true, SeqCst));\n    println!("{:?} {:?} {}", b.compare_exchange(true, false, SeqCst, SeqCst), b.compare_exchange(true, false, SeqCst, SeqCst), b.fetch_nand(true, SeqCst));\n}\n')

for f, fb in (('f32', 32), ('f64', 64)):
    sp = ['0.0', '-0.0', '1.0', '-1.0', '0.5', '-0.5', '2.0', '3.0', '-3.0', '0.1', '10.0', '700.0', '-700.0', '1e30', '-1e30', '1e-30', '88.7', '-104.0', '710.0', '-746.0', '1024.0', '-1075.0', '128.0', '-150.0', f'{f}::MAX', f'{f}::MIN_POSITIVE', f'{f}::INFINITY', f'{f}::NEG_INFINITY', f'{f}::NAN', f'{f}::EPSILON', f'{f}::from_bits(1)']
    one = ['sin', 'cos', 'tan', 'exp', 'ln', 'log2', 'log10', 'asin', 'acos', 'atan', 'sinh', 'cosh', 'tanh', 'exp2', 'exp_m1', 'ln_1p', 'cbrt', 'sqrt']
    body = ''.join(f' s("{o}", a.{o}());' for o in one)
    w(f'libm_{f}', f"""fn s(n: &str, a: {f}) {{ print!(" {{n}} {{a:?}}"); }}
fn main() {{
    let mut v: Vec<{f}> = vec![{', '.join(sp)}];
    let mut s0: u64 = 88172645463325252;
    for i in 0..1500 {{ s0 ^= s0 << 13; s0 ^= s0 >> 7; s0 ^= s0 << 17; if i % 3 == 0 {{ v.push({f}::from_bits({'(s0 >> 32) as u32' if fb == 32 else 's0'})); }} else {{ v.push(((s0 >> 40) as {f} / 65536.0 - 128.0) * (if i % 3 == 1 {{ 1.0 }} else {{ 0.03125 }})); }} }}
    for &a in &v {{ print!("{{a:?}}:");{body} println!(); }}
    for (i, &a) in v.iter().enumerate() {{ for &b in v[..{len(sp)}].iter() {{ if i < 200 {{ s("pow", a.powf(b)); s("atan2", a.atan2(b)); s("hypot", a.hypot(b)); s("rem", a % b); s("powi", a.powi(3)); println!(); }} }} }}
}}
""")

# how deep may a function call itself? One process per depth and kind.
w('depth', """struct D(String); impl Drop for D { fn drop(&mut self) { if self.0.len() > 100 { println!("x"); } } }
fn plain(n: u64) -> u64 { if n == 0 { 0 } else { plain(n - 1) + 1 } }
fn text(n: u64) -> usize { if n == 0 { return 0 } let d = D(format!("{n}")); text(n - 1) + d.0.len() }
fn tree(n: u64, v: &mut Vec<u64>) -> u64 { if n == 0 { return v.len() as u64 } v.push(n); let mut s = 0; for (i, x) in v.iter().enumerate().take(3) { s += x * i as u64; } match n % 3 { 0 => { let a = s + 1; let b = a * 2; s = b - a; } 1 => { let c = s ^ 5; s = c & 0xffff; } _ => { let e = [s, 1, 2]; s = e[1] + e[2]; } } let r = tree(n - 1, v); r + s % 7 }
fn list(n: u64) -> Option<Box<u64>> { if n == 0 { return Some(Box::new(1)) } let mut words = vec![n, n + 1]; words.sort(); if words.contains(&7) { words.clear(); } let r = list(n - 1)?; let t = words.iter().map(|x| x % 5).sum::<u64>(); Some(Box::new(*r + t)) }
fn main() { let a: Vec<String> = std::env::args().collect(); let n: u64 = a[2].parse().unwrap(); match a[1].as_str() { "plain" => println!("{}", plain(n)), "text" => println!("{}", text(n)), "tree" => println!("{}", tree(n, &mut vec![])), _ => println!("{:?}", list(n)) } }
""")

# one print of many values of all kinds, with texts C's printf would read differently
text = 'fn t(n: u64) -> bool { n % 2 == 1 }\nfn main() {\n    let one = std::env::args().count() as u64;\n'
kinds = {'i8': '-128i8', 'u8': '255u8', 'i16': 'i16::MIN', 'u16': '65535u16', 'i32': 'i32::MIN', 'u32': 'u32::MAX', 'i64': 'i64::MIN', 'u64': 'u64::MAX', 'isize': '-1isize', 'usize': 'usize::MAX', 'i128': 'i128::MIN', 'u128': 'u128::MAX',
         'f32': '-0.1f32', 'f64': '1e300f64', 'char': "'é'", 'bool': 'true', 's': '"100%d %s %%"', 'g': 'String::from("%n x")'}
for k, v in kinds.items(): text += f'    let v{k} = {v};\n'
for i in range(500):
    n = R.randint(1, 16); fmt = ''; args = []
    for _ in range(n):
        k = R.choice(list(kinds) if i % 3 else ['i8', 'u64', 'bool', 'f64', 'i32'])
        fmt += R.choice(['', ' ', '%', '%d', '%%', '{{', '}}', 'é', '\\n', '%5$n', '\\\\'])
        fmt += (R.choice(['{:.0}', '{:.3}', '{:.12}', '{}', '{:?}']) if k in ('f32', 'f64') else R.choice(['{}', '{}', '{:?}', '{:>6}'])) if R.random() < .95 else '{:?}'
        args.append(f't(one + {R.randint(0, 9)})' if k == 'bool' else 'v' + k if k not in ('i8', 'i32', 'u64') or R.random() < .5 else f'(v{k} {R.choice(["/", "%"])} {R.randint(2, 9)})')
    text += f'    {R.choice(["println", "print", "println", "eprintln"])}!("{fmt}", {", ".join(args)});\n'
w('printing', text + '}\n')
