"""dropgen.py SEED COUNT PON [--why]: random functions whose values print when dropped; rustc, Pon debug, --release."""
import random, re, subprocess, sys, os
seed, count, PON = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
R = random.Random(seed); T = os.environ['TMPDIR']; LIM = os.environ['S'] + '/limit'
PRE = '''struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } impl D { fn r(&self) -> i32 { self.0 } }
struct S { a: D, b: [D; 2] } struct P(D, D); struct W { p: P, n: i32, t: [D; 3] } struct Y { a: [D; 2], b: D, c: (D, [D; 2]) } struct V2 { y: Y, z: P } enum E { A(D), B([D; 3], D), F { x: D, y: P }, N }
struct L(D, [D; 2]); impl Drop for L { fn drop(&mut self) { print!("L "); } }
fn d(n: i32) -> D { D(n) } fn id<T>(x: T) -> T { x } fn eat<T>(_x: T) {} fn two<T, U>(a: T, _n: i32, _b: U) -> T { a } fn snd<T, U>(_a: T, b: U) -> U { b }
fn opt<T>(c: bool, x: T) -> Option<T> { if c { Some(x) } else { None } } struct K<T>(T); impl<T> K<T> { fn put<U>(self, _u: U) -> T { self.0 } }
'''
ALL = ['Y', 'V2', 'Y', '([D; 3], D)', 'D', 'S', 'P', 'W', 'E', 'L', '[D; 3]', '[D; 2]', '[S; 2]', '[[D; 2]; 2]', '(D, [D; 3])', '(E, D)', 'Option<[D; 2]>', '[E; 2]', 'Box<[D; 3]>', '[P; 2]', 'Option<D>', '([D; 2], [D; 2])', 'Box<D>', '[Option<D>; 3]', '(D, i32)', '[(D, D); 2]', 'Vec<D>']
if '--nobox' in sys.argv: ALL.remove('Box<[D; 3]>')
STRUCT = {'Y': [('a', '[D; 2]'), ('b', 'D'), ('c', '(D, [D; 2])')], 'V2': [('y', 'Y'), ('z', 'P')], 'S': [('a', 'D'), ('b', '[D; 2]')], 'W': [('p', 'P'), ('n', 'i32'), ('t', '[D; 3]')]}
def split(s):
    o, dep, c = [], 0, ''
    for ch in s:
        if ch in '([<': dep += 1
        if ch in ')]>': dep -= 1
        if ch == ',' and dep == 0: o.append(c.strip()); c = ''
        else: c += ch
    if c.strip(): o.append(c.strip())
    return o
def arr(t):
    if t[0] != '[': return None
    i = t.rindex(';'); return t[1:i].strip(), int(t[i + 1:-1])
