"""none.py SEED COUNT PON: which patterns cover types that can have no value; rustc and Pon must refuse the same functions."""
import random, re, subprocess, sys, os
seed, count, PON = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
R = random.Random(seed); T = os.environ['TMPDIR']; b = f'{T}/no{seed}'; LIM = os.environ['LIMIT']
PRE = '''use std::convert::Infallible;
enum E { V, W(Infallible) } enum E2 { A(u8), B(Infallible, u8), C { x: bool, y: Infallible } } enum E3 { A(E), B(E2) } enum EB { L, M(Box<Infallible>) } enum ER { L, M(&'static Infallible) }
struct S(Infallible, u8); struct SB { a: bool, b: u8 } struct G<T>(T); enum H<T> { P(T), Q(u8) } enum RE { N, C(Infallible, Box<RE>) } enum RV { N, C(Box<RV>) }
mod m { use std::convert::Infallible; pub struct Priv { x: Infallible, pub y: u8 } pub struct Open { pub x: Infallible } pub struct Half(pub u8, Infallible); pub enum PE { A, B(Priv), C(Open) } }
mod q { use std::convert::Infallible; pub struct Sup { x: Infallible } pub struct Cra(pub(crate) Infallible); pub struct Gen<T> { t: T, pub n: u8 } pub struct Two(pub u8, Infallible, pub Infallible); pub mod r { use std::convert::Infallible; pub struct Deep { x: Infallible } pub enum DE { A(u8), B(Deep), C(super::Sup) } } }
type Fp = fn(u8) -> Infallible; type Al = Result<bool, Infallible>; type Am<T> = Result<T, (u8, Infallible)>; struct Hold<T> { f: T, n: u8 }
'''
WAYS = {'bool': [('true', None), ('false', None)], 'E': [('E::V', None), ('E::W', ['Infallible'])], 'E2': [('E2::A', ['u8']), ('E2::B', ['Infallible', 'u8']), ('E2::C', {'x': 'bool', 'y': 'Infallible'})], 'E3': [('E3::A', ['E']), ('E3::B', ['E2'])],
        'EB': [('EB::L', None), ('EB::M', ['Box<Infallible>'])], 'ER': [('ER::L', None), ('ER::M', ["&'static Infallible"])], 'S': [('S', ['Infallible', 'u8'])], 'SB': [('SB', {'a': 'bool', 'b': 'u8'})], 'RE': [('RE::N', None), ('RE::C', ['Infallible', 'Box<RE>'])], 'RV': [('RV::N', None), ('RV::C', ['Box<RV>'])],
        'm::PE': [('m::PE::A', None), ('m::PE::B', ['m::Priv']), ('m::PE::C', ['m::Open'])], 'm::Open': [('m::Open', {'x': 'Infallible'})], 'q::r::DE': [('q::r::DE::A', ['u8']), ('q::r::DE::B', ['q::r::Deep']), ('q::r::DE::C', ['q::Sup'])], 'q::Sup': [('q::Sup', {'x': 'Infallible'})], 'Al': [('Ok', ['bool']), ('Err', ['Infallible'])], 'Am<bool>': [('Ok', ['bool']), ('Err', ['(u8, Infallible)'])], 'std::ops::ControlFlow<Infallible, bool>': [('std::ops::ControlFlow::Break', ['Infallible']), ('std::ops::ControlFlow::Continue', ['bool'])]}
def split(s):
    o, dep, c = [], 0, ''
    for ch in s:
        dep += (ch in '([<') - (ch in ')]>')
        if ch == ',' and dep == 0: o.append(c.strip()); c = ''
        else: c += ch
    return o + [c.strip()] if c.strip() else o
def ways(t):
    if t in WAYS: return WAYS[t]
    if t.startswith('Option<'): return [('None', None), ('Some', [t[7:-1]])]
    if t.startswith('Result<'): a, e = split(t[7:-1]); return [('Ok', [a]), ('Err', [e])]
    if t.startswith('G<'): return [('G', [t[2:-1]])]
    if t.startswith('H<'): return [('H::P', [t[2:-1]]), ('H::Q', ['u8'])]
    if t[0] == '(': return [('', split(t[1:-1]))]
    return None
