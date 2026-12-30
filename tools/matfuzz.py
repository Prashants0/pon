"""matfuzz.py PON FILES [SEED]: matrices, mostly of constants, and points that are turned by them, against rustc -O. Prints every number's bits."""
import os, random, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
if sys.argv[1] != 'show': PON, FILES, SEED = os.path.abspath(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 1

def function(r, n):
    ty = r.choice(['f64', 'f32', 'f32', 'f32'])
    N = r.choice([2, 3, 4, 4, 4])
    odd = [f'{r.uniform(-3, 3):.4f}' for _ in range(3)]
    def number():
        c = r.random()
        if c < .35: return '0.0'
        if c < .55: return '1.0'
        if c < .62: return r.choice(['-1.0', '-0.0', '2.0', '0.5'])
        return r.choice(['', '', '-']) + r.choice(odd).lstrip('-')
    # Rows of constants, or numbers from outside
    known = r.random() < .8
    m = [[number() if known or r.random() < .5 else f'q[{r.randrange(8)}]' for _ in range(N)] for _ in range(N)]
    W = N * N
    def term(a, b): return f'{a} * {b}' if r.random() < .8 else f'{b} * {a}'
    def row(i, get, col=None):
        t = [term(f'm[{i}][{j}]', get(j)) for j in range(N)]
        if r.random() < .15: t[r.randrange(N)] = f'm[{i}][{r.randrange(N)}]'
        if r.random() < .1: t.append(get(r.randrange(N)))
        if r.random() < .05: r.shuffle(t)
        e = t[0]
        for x in t[1:]: e = f'({e} {r.choice("+++++-")} {x})' if odd_ops else f'{e} + {x}'
        return e
    odd_ops = r.random() < .3
    body = []
    kind = r.random()
    order = list(range(N))
    if r.random() < .15: r.shuffle(order)
    if kind < .6:
        # Points that are turned
        body += [f'let w{i} = {row(i, lambda j: f"p[{j}]")};' for i in order]
        if r.random() < .3: i, j = r.sample(range(N), 2); body.append(r.choice([f'let w{i} = w{j};', f'let w{i} = p[{j}];', f'let w{i} = w{i} + w{j};', f'let w{i} = p[{i}] * p[{j}];']))
        body += [f'p[{i}] {r.choice(["=", "=", "=", "+=", "*="]) if odd_ops else "="} w{i};' for i in order]
    elif kind < .85:
        # A product of matrices that goes round
        body.append(f'let o = *b;')
        body.append(f'let mut c = [[0.0{ty}; {N}]; {N}];')
        if r.random() < .5: body.append(f'for i in 0..{N} {{ for j in 0..{N} {{ c[i][j] = {" + ".join(f"m[i][{k}] * o[{k}][j]" for k in range(N))}; }} }}')
        else: body.append(f'for i in 0..{N} {{ for j in 0..{N} {{ for k in 0..{N} {{ c[i][j] += o[i][k] * m[k][j]; }} }} }}')
        body.append('*b = c; p[0] = b[0][1] + p[1];')
    else:
        # The same product in several lanes, some without one
        v = [r.choice([f'p[{r.randrange(N)}]', f'p[{r.randrange(N)}] * {number()}', f'p[0] * {odd[0].lstrip("-")}', f'p[1] * {odd[0].lstrip("-")}', 't * p[0]', 't', f'p[{r.randrange(N)}] * q[1]']) for _ in range(N)]
        k = r.choice(['p[{}]', 'q[{}]', '{}.5'])
        body += [f'let w{i} = {v[i]}{"" if r.random() < .1 else r.choice([" + ", " + ", " - ", " * "]) + k.format(i)};' for i in range(N)]
        body += [f'p[{i}] = w{i};' for i in order]
        if r.random() < .3: body.append('t = t + w0;')
    M = ', '.join('[' + ', '.join(x) + ']' for x in m)
    where = r.random()
    top = f'const M{n}: [[{ty}; {N}]; {N}] = [{M}];' if known and where < .4 else ''
    let = f'let m = M{n};' if top else f'let m: [[{ty}; {N}]; {N}] = [{M}];'
    start = lambda: r.choice(['1.0', '0.0', '-0.0', f'{ty}::INFINITY', f'{ty}::NAN', '1e-310' if ty == 'f64' else '1e-42', '-1e30']) if r.random() < .12 else f'{r.uniform(-9, 9):.3f}'
    return f'''
{top}
#[inline(never)] fn work{n}(all: &mut [[{ty}; {N}]], b: &mut [[{ty}; {N}]; {N}], q: &[{ty}; 8], mut t: {ty}, turns: usize) -> {ty} {{
    {let}
    for _ in 0..turns {{ for p in all.iter_mut() {{
        {chr(10).join("        " + l for l in body).strip()}
    }} }}
    t
}}
fn run{n}() {{
    let mut all: [[{ty}; {N}]; 5] = [{", ".join("[" + ", ".join(start() for _ in range(N)) + "]" for _ in range(5))}];
    let mut b: [[{ty}; {N}]; {N}] = [{", ".join("[" + ", ".join(start() for _ in range(N)) + "]" for _ in range(N))}];
    let q: [{ty}; 8] = [{", ".join(start() for _ in range(8))}];
    for k in 0..3usize {{
        let u = work{n}(&mut all, &mut b, &q, 0.1 + k as {ty}, k);
        b{ty}(u);
        for x in all.iter().chain(&b).flatten() {{ b{ty}(*x); }}
        println!();
    }}
}}'''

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
if sys.argv[1] == 'show': print(program(int(sys.argv[2]))); sys.exit()
with ThreadPoolExecutor(os.cpu_count()) as pool: found = [x for x in pool.map(one, range(SEED, SEED + FILES)) if x[1]]
for s, m in found[:8]: print('seed', s, m)
if found:
    import re
    seed, m = found[0]
    n = re.search(r'run(\d+) ', m)
    if n: print('\n'.join(l for l in program(seed).split(f'struct S{n[1]} ')[1].split('#[derive')[0].split('\n')))
print(FILES * 25, 'functions,', len(found), 'files are wrong')
sys.exit(bool(found))