class F:
    def __init__(s, ret): s.n = 0; s.v = 0; s.ret = ret; s.vars = []; s.loop = 0; s.budget = 26
    def lit(s): s.n += 1; return s.n
    def cond(s): return f'k >> {R.randrange(5)} & 1 == {R.randrange(2)}'
    def lits(s, t):
        if t == 'D': return f'd({s.lit()})'
        if t == 'i32': return str(s.lit())
        if t in STRUCT: return t + ' { ' + ', '.join(f'{f}: {s.ex(u)}' for f, u in STRUCT[t]) + ' }'
        if t == 'P': return f'P({s.ex("D")}, {s.ex("D")})'
        if t == 'L': return f'L({s.ex("D")}, {s.ex("[D; 2]")})'
        if t == 'E':
            c = R.randrange(4)
            if c == 0: return f'E::A({s.ex("D")})'
            if c == 1: return f'E::B({s.ex("[D; 3]")}, {s.ex("D")})'
            if c == 2: return f'E::F {{ y: {s.ex("P")}, x: {s.ex("D")} }}'
            return 'E::N'
        a = arr(t)
        if a: return '[' + ', '.join(s.ex(a[0]) for _ in range(a[1])) + ']'
        if t[0] == '(': return '(' + ', '.join(s.ex(u) for u in split(t[1:-1])) + ')'
        if t.startswith('Option<'): return f'Some({s.ex(t[7:-1])})' if R.random() < .8 else 'None'
        if t.startswith('Box<'): return f'Box::new({s.ex(t[4:-1])})'
        return 'vec![' + ', '.join(s.ex('D') for _ in range(R.randrange(4))) + ']'
    def jump(s):
        c = ['return', 'return']
        if s.ret.startswith('Option'): c.append('None?')
        if s.loop: c += ['break', 'continue']
        j = R.choice(c)
        return 'return ' + s.plain(s.ret) if j == 'return' else j
    def plain(s, t):
        b = s.budget; s.budget = 0; r = s.lits(t); s.budget = b; return r
    def ex(s, t):
        if t == 'i32': return R.choice([f'd({s.lit()}).r()', str(s.lit())])
        s.budget -= 1; x = R.random()
        if s.budget > 0:
            if x < .14: return f'{{ if {s.cond()} {{ {s.jump()} }} {s.ex(t)} }}'
            if x < .22: return f'two({s.ex(t)}, d({s.lit()}).r(), {s.tail(R.choice(ALL))})'
            if x < .26: return f'snd({s.ex(R.choice(ALL))}, {s.ex(t)})'
            if x < .30: return f'id({s.ex(t)})'
            if x < .34:
                n = len(s.vars); a = s.stmts(R.randrange(1, 3)); e = s.ex(t); del s.vars[n:]; return f'{{ {a} {e} }}'
            if x < .38: return f'if {s.cond()} {{ {s.ex(t)} }} else {{ {s.ex(t)} }}'
            if x < .42: return s.match(lambda: s.ex(t))
            if x < .45: return f'K({s.ex(t)}).put({s.tail(R.choice(ALL))})'
            if x < .47 and s.ret.startswith('Option'): return f'opt({s.cond()}, {s.ex(t)})?'
            if x < .49:
                sv, s.loop = s.loop, 0; r = f'loop {{ break {s.ex(t)}; }}'; s.loop = sv; return r
        if x > .45:
            c = [v for v in s.vars if v[1] == t and v[2] == 0]
            if c: v = R.choice(c); v[2] = 1; return v[0]
        if x > .3 and t == 'D':
            c = [v for v in s.vars if v[2] == 0 and v[1] in ('S', 'P', 'W')]
            if c: v = R.choice(c); v[2] = 2; return {'S': f'{v[0]}.a', 'P': f'{v[0]}.{R.randrange(2)}', 'W': f'{v[0]}.p.{R.randrange(2)}'}[v[1]]
        return s.lits(t)
    def tail(s, t):
        if R.random() < .35 and s.budget > 0: return f'{{ if {s.cond()} {{ {s.jump()} }} {s.ex(t)} }}'
        return s.ex(t)
    def new(s, t):
        s.v += 1; m = R.random() < .6; n = f'v{s.v}'; s.vars.append([n, t, 0, m]); return ('mut ' if m else '') + n
    def pat(s, t, depth=0):
        """The pattern, and whether it can fail."""
        x = R.random()
        if t == 'i32' or x < .3 and depth: return '_', 0
        a = arr(t)
        if x > .62 or t in ('D', 'L') or t[:3] in ('Vec', 'Box'): return s.new(t), 0
        if a:
            el, n = a
            if R.random() < .45: ps = [s.pat(el, depth + 1) for _ in range(n)]; return '[' + ', '.join(p for p, _ in ps) + ']', any(f for _, f in ps)
            i = R.randrange(n); j = R.randrange(n - i); l = [s.pat(el, depth + 1) for _ in range(i)]
            rest = s.new(f'[{el}; {n - i - j}]') + ' @ ..' if R.random() < .5 else '..'
            r = [s.pat(el, depth + 1) for _ in range(j)]
            return '[' + ', '.join([p for p, _ in l] + [rest] + [p for p, _ in r]) + ']', any(f for _, f in l + r)
        if t[0] == '(': ps = [s.pat(u, depth + 1) for u in split(t[1:-1])]; return '(' + ', '.join(p for p, _ in ps) + ')', any(f for _, f in ps)
        if t == 'P':
            p = s.pat('D', 1)[0]; return R.choice([f'P({p}, ..)', f'P(.., {p})', f'P({p}, {s.pat("D", 1)[0]})']), 0
        if t in STRUCT:
            fs = [f for f in STRUCT[t] if R.random() < .7]; R.shuffle(fs); ps = [(f, s.pat(u, depth + 1)) for f, u in fs]
            return t + ' { ' + ', '.join([f'{f}: {p[0]}' for f, p in ps] + ['..']) + ' }', any(p[1] for _, p in ps)
        if t == 'E':
            c = R.randrange(4)
            if c == 0: return f'E::A({s.pat("D", 1)[0]})', 1
            if c == 1: return f'E::B({s.pat("[D; 3]", depth + 1)[0]}, {s.pat("D", 1)[0]})', 1
            if c == 2: return f'E::F {{ x: {s.pat("D", 1)[0]}, y: {s.pat("P", depth + 1)[0]} }}', 1
            return f'E::B({s.pat("[D; 3]", depth + 1)[0]}, ..)', 1
        return f'Some({s.pat(t[7:-1], depth + 1)[0]})', 1
    def place(s):
        c = [v for v in s.vars if v[2] == 0 or v[2] == 2 and R.random() < float(os.environ.get('AGAIN', '.3'))]
        return R.choice(c) if c else None
    def match(s, body):
        v = s.place()
        if v and R.random() < .75: t = v[1]; of = v[0]; v[2] = 2
        else: t = R.choice(ALL); of = f'({s.ex(t)})'
        if t.startswith('Box<[') and R.random() < .7: of = '*' + of; t = t[4:-1]
        arms = []; fails = 1
        for _ in range(R.randrange(1, 4)):
            n = len(s.vars); p, f = s.pat(t); g = f' if {s.cond()}' if R.random() < .3 else ''
            arms.append(f'{p}{g} => {body()}'); del s.vars[n:]
            if not f and not g: fails = 0; break
        if fails: arms.append(f'_ => {body()}')
        return f'match {of} {{ {", ".join(arms)} }}'
    def body(s, k):
        n = len(s.vars); b = s.stmts(k); del s.vars[n:]; return '{ ' + b + ' }'
    def stmts(s, k): return ' '.join(s.st() for _ in range(k))
    def st(s):
        s.budget -= 1; x = R.random(); mark = f'print!("m{s.lit()} ");'
        if s.budget <= 0: return mark
        if x < .38:
            v = s.place(); w = None
            if v and R.random() < .6: t = v[1]; of = v[0]; w = v
            else: t = R.choice(ALL); of = f'({s.ex(t)})'
            if t.startswith('Box<[') and R.random() < .7: of = '*' + of; t = t[4:-1]
            n = len(s.vars); p, f = s.pat(t); new = s.vars[n:]; del s.vars[n:]
            if w: w[2] = 1 if re.match(r'(mut )?v\d+$', p) else 2 if 'v' in p else w[2]
            r = f'let {p} = {of} else {{ {s.stmts(R.randrange(2))} {s.jump().replace('None?', 'return None')} }};' if f else f'let {p} = {of};'
            s.vars += new; return r + (' ' + mark if R.random() < .5 else '')
        if x < .45:
            v = s.place()
            if not v: return mark
            v[2] = 1; return f'eat({v[0]});'
        if x < .49: return f'let _ = {s.ex(R.choice(ALL))};'
        if x < .54: return f'two({s.ex(R.choice(ALL))}, d({s.lit()}).r(), {s.tail(R.choice(ALL))});'
        if x < .66:
            c = [v for v in s.vars if v[3]]
            if not c: return mark
            v = R.choice(c)
            if v[1] in ('Y', 'V2', '([D; 3], D)') and R.random() < .75:
                f, u = R.choice({'Y': [('a', '[D; 2]'), ('a', '[D; 2]'), ('b', 'D'), ('c.1', '[D; 2]'), ('c', '(D, [D; 2])')], 'V2': [('y', 'Y'), ('y.a', '[D; 2]'), ('z', 'P'), ('y.c.1', '[D; 2]')], '([D; 3], D)': [('0', '[D; 3]'), ('1', 'D')]}[v[1]]); return f'{v[0]}.{f} = {s.ex(u)};'
            if v[1] in ('S', 'W') and R.random() < .4: return f'{v[0]}.b = {s.ex("[D; 2]")};' if v[1] == 'S' else f'{v[0]}.t = {s.ex("[D; 3]")};'
            e = s.ex(v[1]); v[2] = 0; return f'{v[0]} = {e};'
        if x < .75: return f'if {s.cond()} {s.body(R.randrange(1, 3))}' + (f' else {s.body(R.randrange(1, 3))}' if R.random() < .4 else '')
        if x < .80:
            s.loop += 1; r = f'for _ in 0..{R.randrange(1, 4)} {s.body(R.randrange(1, 4))}'; s.loop -= 1; return r
        if x < .84: return f'if {s.cond()} {{ {s.jump()}; }}'
        if x < .92: return s.match(lambda: s.body(R.randrange(1, 3)))
        if x < .96:
            v = s.place()
            if not v: return mark
            n = len(s.vars); p, f = s.pat(v[1]); v[2] = 2; b = s.stmts(R.randrange(1, 3)); del s.vars[n:]
            return f'if let {p} = {v[0]} {{ {b} }}' + (f' else {s.body(1)}' if R.random() < .4 else '')
        s.v += 1; q = f'c{s.v}'; sv = s.loop, s.ret; s.loop = 0; t = R.choice(ALL); s.ret = R.choice(ALL); n = len(s.vars); p, f = s.pat(t)
        if f: del s.vars[n:]; p = '_'
        r = s.ret; b = s.stmts(R.randrange(1, 3)); e = s.ex(r); del s.vars[n:]; s.loop, s.ret = sv
        return f'let {q} = {R.choice(["move ", ""])}|{p}: {t}| -> {r} {{ {b} {e} }}; if {s.cond()} {{ eat({q}({s.ex(t)})); }}'
