"""dense.py SEED COUNT PON BASE [--nofirst]: short functions that split, assign and read parts of the same one or two values."""
import random, re, subprocess, sys, os
from collections import Counter
seed, count, PON, BASE = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3], sys.argv[4]; NOFIRST = '--nofirst' in sys.argv
R = random.Random(seed); T = os.environ['TMPDIR']; LIM = os.environ['S'] + '/limit'
PRE = '''struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn d(n: i32) -> D { D(n) } fn eat<T>(_x: T) {}
struct Y { a: [D; 2], b: D, c: (D, [D; 3]) } struct Z { b: D, y: Y, s: [Y; 2] } enum E { A([D; 3], D), B(D, [D; 2]), N }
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
    def __init__(s): s.n = 0; s.v = 0; s.loop = 0; s.ret = '()'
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
    def leave(s): return R.choice(['return'] + ['break', 'continue'] * (2 * s.loop))
    def mark(s): s.n += 1; return f'print!("m{s.n} ");'
    def st(s, vs, deep=0):
        n, t = R.choice(vs); p, u, first = s.path(n, t); x = R.random(); c = f'k >> {R.randrange(3)} & 1 == {R.randrange(2)}'
        if x < .34:
            q, r = s.pat(u)
            if r: return R.choice([f'if let {q} = {p} {{ {s.mark()} }}', f'let {q} = {p} else {{ {s.leave()} }};', f'match {p} {{ {q} if {c} => {{ {s.mark()} }} {s.pat(u)[0]} => {{ {s.mark()} }} _ => {{ {s.mark()} }} }}'])
            return R.choice([f'let {q} = {p};'] * 3 + [f'match {p} {{ {q} => {{ {s.mark()} }} }}', f'if {c} {{ let {q} = {p}; {s.leave()} }}', f'match {p} {{ {q} if {c} => {{ {s.mark()} }} {s.pat(u)[0]} => {{ {s.mark()} }} }}'.replace('_ =>', '_x =>') if u != 'E' else s.mark()])
        if x < .62:
            if first and NOFIRST: return s.mark()
            return f'{p} = {s.make(u)};'
        if x < .68: return f'eat({p});'
        if x < .73: return s.mark()
        if x < .76: return f'if {c} {{ {s.leave()} }}'
        if deep > 1: return s.mark()
        if x < .90: return f'if {c} {{ {" ".join(s.st(vs, deep + 1) for _ in range(R.randrange(1, 4)))} }}' + (f' else {{ {s.st(vs, deep + 1)} }}' if R.random() < .4 else '')
        if x < .96: s.loop += 1; b = ' '.join(s.st(vs, deep + 1) for _ in range(R.randrange(1, 4))); s.loop -= 1; return f'for _ in 0..{R.randrange(1, 4)} {{ {b} }}'
        s.v += 1; w = f'w{s.v}'; u = R.choice(ROOT); return f'{{ let mut {w}: {u} = {s.make(u)}; {" ".join(s.st(vs + [(w, u)], deep + 1) for _ in range(R.randrange(1, 4)))} }}'
def func(i):
    g = G(); vs = [(f'v{j}', R.choice(ROOT)) for j in range(R.choice([1, 1, 2]))]; g.n = 0
    b = ''.join(f'let mut {n}: {t} = {g.make(t)}; ' for n, t in vs) + ' '.join(g.st(vs) for _ in range(R.randrange(3, 7)))
    return f'fn f{i}(k: u32) {{ {b} {g.mark()} }}\n'
fs = {i: func(i) for i in range(count)}; b = f'{T}/dn{seed}'
def write(keep):
    open(b + '.rs', 'w').write(PRE + ''.join(fs[i] for i in keep) + 'fn main() { for k in 0..8 {\n' + ''.join(f'print!("f{i} {{k}}: "); f{i}(k); println!();\n' for i in keep) + '} }\n')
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
build(PON, '.d'); build(PON, '.o', '--release'); build(BASE, '.b')
if refused: subprocess.run(RC, capture_output=True); build(PON, '.d'); build(PON, '.o', '--release')
def run(x):
    p = subprocess.run([LIM, '20', b + x], capture_output=True); o = {}
    for l in p.stdout.decode('utf8', 'replace').split('\n'):
        m = re.match(r'f(\d+) (\d+): (.*)', l)
        if m: o[int(m[1]), int(m[2])] = m[3]
    return p.returncode, o
r, D, O, B = run('.r')[1], run('.d'), run('.o'), run('.b')[1]; found = []
if D[0] or O[0]: print(f'EXIT seed {seed} {D[0]} {O[0]}')
for i in keep:
    a = ''; ks = [(i, k) for k in range(8)]
    for k in ks:
        for q in (D[1], O[1]):
            if q.get(k) != r[k]:
                kind = 'ORDER' if Counter(r[k].split()) == Counter((q.get(k) or '').split()) else 'NUMBER'
                if a != 'NUMBER' and (kind == 'NUMBER' or not a): a = kind; at = k, q.get(k)
    if a: found.append((a, any(B.get(k) == r[k] and (D[1].get(k) != r[k] or O[1].get(k) != r[k]) for k in ks), i, at))
c = Counter((a, w) for a, w, *_ in found)
print(f'seed {seed}: {count} written, {ok} valid, {len(refused)} refused; NUMBER {c["NUMBER", True] + c["NUMBER", False]}, ORDER right in base {c["ORDER", True]}, ORDER wrong in both {c["ORDER", False]}, base wrong {len({k[0] for k in r if B.get(k) != r[k]})}')
for a, w, i, (k, q) in sorted(found, key=lambda z: len(fs[z[2]])):
    print(f'{a}{" WORSE" if w else ""} {seed}/f{i} k={k[1]}\t{fs[i].strip()[len(PRE.split("fn")[0]) * 0:]}\trustc {r[k]}\tpon   {q}')
for i, m in refused.items(): print(f'REFUSED {i}\t{m[:150]}\t{fs[i].strip()}')
for x in '.r .d .o .b'.split():
    if os.path.exists(b + x): os.remove(b + x)
