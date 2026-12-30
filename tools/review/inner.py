"""inner.py PON SEED COUNT JOBS: parts of mixed enums reached without naming the enum: `&mut` parts from helpers, arrays, slices, closures, generic functions."""
import sys, os, random, subprocess as sp, tempfile, collections
from concurrent.futures import ThreadPoolExecutor
P = os.path.abspath(sys.argv[1]); seed, count, jobs = map(int, sys.argv[2:5]); D = tempfile.mkdtemp(prefix='inner'); tally = collections.Counter()
W = {'usize': ('n', '*w = w.wrapping_mul(3) ^ 256', '*w'), "&'static str": ('["ab", "cde", ""][n % 3]', '*w = &w[w.len() / 2..]', 'w.len()'), '(usize, u8)': ('(n, n as u8)', 'w.0 = w.0.wrapping_add(w.1 as usize); w.1 ^= 1', 'w.0'), '[usize; 2]': ('[n, !n]', 'w.swap(0, 1)', 'w[0]')}
S = {'bool': ('n % 2 == 0', '*s = !*s', '*s as usize'), 'u8': ('n as u8', '*s = s.wrapping_add(129)', '*s as usize'), 'f64': ('n as f64 * 0.5', '*s = -*s', '(*s > 0.0) as usize'), 'i64': ('n as i64 - 9', '*s = s.wrapping_sub(256)', '*s as usize'), '(u32, bool)': ('(n as u32, n % 3 == 0)', 's.1 = !s.1; s.0 ^= 255', 's.0 as usize + s.1 as usize'), '[bool; 9]': ('[n % 2 == 0; 9]', 's[8] = !s[0]; s.swap(0, 8)', 's.iter().filter(|b| **b).count()'), '(bool, bool)': ('(n % 2 == 0, true)', '*s = (s.1, !s.0)', 's.0 as usize'), 'char': ("(b'a' + (n % 26) as u8) as char", "*s = if *s == 'b' { 'x' } else { 'b' }", '*s as usize'), 'Option<bool>': ('if n % 3 == 0 { None } else { Some(n % 2 == 0) }', '*s = s.map(|b| !b)', '(*s == Some(true)) as usize')}
def text(r):
    w, s, s2 = r.choice(list(W)), r.choice(list(S)), r.choice(list(S)); (wm, wc, wu), (sm, sc, su), (tm, tc, tu) = W[w], S[s], S[s2]
    ref = lambda c, a: c.replace(a, a)
    inl = lambda: r.choice(['#[inline(never)] ', '', '', '#[inline] '])
    decl = r.choice([f'enum E {{ A({w}), B({s}), C({s2}) }}', f'enum E {{ B({s}), A({w}), C({s2}), N }}', f'enum E {{ A({w}), B(In), N }} #[derive(Debug, Clone, Copy, PartialEq)] enum In {{ P({s}), Q({s2}) }}'])
    nested = 'enum In' in decl; B = lambda x: f'E::B(In::P({x}))' if nested else f'E::B({x})'; C = lambda x: f'E::B(In::Q({x}))' if nested else f'E::C({x})'
    steps = [f'if let Some(w) = word(e) {{ {wc}; }}', f'if let Some(s) = small(e) {{ {sc}; }}', f'if let Some(s) = other(e) {{ {tc}; }}', '*e = make(k);', 'k = k.wrapping_mul(31).wrapping_add(size(e));', 'let o = *e; put(e, make(k)); k ^= size(&o);', 'let o = std::mem::replace(e, make(k + 1)); k = k.wrapping_add(size(&o));', '*q = q.wrapping_add(k); k ^= *q;', 'if yes(k) { *e = old; }', 'twist(small(e), k);', 'let c = |e: &mut E| { *e = make(k ^ 3); size(e) }; k ^= { let mut c = c; c(e) };']
    body = lambda n: ' '.join(r.choice(steps) for _ in range(n))
    return f'''#[derive(Debug, Clone, Copy, PartialEq)] {decl}
{inl()}fn word(e: &mut E) -> Option<&mut {w}> {{ if let E::A(w) = e {{ Some(w) }} else {{ None }} }}
{inl()}fn small(e: &mut E) -> Option<&mut {s}> {{ if let {B('s')} = e {{ Some(s) }} else {{ None }} }}
{inl()}fn other(e: &mut E) -> Option<&mut {s2}> {{ if let {C('s')} = e {{ Some(s) }} else {{ None }} }}
{inl()}fn twist(s: Option<&mut {s}>, n: usize) {{ if let Some(s) = s {{ {sc}; if n % 2 == 0 {{ *s = {sm}; }} }} }}
{inl()}fn make(n: usize) -> E {{ match n % 3 {{ 0 => E::A({wm}), 1 => {B(sm)}, _ => {C(tm)} }} }}
{inl()}fn put<T: Copy>(p: &mut T, x: T) {{ *p = x }}
{inl()}fn size(e: &E) -> usize {{ match e {{ E::A(w) => {wu}, {B('s')} => {su}, {C('s')} => {tu}, {'_ => 1' if 'N }' in decl or 'C(' not in decl else ''} }} }}
#[inline(never)] fn yes(n: usize) -> bool {{ n % 5 < 2 }}
{inl()}fn one(e: &mut E, q: &mut {r.choice(['usize', 'usize'])}, mut k: usize) -> usize {{ let old = *e; let _ = old; {body(5)} k }}
#[inline(never)] fn many(v: &mut [E], q: &mut usize, mut k: usize) -> usize {{ for i in 0..v.len() {{ let old = v[(i + k) % v.len()]; let e = &mut v[i]; {body(3)} }} for e in v.iter_mut() {{ let old = *e; {body(2)} }} k }}
#[inline(never)] fn list(q: &mut usize, mut k: usize) -> usize {{ let mut a = [make(k); 3]; for i in 0..6 {{ let old = a[(i + 1) % 3]; let e = &mut a[i % 3]; {body(3)} }} println!("{{a:?}}"); k }}
fn main() {{ let mut q = 5; for k in 0..9 {{ let mut e = make(k); let r = one(&mut e, &mut q, k); println!("{{r}} {{e:?}} {{q}}"); let mut v = [make(k), make(k + 1), make(k + 2), make(k + 5)]; let r = many(&mut v, &mut q, k); println!("{{r}} {{v:?}}"); println!("{{}}", list(&mut q, k)); }} }}
'''.replace(', }', ' }')
def run(c, t=120):
    try: p = sp.run(c, capture_output=True, timeout=t); return p.returncode, p.stdout, p.stderr
    except sp.TimeoutExpired: return 'no end', b'', b''