def func(i):
    ret = R.choice(ALL); f = F(ret); ps = []
    for j in range(R.randrange(3)):
        t = R.choice(ALL); n = len(f.vars); p, x = f.pat(t)
        if x: del f.vars[n:]; p = f.new(t)
        ps.append((p, t))
    b = f.stmts(R.randrange(2, 7)); f.budget = max(f.budget, 8); e = f.ex(ret); g = F('D'); g.n = 900; g.budget = 0
    head = f'fn f{i}(k: u32' + ''.join(f', {p}: {t}' for p, t in ps) + f') -> {ret} {{ {b} {e} }}\n'
    return head, f'for k in 0..32 {{ print!("f{i} {{k}}: "); {{ let _r = f{i}(k' + ''.join(', ' + g.plain(t) for _, t in ps) + '); print!("= "); } println!(); }\n'
fs = {i: func(i) for i in range(count)}; b = f'{T}/dg{seed}'
def write(keep):
    open(b + '.rs', 'w').write(PRE + ''.join(fs[i][0] for i in keep) + 'fn main() {\n' + ''.join(fs[i][1] for i in keep) + '}\n')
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
    if '--why' in sys.argv: print({v for v in x.values()})
    if not x: print('RUSTC', p.stderr[:600]); sys.exit()
    keep = [i for i in keep if i not in x]