LEAF = ['q::Sup', 'q::Cra', 'q::Gen<Infallible>', 'q::Gen<Infallible>', 'q::Two', 'q::r::Deep', 'q::r::DE', 'Al', 'Am<bool>', '(&\'static Infallible, u8)', '[Infallible; 0]', 'std::num::Wrapping<Infallible>', 'std::ops::Range<Infallible>', 'std::ops::ControlFlow<Infallible, bool>', 'std::cmp::Reverse<Infallible>'] + ['Infallible'] * 6 + ['u8', 'bool', 'bool', 'E', 'E', 'E2', 'E3', 'EB', 'ER', 'S', 'SB', 'RE', 'RV', 'm::Priv', 'm::Open', 'm::Half', 'm::PE', 'String', 'std::rc::Rc<Infallible>', 'std::cell::Cell<bool>', 'Fp', 'std::marker::PhantomData<Infallible>']
def ty(d=0):
    x = R.random()
    if d > 2 or x < .30 + .12 * d: return R.choice(LEAF)
    n = lambda: ty(d + 1)
    return R.choice([lambda: f'Result<{n()}, {n()}>'] * 4 + [lambda: f'Option<{n()}>'] * 3 + [lambda: f'({n()}, {n()})'] * 3 + [lambda: f'[{n()}; {R.randrange(4)}]', lambda: f'[{n()}; 1]', lambda: f'G<{n()}>', lambda: f'H<{n()}>', lambda: f'H<{n()}>', lambda: f'&\'static {n()}', lambda: f'Box<{n()}>', lambda: f'Vec<{n()}>', lambda: f'&\'static [{n()}]'])()
def pat(t, d=0, wide=.35):
    if R.random() < (wide if d else .04) or d > 5: return '_'
    if t.startswith("&'static ") and t[9] != '[': return R.choice(['&', '&', '']) + pat(t[9:], d + 1, wide)
    sl = t.startswith("&'static [") and t.endswith(']') and split(t[10:-1])
    if t[0] == '[' or sl and t[9] == '[':
        if t[0] == '[': i = t.rindex(';'); e, n = t[1:i], int(t[i + 1:-1])
        else:
            if ';' in t and re.search(r'; \d\]$', t): return '_'
            e, n = t[10:-1], R.randrange(3)
        q = [pat(e, d + 1, wide) for _ in range(n)]
        if R.random() < .4: q[R.randrange(n + 1):n] = ['..']
        return '[' + ', '.join(q) + ']'
    w = ways(t)
    if not w: return '_'
    if R.random() < .1 and len(w) > 1 and all('_' not in x[0] for x in w): return '(' + ' | '.join(way(x, d, wide) for x in R.sample(w, 2)) + ')'
    return way(R.choice(w[:2] if R.random() < .5 else w), d, wide)
def way(w, d, wide):
    n, f = w
    if f is None: return n
    if isinstance(f, dict): l = [f'{k}: {pat(u, d + 1, wide)}' for k, u in f.items() if R.random() < .8]; return f'{n} {{ {", ".join(l + [".."])} }}'
    if len(f) > 1 and R.random() < .2: return f'{n}({pat(f[0], d + 1, wide)}, ..)'
    return f'{n}({", ".join(pat(u, d + 1, wide) for u in f)}{"," if not n and len(f) == 1 else ""})'
