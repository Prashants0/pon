"""simfuzz.py PON FILES [SEED]: random code on fields and elements that are floats, in loops, against rustc -O. Prints every number's bits."""
import os, random, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
PON, FILES, SEED = os.path.abspath(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 1
FIELDS = ['x', 'y', 'z', 'w']

def function(r, n):
    ty = r.choice(['f64', 'f32'])
    has = r.choice([2, 3, 3, 4])
    extra = r.choice(['', 'm: f64, ', 'm: f32, ', 'k: u32, '])
    fields = [f'{g}{f}' for g in 'pv' for f in FIELDS[:has]]
    first = r.random() < .5
    S = f'S{n}'
    out = [f'#[derive(Clone, Copy)] struct {S} {{ {extra if first else ""}{", ".join(f + ": " + ty for f in fields)}{", " + extra[:-2] if extra and not first else ""} }}']
    names = []
    def leaf(k):
        c = r.random()
        if c < .35: return f'{r.choice("so")}.{r.choice("pv")}#'
        if c < .5: return f'a[{r.randrange(0, 5)} + $]'
        if c < .6: return f'a[(i + $) % 8]'
        if c < .7 and names: return r.choice(names) + '#'
        if c < .75 and names: return r.choice(names) + 'x'
        if c < .83: return r.choice(['@[i % 4 + $]', '@[i % 5 + $]', '@[k + $]'])
        return r.choice(['t', 't', '0.5' + ty, '1.25' + ty, 's.px', 'o.vy', 'u'])
    def expr(d):
        if d == 0 or r.random() < .15: return leaf(0)
        c = r.random()
        if c < .35: return f'({expr(d-1)} + {expr(d-1)})'
        if c < .55: return f'({expr(d-1)} - {expr(d-1)})'
        if c < .8: return f'({expr(d-1)} * {expr(d-1)})'
        if c < .87: return f'({expr(d-1)} / {expr(d-1)})'
        if c < .94: return f'(-{expr(d-1)})'
        return f'{expr(d-1)}.sqrt()'
    def lane(e, k):
        e = e.replace('#', FIELDS[k]).replace('$', str(k))
        main = r.choice('AB')
        while '@' in e: e = e.replace('@', f'T{r.choice([main, main, main, "A", "B"])}{n}', 1)
        return e
    body = []
    for _ in range(r.randrange(1, 6)):
        e = expr(r.randrange(1, 4))
        kind = r.random()
        order = list(range(has))
        if r.random() < .2: r.shuffle(order)
        lines = []
        new = None
        if kind < .35:
            new = f'q{len(names)}'
            lines = [f'let {new}{FIELDS[k]}: {ty} = {lane(e, k)};' for k in order]
        elif kind < .75:
            g, op = r.choice('pv'), r.choice(['=', '+=', '-=', '*='])
            lines = [f's.{g}{FIELDS[k]} {op} {lane(e, k)};' for k in order]
        elif kind < .9:
            b = r.randrange(0, 5)
            lines = [f'a[{b + k}] = {lane(e, k)};' for k in order]
        else:
            lines = [f'u += {lane(e, k)};' for k in order]
        if r.random() < .2: lines.insert(r.randrange(len(lines) + 1), r.choice(['a[i % 8] = t;', 'if s.px > t { s.vy = -s.vy; }', 's.px = a[i % 8];', 'u = u * 0.5;', 'a[(i + 3) % 8] += s.vx;', 's.vx = f(s.vx);']))
        if new: names.append(new)
        body += lines
    for t in 'AB': out.append(f'{r.choice(["const", "const", "static"])} T{t}{n}: [{ty}; 9] = [{", ".join(f"{r.uniform(-3, 3):.3f}" for _ in range(9))}];')
    out.append(f'''
#[inline(never)] fn step{n}(all: &mut [{S}], o: &{S}, a: &mut [{ty}; 8], t: {ty}, k: usize) -> {ty} {{
    let mut u: {ty} = 0.0;
    #[allow(unused)] fn f(x: {ty}) -> {ty} {{ x.floor() * 0.5 }}
    for (i, s) in all.iter_mut().enumerate() {{
        {chr(10).join("        " + l for l in body).strip()}
    }}
    u
}}
fn run{n}() {{
    let mut all: Vec<{S}> = (0..7).map(|i| {{ let i = i as {ty}; {S} {{ {"m: 1.0, " if "m:" in extra else "k: 3, " if extra else ""}{", ".join(f"{f}: i * {r.uniform(-2, 2):.3f} + {r.uniform(-3, 3):.3f}" for f in fields)} }} }}).collect();
    let o = all[2];
    let mut a: [{ty}; 8] = [{", ".join(f"{r.uniform(-3, 3):.3f}" for _ in range(8))}];
    for k in 0..{r.choice([1, 2, 5])} {{
        let u = step{n}(&mut all, &o, &mut a, 0.1 + k as {ty}, k);
        b{ty}(u);
        for s in &all {{ {" ".join(f"b{ty}(s.{f});" for f in fields)} {"bm64(s.m as f64);" if "m:" in extra else ""} }}
        for x in a {{ b{ty}(x); }}
        println!();
    }}
}}''')
    return '\n'.join(out)

def program(seed):
    r = random.Random(seed)
    n = 25
    return '\n'.join(['fn bf64(x: f64) { if x.is_nan() { print!("nan "); } else { print!("{:x} ", x.to_bits()); } }',
        'fn bm64(x: f64) { bf64(x) }',
        'fn bf32(x: f32) { if x.is_nan() { print!("nan "); } else { print!("{:x} ", x.to_bits()); } }'] + [function(r, i) for i in range(n)]
        + ['fn main() {'] + [f'    println!("{i}"); run{i}();' for i in range(n)] + ['}'])

def one(seed):
    with tempfile.TemporaryDirectory() as d:
        src = f'{d}/p.rs'
        open(src, 'w').write(program(seed))
        a = subprocess.run(['rustc', '--edition', '2024', '-O', '-Awarnings', src, '-o', f'{d}/r'], capture_output=True, text=True)
        if a.returncode: return seed, 'rustc refuses: ' + a.stderr[:600]
        want = subprocess.run([f'{d}/r'], capture_output=True, text=True)
        for mode in (['--release'], []):
            b = subprocess.run([PON, 'build', '--no-daemon', *mode, src, '-o', f'{d}/p'], capture_output=True, text=True)
            if b.returncode: return seed, f'pon {mode} refuses: ' + b.stderr[:600]
            got = subprocess.run([f'{d}/p'], capture_output=True, text=True)
            if (got.returncode, got.stdout) != (want.returncode, want.stdout):
                w, g = want.stdout.split('\n'), got.stdout.split('\n')
                at = next((i for i, (x, y) in enumerate(zip(w, g)) if x != y), -1)
                f = next((l for l in reversed(w[:at + 1]) if l.isdigit()), '?')
                return seed, f'{mode} DIFFERENT in run{f} (exit {got.returncode}, {want.returncode}):\n{w[at][:300]}\n{g[at][:300]}'
    return seed, ''
with ThreadPoolExecutor(os.cpu_count()) as pool: found = [x for x in pool.map(one, range(SEED, SEED + FILES)) if x[1]]
for s, m in found[:8]: print('seed', s, m)
if found:
    import re
    seed, m = found[0]
    n = re.search(r'run(\d+) ', m)
    if n: print('\n'.join(l for l in program(seed).split(f'struct S{n[1]} ')[1].split('#[derive')[0].split('\n')))
print(FILES * 25, 'functions,', len(found), 'files are wrong')
sys.exit(bool(found))