def one(i):
    f = f'{D}/{seed + i}'; open(f + '.rs', 'w').write(text(random.Random(seed + i))); a = run(['rustc', '--edition', '2024', '-Awarnings', '-Coverflow-checks=off', f + '.rs', '-o', f + '.r']); out = []
    if a[0]: tally['rustc refuses'] += 1; return [f'RUSTC {f} {a[2][:400]}'] if tally['rustc refuses'] < 3 else []
    want = run([f + '.r'])[:2]
    for m in ('', '--release'):
        if want[0] and not m: continue
        b = run([P, 'build', '--no-daemon', *filter(None, [m]), f + '.rs', '-o', f + '.p'])
        if b[0]: k = 'refused' if b[0] == 1 else 'CRASH'; tally[k] += 1; out += [f'{k} {f} {b[2][:200]}'] if tally[k] < 4 else []; continue
        g = run([f + '.p'])[:2]
        # Debug builds of Pon check for overflow; such programs say nothing.
        if m == '' and g[0] == 101 and b'overflow' in run([f + '.p'])[2]: tally['overflow'] += 1; continue
        k = 'same' if g == want else 'DIFFERENT'; tally[k] += 1
        if k != 'same': out.append(f'DIFFERENT {f}.rs {m} {want[1][:200]} | {g[1][:200]}')
    return out
with ThreadPoolExecutor(jobs) as x:
    for o in x.map(one, range(count)):
        for l in o: print(l, flush=True)
print(dict(tally), D); sys.exit(any(k in tally for k in ('DIFFERENT', 'CRASH')))
