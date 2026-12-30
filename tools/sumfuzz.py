"""sumfuzz.py PON FILES [SEED]: random loops with running sums in floats, against rustc -O. Prints every number's bits."""
import os, random, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
F = 'xyzw'
def function(r, n):
    ty = r.choice(['f64', 'f32', 'f32'])
    sums, lets = [], [0]
    def lane(e, k): return e.replace('#', F[k]).replace('$', str(k))
    def leaf(names):
        c = r.random()
        if c < .3: return f'o.{r.choice("pv")}#'
        if c < .4: return f's.{r.choice("pv")}#'
        if c < .55: return f'a[{r.randrange(0, 5)} + $]'
        if c < .63: return f'a[(j + $) % 8]'
        if c < .8 and names: return r.choice(names)
        return r.choice(['t', 't', '0.5' + ty, '1.25' + ty, 's.px', 'o.vy', 'o.m', '(j as ' + ty + ')'])
    def expr(d, names):
        if d == 0 or r.random() < .2: return leaf(names)
        c = r.random()
        if c < .35: return f'({expr(d-1, names)} + {expr(d-1, names)})'
        if c < .55: return f'({expr(d-1, names)} - {expr(d-1, names)})'
        if c < .85: return f'({expr(d-1, names)} * {expr(d-1, names)})'
        if c < .93: return f'({expr(d-1, names)} / {expr(d-1, names)})'
        return f'(-{expr(d-1, names)})'
    def cond(names): return r.choice([f'o.px > {r.uniform(-3, 3):.2f}', 'i == j', 'o.vx * o.vx + o.vy * o.vy < 6.0', 'a[j % 8] > t', 'j % 3 == 1', lane(expr(1, names), 0) + ' < t'])
    def update(names, few=None):
        g, has = r.choice(sums)
        c = r.random()
        e = expr(r.randrange(0, 3), names)
        if c < .62: st = f'{g}# {r.choice(["+=", "+=", "-="])} {e};'
        elif c < .7: st = f'{g}# *= {e};'
        elif c < .78: st = f'{g}# = {e} {r.choice("+-*")} {g}#;'
        elif c < .84: st = f'{g}# = {r.choice(["0.0", "t", e])};'
        elif c < .87: st = f'{g}# = ({g}# + {e}) * {expr(1, names)};'
        # With itself, or with another sum
        elif c < .92: o = r.choice([g, g, r.choice([x for x, n in sums if n >= has])]); st = r.choice([f'{g}# {r.choice(["+=", "-="])} {o}# * {e};', f'{g}# = ({g}# + {e}) * ({o}# - {expr(1, names)});', f'{g}# *= {o}#;', f'{g}# = {e} - {o}# / 3.0;', f'{g}# {r.choice(["+=", "-=", "*="])} {o}#;', f'{g}# = {o}# - {g}#; {g}# *= {e};'])
        else: st = f'{g}# += {e}; {g}# -= {expr(1, names)};'
        order = list(range(has))
        if r.random() < .2: r.shuffle(order)
        if r.random() < .12: order.pop()
        out = [lane(st, k) for k in order]
        if r.random() < .06: out[0] = lane(f'{g}# += {expr(1, names)};', order[0])
        return out
    def block(d, names, ways):
        names, out = list(names), []
        for _ in range(r.randrange(1, 5)):
            c = r.random()
            if c < .2:
                v = f'q{lets[0]}'; lets[0] += 1
                e = expr(r.randrange(1, 3), names)
                out += [f'let {v}{F[k]}: {ty} = {lane(e, k)};' for k in range(4)]
                names.append(v + '#')
            elif c < .4 and d:
                out.append(f'if {cond(names)} {{')
                out += block(d - 1, names, ways)
                if r.random() < .3: out.append(r.choice(ways))
                if r.random() < .4: out += ['} else {'] + block(d - 1, names, ways)
                out.append('}')
            elif c < .44: out.append(f'if {cond(names)} {{ {r.choice(ways)} }}')
            elif c < .48: out.append(r.choice(['a[j % 8] += t;', 'a[3] = o.px;', 'a[(i + 1) % 8] = t - o.vy;']))
            elif c < .5: out.append(lane(f'if {r.choice(sums)[0]}# > 1000.0 {{ {r.choice(ways)} }}', 0))
            elif c < .56:
                # Loaded, written in between, and only then used
                g, has = r.choice(sums)
                b = r.choice(['1 + ', '3 + ', 'i + ', 'j % 5 + ', 'j % 4 + '])
                out += [f'let p{k} = a[{b}{k}];' for k in range(has)]
                w = f'a[{b}{r.randrange(has)}] = {r.choice(["t", "o.px", "o.vy", "1.5"])};'
                out.append(w if r.random() < .5 else f'if {cond(names)} {{ {w} }}')
                op = r.choice(['+=', '-=', '*='])
                out += [f'{g}{F[k]} {op} p{k};' for k in range(has)]
            elif c < .62:
                # One number after the other, and two that come from any of them; one is mostly needed only behind the loop
                g, has = r.choice(sums); i = lets[0]; lets[0] += 1
                one, two = r.choice(['e', 'h', g]), r.choice(['e', 'h'])
                a, b, op = expr(1, names), leaf(names), r.choice('+*-')
                for k in range(has):
                    x, y = (r.choice(['e', 'h']), two) if r.random() < .15 else (one, two)
                    if r.random() < .1: y = r.choice(['e', 'h'])
                    n = lambda v: f'{g}{F[k]}' if v == g else f'{v}{i}{F[k]}'
                    out += [f'let e{i}{F[k]} = {g}{F[k]} + {lane(a, k)};', f'let h{i}{F[k]} = e{i}{F[k]} {op} {lane(b, k)};', f'l{F[k]} = {n(x)} + 1.5;', f'{g}{F[k]} = {n(y)} * 0.5;']
            elif c < .635: out.append(lane(f'{r.choice(sums)[0]}# = f({r.choice(sums)[0]}#);', 0))
            else: out += update(names)
        return out
    for g in range(r.randrange(1, 4)): sums.append((f'g{g}', r.choice([2, 3, 3, 4])))
    decl = [f'let mut {g}{F[k]}: {ty} = {r.choice(["0.0", "0.0", "0.0", "t", "a[2]"])};' for g, has in sums for k in range(has)] + [f'let mut l{f}: {ty} = t;' for f in F]
    use = lambda: [f'h.push({g}{F[k]});' for g, has in sums for k in range(has)] + [f'h.push(l{f});' for f in F]
    def call(): return r.choice([f'a[1] = c{ty}(a[2]);', f'a[5] = d{ty}(2, a[{r.randrange(8)}]);', f'h.push(d{ty}(3, {lane(r.choice(sums)[0] + "#", 0)}));', f'h.push(d{ty}(1, t));'])
    def mixed():
        g, has = r.choice(sums)
        e = f'({g}x + {g}y)' if has < 4 or r.random() < .3 else f'(({g}x + {g}y) {r.choice("+*-")} ({g}z + {g}w))'
        if r.random() < .3: e = f'({g}y - {g}x)'
        return f'h.push({e});'
    def loop(v):
        kind = r.random()
        ways = ['continue;', 'break;', 'continue;']
        if r.random() < .15: ways.append(f'return {r.choice(sums)[0]}x;')
        if r.random() < .4: ways += [f'{{ {call()} break; }}', f'{{ {call()} break; }}']
        b = [l.replace('j', v) if v != 'j' else l for l in block(2, [], ways)]
        if kind < .5: return [f'for ({v}, o) in all.iter().enumerate() {{'] + b + ['}']
        if kind < .8: return [f'for {v} in 0..k {{ let o = &all[{v} % all.len()];'] + b + ['}']
        return [f'let mut m{v} = 0usize; loop {{ if m{v} >= k {{ break; }} let {v} = m{v}; m{v} += 1; let o = &all[{v} % all.len()];'] + b + ['}']
    body = []
    outer = r.random() < .6
    inside = outer and r.random() < .5
    body += [] if inside else decl
    if outer: body.append('for i in 0..3usize { let s = &all[i + 1];')
    else: body.append('let i = 2usize; let s = &all[1];')
    if inside: body += decl
    for _ in range(r.choice([1, 1, 2])):
        body += loop('j')
        if r.random() < .5: body += use()
        elif r.random() < .5:
            if r.random() < .7: body.append(call())
            if r.random() < .6: body.append(mixed())
            if r.random() < .3: body += ['for j in 0..k {', call(), mixed() if r.random() < .5 else f'h.push({r.choice(sums)[0]}y);', '}']
    if inside: body += use()
    if outer: body.append('}')
    if not inside: body += use()
    fl = lambda: f'{r.uniform(-3, 3):.3f}'
    fields = [g + f for g in 'pv' for f in F]
    return f'''
#[derive(Clone, Copy)] struct S{n} {{ {", ".join(f + ": " + ty for f in fields)}, m: {ty} }}
#[inline(never)] fn work{n}(all: &[S{n}], a: &mut [{ty}; 8], t: {ty}, k: usize, h: &mut Vec<{ty}>) -> {ty} {{
    #[allow(unused)] fn f(x: {ty}) -> {ty} {{ x.floor() * 0.5 }}
    {chr(10).join("    " + l for l in body).strip()}
    t
}}
fn run{n}() {{
    let all: Vec<S{n}> = (0..{r.choice([4, 7, 9])}).map(|i| {{ let i = i as {ty}; S{n} {{ {", ".join(f"{f}: i * {fl()} + {fl()}" for f in fields)}, m: i * 0.25 + 1.0 }} }}).collect();
    let mut a: [{ty}; 8] = [{", ".join(fl() for _ in range(8))}];
    for k in [0usize, 1, 6, 13] {{
        let mut h: Vec<{ty}> = Vec::new();
        let u = work{n}(&all, &mut a, 0.1 + k as {ty}, k, &mut h);
        b{ty}(u); for x in &h {{ b{ty}(*x); }} for x in a {{ b{ty}(x); }}
        println!();
    }}
}}'''
def program(seed):
    r = random.Random(seed)
    return '\n'.join(['#[inline(never)] fn cf64(x: f64) -> f64 { println!("call"); x * 0.5 }', '#[inline(never)] fn cf32(x: f32) -> f32 { println!("call"); x * 0.5 }', *(f'#[inline(never)] fn d{t}(n: usize, x: {t}) -> {t} {{ if n == 0 {{ x }} else {{ x * 0.5 + d{t}(n - 1, x + 1.0) }} }}' for t in ('f64', 'f32')), 'fn bf64(x: f64) { if x.is_nan() { print!("nan "); } else { print!("{:x} ", x.to_bits()); } }',
        'fn bf32(x: f32) { if x.is_nan() { print!("nan "); } else { print!("{:x} ", x.to_bits()); } }'] + [function(r, i) for i in range(N)]
        + ['fn main() {'] + [f'    println!("{i}"); run{i}();' for i in range(N)] + ['}'])