else: sys.exit('no program')
ok = len(keep); refused = {}
for _ in range(12):
    at = write(keep); p = subprocess.run([LIM, '60', PON, 'build', '--no-daemon', b + '.rs', '-o', b + '.d'], capture_output=True, text=True)
    if p.returncode == 0: break
    x = bad(p.stdout + p.stderr, at)
    if not x: print('PON', seed, p.returncode, (p.stdout + p.stderr)[:600]); sys.exit()
    refused.update(x); keep = [i for i in keep if i not in x]
subprocess.run([LIM, '60', PON, 'build', '--no-daemon', '--release', b + '.rs', '-o', b + '.o'], capture_output=True)
if refused: subprocess.run(RC, capture_output=True)
def run(x):
    p = subprocess.run([LIM, '20', x], capture_output=True); o = {}
    for l in p.stdout.decode().split('\n'):
        m = re.match(r'f(\d+) (\d+): (.*)', l)
        if m: o[int(m[1]), int(m[2])] = m[3]
    return p.returncode, o
r = run(b + '.r'); worst = {}; qs = []
for w in 'do':
    q = run(b + '.' + w); qs.append(q)
    if q[0] != r[0]: print(f'EXIT seed {seed} {w}: rustc {r[0]}, Pon {q[0]}, last {list(q[1])[-1:]}')
    for k in r[1]:
        if q[1].get(k) != r[1][k]:
            a, c = r[1][k].split(), (q[1].get(k) or '').split(); kind = 'ORDER' if sorted(a) == sorted(c) else 'NUMBER'
            if worst.get(k[0], ('',))[0] != 'NUMBER': worst[k[0]] = (kind, w, k[1], r[1][k], q[1].get(k))
base = {}
if 'BASE' in os.environ:
    p = subprocess.run([LIM, '60', os.environ['BASE'], 'build', '--no-daemon', b + '.rs', '-o', b + '.b'], capture_output=True, text=True)
    if p.returncode == 0: base = run(b + '.b')[1]; os.remove(b + '.b')
    else: print('  BASE REFUSES', (p.stdout + p.stderr)[:200])
def worse(i): return any(base.get((i, k)) == r[1][i, k] and qq[1].get((i, k)) != r[1][i, k] for qq in qs for k in range(32)) if base else False
print(f'seed {seed}: {count} written, {ok} valid, {len(refused)} refused by Pon, {len(worst)} different')
for i, m in refused.items(): print('  REFUSED', i, m[:170], fs[i][0][:1800])
for i, (kind, w, k, a, c) in sorted(worst.items(), key=lambda z: len(fs[z[0]][0])): print(f'  {kind} {"WORSE THAN BASE " if worse(i) else ""}f{i} {w} k={k}\n    {fs[i][0].strip()}\n    rustc {a}\n    pon   {c}')
for x in ('.r', '.d', '.o'):
    if os.path.exists(b + x): os.remove(b + x)
