"""dense.py SEED COUNT PON BASE [--nofirst]: short functions that split, assign and read parts of the same one or two values."""
import random, re, subprocess, sys, os
from collections import Counter
seed, count, PON, BASE = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3], sys.argv[4]; NOFIRST = '--nofirst' in sys.argv
R = random.Random(seed); T = os.environ['TMPDIR']; LIM = os.environ['S'] + '/limit'
PRE = '''use std::sync::atomic::{AtomicI32, Ordering}; static BOOM: AtomicI32 = AtomicI32::new(-1); fn boom(n: i32) { if BOOM.load(Ordering::Relaxed) == n { BOOM.store(-1, Ordering::Relaxed); panic!("boom") } } fn mk(n: i32) { print!("m{n} "); boom(n); }
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); boom(self.0); } } fn d(n: i32) -> D { D(n) } fn eat<T>(_x: T) {}
struct Y { a: [D; 2], b: D, c: (D, [D; 3]) } struct Z { b: D, y: Y, s: [Y; 2] } enum E { A([D; 3], D), B(D, [D; 2]), N } fn say(n: i32, b: bool) -> bool { print!("g{n} "); boom(n); b } fn two<A, B>(a: A, _b: B, _c: D) -> A { a } fn o(b: bool) -> Option<D> { if b { Some(D(99)) } else { None } }
'''
F = {'Y': [('a', '[D; 2]'), ('b', 'D'), ('c', '(D, [D; 3])')], 'Z': [('b', 'D'), ('y', 'Y'), ('s', '[Y; 2]')]}
ROOT = ['Y', 'Y', 'Z', '([D; 3], D)', '(D, [D; 3])', '[D; 3]', '[D; 3]', '[[D; 2]; 2]', '[Y; 2]', '[(D, D); 3]', 'E', '[E; 2]', 'Option<[D; 3]>', '[Option<D>; 3]', '([D; 2], [D; 2])']
def tup(t):
    o, dep, c = [], 0, ''
    for ch in t[1:-1]:
        dep += (ch in '([<') - (ch in ')]>')
        if ch == ',' and dep == 0: o.append(c.strip()); c = ''
        else: c += ch
    return o + [c.strip()]