N = 25
def one(seed):
    with tempfile.TemporaryDirectory() as d:
        src = f'{d}/p.rs'
        open(src, 'w').write(program(seed))
        a = subprocess.run(['rustc', '--edition', '2024', '-O', '-Awarnings', src, '-o', f'{d}/r'], capture_output=True, text=True)
        if a.returncode: return seed, 'rustc refuses: ' + a.stderr[:900]
        want = subprocess.run([f'{d}/r'], capture_output=True, text=True)
        for mode in (['--release'], []):
            b = subprocess.run([PON, 'build', '--no-daemon', *mode, src, '-o', f'{d}/p'], capture_output=True, text=True)
            if b.returncode: return seed, f'pon {mode} refuses: ' + b.stderr[:900]
            got = subprocess.run([f'{d}/p'], capture_output=True, text=True)
            if (got.returncode, got.stdout) != (want.returncode, want.stdout):
                w, g = want.stdout.split('\n'), got.stdout.split('\n')
                at = next((i for i, (x, y) in enumerate(zip(w, g)) if x != y), -1)
                f = next((l for l in reversed(w[:at + 1]) if l.isdigit()), '?')
                return seed, f'{mode} DIFFERENT in run{f} (exit {got.returncode}, {want.returncode}):\n{w[at][:300]}\n{g[at][:300]}'
    return seed, ''
if __name__ == '__main__':
    if sys.argv[1] == 'show': print(program(int(sys.argv[2]))); sys.exit()
    PON, FILES, SEED = os.path.abspath(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 1
    with ThreadPoolExecutor(int(os.environ.get('JOBS', os.cpu_count()))) as pool: found = [x for x in pool.map(one, range(SEED, SEED + FILES)) if x[1]]
    for s, m in found[:8]: print('seed', s, m)
    if found:
        seed, m = found[0]
        n = re.search(r'run(\d+) ', m)
        if n: print(re.search(rf'#\[derive[^\n]*struct S{n[1]} .*?(?=\n#\[derive|\nfn main)', program(seed), re.S)[0])
    print(FILES * N, 'functions with sums,', len(found), 'files are wrong')
    sys.exit(bool(found))