def func(i):
    t = ty();
    while t in ('u8', 'bool', 'String', 'Infallible') and R.random() < .9: t = ty()
    c = R.randrange(15); f = f'fn f{i}'; wide = R.choice([.2, .4, .6]); p = lambda: pat(t, 0, wide)
    arms = lambda: ' '.join(f'{p()} => {{}}' for _ in range(R.randrange(4) if R.random() < .85 else 0))
    if c == 0: return f'{f}(v: {t}) {{ let {p()} = v; }}'
    if c == 1: return f'{f}({p()}: {t}) {{ }}'
    if c == 2: return f'{f}(v: Vec<{t}>) {{ for {p()} in v {{ }} }}'
    if c == 3: return f'{f}(v: {t}) {{ let c = |{p()}: {t}| {{ }}; c(v); }}'
    if c == 4: return f'{f}(v: &{t}) {{ let {R.choice(["&", ""])}{p()} = v; }}'
    if c == 5: return f'{f}(v: &{t}) {{ match *v {{ {arms()} }} }}'
    if c == 6: return f'{f}(v: &Hold<{t}>) {{ match v.f {{ {arms()} }} }}'
    if c == 7: return f'{f}(v: Hold<{t}>) {{ match v.f {{ {arms()} }} }}'
    if c == 8: return f'{f}(v: [{t}; 2]) {{ match v[0] {{ {arms()} }} }}'
    if c == 9: return f'{f}(v: Vec<{t}>) {{ match v[0] {{ {arms()} }} }}'
    if c == 10: return f'{f}(v: Box<{t}>) {{ match *v {{ {arms()} }} }}'
    if c == 11: return f'{f}(v: {t}, w: bool) {{ match (v, w) {{ ({p()}, true) => {{}} ({p()}, _) => {{}} ({p()}, false) => {{}} }} }}'
    if c == 12: return f'{f}(v: &{t}) {{ match v {{ {arms()} }} }}'
    return f'{f}(v: {t}) {{ match v {{ {arms()} }} }}'
fs = {i: func(i) for i in range(count)}; HOME = {i: R.randrange(4) for i in range(count)}
LINES = PRE.strip().split('\n')
def text(keep):
    """The program, and which function is in which line."""
    out, at = [], {}
    def put(h):
        for i in keep:
            if HOME[i] == h: out.append(fs[i]); at[len(out)] = i
    for l in LINES:
        if l.startswith('mod m {'): out.append(l.rstrip()[:-1].replace('{', '{ use crate::*;', 1)); put(1); out.append('}')
        elif l.startswith('mod q {'):
            l = l.rstrip(); assert l.endswith('} }'); l = l[:-3]; j = l.index('pub mod r {'); out.append(l[:j].replace('{', '{ use crate::*;', 1)); put(2); out.append(l[j:].replace('{', '{ use crate::*;', 1)); put(3); out.append('} }')
        else: out.append(l)
    put(0); out.append('fn main() {}'); return '\n'.join(out) + '\n', at

def refused(cmd, one):
    """Functions with an error; again without them until the rest is accepted."""
    out = {}
    for _ in range(40):
        src, at = text([i for i in fs if i not in out])
        open(f'{b}.rs', 'w').write(src)
        p = subprocess.run(cmd, capture_output=True, text=True); n = len(out)
        if p.returncode == 0: return out
        cur = ''
        for l in (p.stdout + p.stderr).split('\n'):
            if l.startswith('error'): cur = l
            m = re.match(r'\s*--> .*?:(\d+):', l)
            if m and int(m[1]) in at and cur: out.setdefault(at[int(m[1])], cur); cur = ''
        if len(out) == n: print(one, p.returncode, (p.stdout + p.stderr)[:1500]); sys.exit(1)
    print(one, 'not finished'); return out
r = refused(['rustc', '--edition', '2024', '-Awarnings', '--emit=metadata', '-o', b + '.rmeta', b + '.rs'], 'RUSTC'); q = refused([LIM, '60', PON, 'check', '--no-daemon', b + '.rs'], 'PON')
A = [i for i in r if i not in q and 'E0004' in r[i] + 'E0004' * ('E0005' in r[i])]; O = [i for i in r if i not in q and i not in A]; B = [i for i in q if i not in r]; U = [i for i in B if 'unsupported' in q[i]]
print(f'seed {seed}: {count} functions, rustc refuses {len(r)}, Pon {len(q)}; WRONG ACCEPT {len(A)}, other {len(O)}, WRONG REFUSE {len(B) - len(U)}, unsupported {len(U)}')
for n, l, w in (('ACCEPT', A, r), ('OTHER', O, r), ('REFUSE', [i for i in B if i not in U], q)):
    for i in sorted(l, key=lambda i: len(fs[i]))[:14]: print(f'  {n} in {["root", "m", "q", "q::r"][HOME[i]]}: {fs[i]}\n      {w[i][:200]}')
print('  unsupported:', sorted({q[i][:110] for i in U})[:6])