def arr(t): i = t.rindex(';'); return t[1:i].strip(), int(t[i + 1:-1])
class G:
    def __init__(s): s.n = 0; s.v = 0; s.loop = 0; s.labels = []; s.blocks = []; s.clo = 0; s.ret = '()'
    def d(s): s.n += 1; return f'd({s.n})'
    def make(s, t):
        if t == 'D': return s.d()
        if t in F: return t + ' { ' + ', '.join(f'{f}: {s.make(u)}' for f, u in F[t]) + ' }'
        if t == 'E': return R.choice([f'E::A({s.make("[D; 3]")}, {s.d()})', f'E::B({s.d()}, {s.make("[D; 2]")})', 'E::N'])
        if t[0] == '(': return '(' + ', '.join(map(s.make, tup(t))) + ')'
        if t[0] == '[': e, n = arr(t); return '[' + ', '.join(s.make(e) for _ in range(n)) + ']'
        return f'Some({s.make(t[7:-1])})' if R.random() < .85 else 'None'
    def path(s, p, t, first=1):
        """A part of the variable: path, type, whether it stands at its beginning without being it."""
        inner = 0
        while R.random() < .55:
            if t in F: i = R.randrange(3); f, u = F[t][i]
            elif t[0] == '(': us = tup(t); i = R.randrange(len(us)); f, u = i, us[i]
            else: break
            p, t, first, inner = f'{p}.{f}', u, first and i == 0, 1
        return p, t, first and inner
    def pat(s, t, depth=0):
        x = R.random()
        if depth and x < .45: return '_', 0
        if t == 'D' or x > .85:
            s.v += 1; return f'x{s.v}', 0
        if t in F: f, u = R.choice(F[t]); p, r = s.pat(u, depth + 1); return f'{t} {{ {f}: {p}, .. }}', r
        if t == 'E': i = R.randrange(2); p, q = [s.pat(u, depth + 1)[0] for u in (('[D; 3]', 'D') if i == 0 else ('D', '[D; 2]'))]; return f'E::{"AB"[i]}({p}, {q})', 1
        if t[0] == '(': ps = [s.pat(u, depth + 1) for u in tup(t)]; return '(' + ', '.join(p for p, _ in ps) + ')', any(r for _, r in ps)
        if t[0] == '[':
            e, n = arr(t); k = R.randrange(4)
            if k == 0: p, r = s.pat(e, depth + 1); return R.choice([f'[{p}, ..]', f'[.., {p}]']), r
            if k == 1 and n > 1: s.v += 1; p, r = s.pat(e, depth + 1); return R.choice([f'[{p}, x{s.v} @ ..]', f'[x{s.v} @ .., {p}]']), r
            ps = [s.pat(e, depth + 1) for _ in range(n)]; return '[' + ', '.join(p for p, _ in ps) + ']', any(r for _, r in ps)
        return f'Some({s.pat(t[7:-1], depth + 1)[0]})', 1
    def leave(s):
        c = ['return None', 'None?'] if not s.clo else ['return']
        if s.loop: c += ['break', 'continue'] * 2
        for l in s.labels: c += [f"break {l}", f"continue {l}"]
        for l in s.blocks: c += [f"break {l}"] * 2
        return R.choice(c)
    def guard(s, c): s.n += 1; return R.choice([c, f'say({s.n}, {c})', f'{{ let g = {s.d()}; g.0 > 0 && {c} }}'])
    def mark(s): s.n += 1; return f'mk({s.n});'
    def st(s, vs, deep=0):
        n, t = R.choice(vs); p, u, first = s.path(n, t); x = R.random(); c = f'k >> {R.randrange(3)} & 1 == {R.randrange(2)}'
        if x < .34:
            q, r = s.pat(u)
            if r: return R.choice([f'if let {q} = {p} {{ {s.mark()} }}', f'let {q} = {p} else {{ {s.leave()} }};', f'match {p} {{ {q} if {s.guard(c)} => {{ {s.mark()} }} {s.pat(u)[0]} => {{ {s.mark()} }} _ => {{ {s.mark()} }} }}'])
            return R.choice([f'let {q} = {p};'] * 3 + [f'match {p} {{ {q} => {{ {s.mark()} }} }}', f'if {c} {{ let {q} = {p}; {s.leave()} }}', f'match {p} {{ {q} if {s.guard(c)} => {{ {s.mark()} }} {s.pat(u)[0]} => {{ {s.mark()} }} }}'.replace('_ =>', '_x =>') if u != 'E' else s.mark()])
        if x < .62:
            if first and NOFIRST: return s.mark()
            return f'{p} = {s.make(u)};'
        if x < .68: return f'eat({p});'
        if x < .73: return s.mark()
        if x < .76: return f'if {c} {{ {s.leave()} }}'
        if R.random() < .5: return s.more(vs, deep, c)
        if deep > 1: return s.mark()
        if x < .90: return f'if {c} {{ {" ".join(s.st(vs, deep + 1) for _ in range(R.randrange(1, 4)))} }}' + (f' else {{ {s.st(vs, deep + 1)} }}' if R.random() < .4 else '')
        if x < .96: s.loop += 1; b = ' '.join(s.st(vs, deep + 1) for _ in range(R.randrange(1, 4))); s.loop -= 1; return f'for _ in 0..{R.randrange(1, 4)} {{ {b} }}'
        s.v += 1; w = f'w{s.v}'; u = R.choice(ROOT); return f'{{ let mut {w}: {u} = {s.make(u)}; {" ".join(s.st(vs + [(w, u)], deep + 1) for _ in range(R.randrange(1, 4)))} }}'
def more(s, vs, deep, c):
    n, t = R.choice(vs); p, u, _ = s.path(n, t); x = R.random(); some = lambda k: ' '.join(s.st(vs, deep + 1) for _ in range(R.randrange(1, k + 1)))
    s.v += 1; w = s.v; bit = f'if {c} {{ {s.leave()}; }} '
    if x < .12: return f'let y{w} = if {c} {{ {some(1)} {s.d()} }} else {{ {some(1)} {bit}{s.d()} }};'
    if x < .22: return f'let y{w} = two({p}, {{ {bit}{s.d()} }}, {s.d()});'
    if x < .28 and not s.clo: return f'let y{w} = two({p}, o({c})?, {s.d()});'
    if x < .34:
        q, r = s.pat(u); return f'let y{w} = match {p} {{ {q} if {s.guard(c)} => {{ {bit}{s.d()} }} _ => {{ {some(1)} {s.d()} }} }};'
    if x < .40: q, r = s.pat(u); return f'if let {q} = {p} && {s.guard(c)} {{ {some(1)} }} else {{ {some(1)} }}'
    if x < .46 and u[0] == '[' or x < .43:
        q, r = s.pat(u)
        if r: return f'let {q} = {p} else {{ {some(1)} {s.leave()}; }};'
        return f'(|| {{ let {q} = {p}; {s.mark()} }})();'
    if x < .52 and deep < 2 and '.' not in p and n.startswith('v') and not s.loop:
        return R.choice([f'let mut {n}: {t} = {n};', f'let mut {n}: {t} = if {c} {{ {n} }} else {{ {some(1)} {s.make(t)} }};', f'let mut {n}: {t} = {{ let z = {n}; {bit}z }};', f'let h{w} = {n}; let mut {n}: {t} = {s.make(t)}; {some(1)} eat(h{w});'])
    if deep > 1: return bit
    if x < .56:
        l = f"'b{w}"; s.blocks.append(l); b = some(3); s.blocks.pop(); return f'{l}: {{ {b} }}'
    if x < .72:
        l = f"'l{w}"; s.labels.append(l); s.loop += 1; b = some(3); s.loop -= 1; s.labels.pop(); return f'{l}: for i{w} in 0..{R.randrange(2, 4)}u32 {{ let k = k >> i{w}; {b} }}'
    if x < .80:
        l = f"'l{w}"; s.labels.append(l); s.loop += 1; b = some(3); s.loop -= 1; s.labels.pop(); return f'let mut i{w} = 0; {l}: while {{ i{w} += 1; i{w} < 3 }} {{ {b} }}'
    if x < .90:
        a = (s.loop, s.labels, s.blocks, s.clo); s.loop, s.labels, s.blocks, s.clo = 0, [], [], 1; u = R.choice(ROOT); b = ' '.join(s.st([(f'z{w}', u)], deep) for _ in range(R.randrange(1, 4))); s.loop, s.labels, s.blocks, s.clo = a
        return f'let c{w} = |mut z{w}: {u}, k: u32| {{ {b} }}; c{w}({s.make(u)}, k); c{w}({s.make(u)}, k >> 1);'
    u = R.choice(ROOT[:-6] + ['[D; 3]']); a = R.randrange(3)
    parts = []
    for j in range(2): q = [(f'w{w}{j}', u)]; parts.append(f'{{ let mut w{w}{j}: {u} = {s.make(u)}; {" ".join(s.st(vs + q, deep + 1) for _ in range(R.randrange(1, 3)))} }}')
    return ' '.join(parts)
G.more = more
def func(i):
    g = G(); vs = [(f'v{j}', R.choice(ROOT)) for j in range(R.choice([1, 1, 2]))]; g.n = 0
    b = ''.join(f'let mut {n}: {t} = {g.make(t)}; ' for n, t in vs) + ' '.join(g.st(vs) for _ in range(R.randrange(3, 7)))
    return f'fn f{i}(k: u32) -> Option<D> {{ {b} {g.mark()} {R.choice(["None", "Some(" + g.d() + ")"])} }}\n'
fs = {i: func(i) for i in range(count)}; b = f'{T}/pa{seed}'
def write(keep):
    open(b + '.rs', 'w').write(PRE + ''.join(fs[i] for i in keep) + 'fn main() { let a: Vec<i32> = std::env::args().skip(1).map(|x| x.parse().unwrap()).collect(); let k = a[1] as u32; BOOM.store(a[2], Ordering::Relaxed); match a[0] {\n' + ''.join(f'{i} => {{ f{i}(k); }}\n' for i in keep) + '_ => {} } println!("end"); }\n')
    return {n + 1 + PRE.count('\n'): i for n, i in enumerate(keep)}
def bad(out, at):
    r = {}; cur = None
    for l in out.split('\n'):
        if l.startswith('error'): cur = l
        m = re.match(r'\s*--> .*?:(\d+):', l)
        if m and cur and int(m[1]) in at: r.setdefault(at[int(m[1])], cur); cur = None
    return r
keep = list(fs); RC = ['rustc', '--edition', '2024', '-Awarnings', b + '.rs', '-o', b + '.r']
for _ in range(6):
    at = write(keep); p = subprocess.run(RC, capture_output=True, text=True)
    if p.returncode == 0: break
    x = bad(p.stderr, at)
    if not x: sys.exit('RUSTC ' + p.stderr[:600])
    keep = [i for i in keep if i not in x]
ok = len(keep); refused = {}
def build(who, out, *a):
    global keep
    for _ in range(12):
        at = write(keep); p = subprocess.run([LIM, '60', who, 'build', '--no-daemon', *a, b + '.rs', '-o', b + out], capture_output=True, text=True)
        if p.returncode == 0: return
        x = bad(p.stdout + p.stderr, at)
        if not x: sys.exit(f'PON {seed} {p.returncode} ' + (p.stdout + p.stderr)[:600])
        refused.update(x); keep = [i for i in keep if i not in x]
build(PON, '.d'); build(PON, '.o', '--release')
if refused: subprocess.run(RC, capture_output=True)
def run(x, i, k, n):
    p = subprocess.run([b + x, str(i), str(k), str(n)], capture_output=True, timeout=20); return p.returncode, p.stdout.decode('utf8', 'replace')
runs = 0; c = Counter(); seen = {}
for i in keep:
    for k in R.sample(range(8), 3):
        a = run('.r', i, k, -1); calm = all(run(x, i, k, -1) == a for x in ('.d', '.o'))
        ns = sorted({int(w.lstrip('mg')) for w in a[1].split() if w.lstrip('mg').isdigit()})
        for n in R.sample(ns, min(6, len(ns))):
            a = run('.r', i, k, n); runs += 1
            w = a[1].split(); j = next((j for j, t in enumerate(w) if t.lstrip('mg') == str(n)), len(w) - 1); a = (101, ' '.join(w[:j + 1]))
            for x in ('.d', '.o'):
                q = run(x, i, k, n); q = (q[0], ' '.join(q[1].split()))
                if q != a:
                    kind = 'EXIT' if q[0] != a[0] else 'NUMBER' if Counter(q[1].split()) != Counter(a[1].split()) else 'ORDER only with panic' if calm else 'ORDER also without'
                    if (kind, i) not in seen: seen[kind, i] = (k, n, x, a, q); c[kind] += 1
print(f'seed {seed}: {count} written, {ok} valid, {len(refused)} refused, {runs} panics; {dict(c)}')
for (kind, i), (k, n, x, a, q) in sorted(seen.items(), key=lambda z: (z[0][0][0] == 'O', len(fs[z[0][1]])))[:12]: print(f'{kind} {seed}/f{i} k={k} boom={n} {x}\t{fs[i].strip()}\trustc {a[0]} {a[1].strip()}\tpon   {q[0]} {q[1].strip()}')
for x in '.r .d .o'.split():
    if os.path.exists(b + x): os.remove(b + x)
