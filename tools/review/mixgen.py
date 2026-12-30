"""mixgen.py PON SEED COUNT JOBS: small enums that have lengths, addresses and small numbers at the same bytes, changed through `&mut` in
loops, by halves, while other pointers write. Compared with rustc in both modes. With PON_MIX_DIFF=1 also whether more bits in
`IrFn::mixes` (PON_MIX, a compiler made for this review) change the code."""
import sys, os, random, subprocess as sp, tempfile, collections, hashlib
from concurrent.futures import ThreadPoolExecutor
P = os.path.abspath(sys.argv[1]); seed, count, jobs = map(int, sys.argv[2:5]); D = tempfile.mkdtemp(prefix='mix'); tally = collections.Counter()
W = ['usize'] * 5 + ["&'static str"] * 2 + ["&'static u32", "&'static [u8]"]
N = ['bool'] * 4 + ['u8', 'i8', 'u16', 'i16', 'u32', 'i32', 'u64', 'i64', 'isize', 'f32', 'f64', 'char', 'u128', 'K', '()', '(u32, bool)', '(bool, u8)', '[u16; 2]', '[bool; 3]', 'Option<bool>', 'Option<u32>', 'Option<usize>', "Option<&'static u32>", 'Option<char>', 'Result<u8, bool>']
class G:
    def __init__(s, r): s.r = r; s.en = {}; s.o = ["static T: [u32; 3] = [5, 6, 7];\n#[derive(Debug, Clone, Copy, PartialEq)] enum K { A, B, C }\n#[inline(never)] fn yes(n: usize, k: usize) -> bool { (n * 7 + k * 5 + n / 3) % 4 < 2 }"]
    def val(s, t, v='n'):
        r = s.r
        if t in s.en:
            w = r.randrange(len(s.en[t])); fs = s.en[t][w]
            if t[0] == 'P': return t + ' { ' + ', '.join(f'f{i}: {s.val(f, v)}' for i, f in enumerate(fs)) + ' }'
            return f'{t}::V{w}' + (f'({", ".join(s.val(f, v) for f in fs)})' if fs else '')
        if t == 'bool': return r.choice([f'{v} % {r.randint(2, 4)} == 0', 'true', 'false', f'yes({v}, {r.randint(0, 9)})'])
        if t in ('usize', 'u64', 'i64', 'isize', 'u128', 'u32', 'i32', 'u16', 'i16', 'u8', 'i8'): return r.choice([f'({v} as {t})', f'({v} as {t}).wrapping_mul({r.choice([3, 77, 101])})', '0', f'{t}::MAX', f'{t}::MAX - 63' if t != 'i8' else '1', f'({t}::MAX - 100).wrapping_add({v} as {t})', '1'])
        if t in ('f32', 'f64'): return r.choice([f'({v} as {t})', '0.5', '-0.0', '-3.0'])
        if t == 'char': return r.choice([f"(b'a' + ({v} % 20) as u8) as char", "'\\u{10ffff}'", "'x'"])
        if t == 'K': return r.choice(['K::A', 'K::B', 'K::C'])
        if t == '()': return '()'
        if t == "&'static str": return r.choice(['""', '"abc"', f'&"abcdefgh"[{v} % 8..]'])
        if t == "&'static u32": return f'&T[{v} % 3]'
        if t == "&'static [u8]": return f'&b"wxyz"[..{v} % 5]'
        if t[0] == '(': return '(' + ', '.join(s.val(x, v) for x in t[1:-1].split(', ')) + ')'
        if t[0] == '[': a, b = t[1:-1].split('; '); return '[' + ', '.join(s.val(a, v) for _ in range(int(b))) + ']'
        if t.startswith('Option<'): return r.choice(['None', f'Some({s.val(t[7:-1], v)})', f'Some({s.val(t[7:-1], v)})'])
        if t.startswith('Result<'): a, b = t[7:-1].split(', '); return r.choice([f'Ok({s.val(a, v)})', f'Err({s.val(b, v)})'])
        raise Exception(t)
    def typ(s): r = s.r; return r.choice(list(s.en)) if s.en and r.random() < .4 else r.choice(W) if r.random() < .4 else r.choice(N)
    def declare(s, i):
        r = s.r
        if r.random() < .3: name = f'P{i}'; ws = [[s.typ() for _ in range(r.randint(1, 3))]]; body = f'struct {name} {{ ' + ', '.join(f'f{j}: {f}' for j, f in enumerate(ws[0])) + ' }'
        else: name = f'E{i}'; ws = [[s.typ() for _ in range(r.choice([0, 1, 1, 1, 2, 2]))] for _ in range(r.randint(2, 4))]; body = f'enum {name} {{ ' + ', '.join(f'V{w}' + (f'({", ".join(fs)})' if fs else '') for w, fs in enumerate(ws)) + ' }'
        s.en[name] = ws; s.o.append('#[derive(Debug, Clone, Copy, PartialEq)] ' + body)
    # Statements about `x: &mut t`.
    def change(s, t, x, d):
        r = s.r; whole = f'*{x} = {s.val(t)};'
        if d == 0 or r.random() < .2 or t == '()': return whole
        if t == 'bool': return r.choice([f'*{x} = !*{x};', f'*{x} ^= {s.val("bool")};', f's += *{x} as u64;', whole])
        if t in ('u8', 'i8', 'u16', 'i16', 'u32', 'i32', 'u64', 'i64', 'isize', 'usize', 'u128'): return r.choice([f'*{x} = {x}.wrapping_add(3);', f's = s.wrapping_add(*{x} as u64);', f'*{x} = !*{x};', f'if yes(n, 1) {{ {whole} }}', whole])
        if t in ('f32', 'f64'): return r.choice([f'*{x} += 1.0;', f's += (*{x} as i32) as u64 & 7;', whole])
        if t in s.en and t[0] == 'P': i = r.randrange(len(s.en[t][0])); j = r.randrange(len(s.en[t][0])); return f'{{ let y = &mut {x}.f{i}; {s.change(s.en[t][0][i], "y", d - 1)} }} *q = bump(*q); {{ let y = &mut {x}.f{j}; {s.change(s.en[t][0][j], "y", d - 1)} }}'
        if t in s.en:
            arms = []
            for w, fs in enumerate(s.en[t]):
                body = ''
                for j, f in enumerate(fs):
                    if r.random() < .75: body += s.change(f, f'a{d}{j}', d - 1) + ' '
                if r.random() < .5: body += '*q = bump(*q); '
                if fs and r.random() < .5: c = r.randrange(len(fs)); body += f'let old = *a{d}{c}; '; body += r.choice([whole, f'if yes(n, {r.randint(0, 9)}) {{ {whole} }}', '']); body += ' t.push_str(&format!("{:?},", old)); '
                elif r.random() < .6: body += whole
                arms.append(f'{t}::V{w}' + (f'({", ".join(f"a{d}{j}" for j in range(len(fs)))})' if fs else '') + f' => {{ {body} }}')
            return f'match {x} {{ {" ".join(arms)} }}'
        if t.startswith('Option<'): return r.choice([whole, f'if let Some(y) = {x} {{ {s.change(t[7:-1], "y", d - 1)} }} else {{ {whole} }}', f's += {x}.take().is_some() as u64;', f'let old = {x}.replace({s.val(t[7:-1])}); s += old.is_none() as u64;'])
        return whole
    def text(s):
        r = s.r; s.q = r.choice(['u8', 'u16', 'f64', 'i32'])
        for i in range(r.randint(3, 5)): s.declare(i)
        big = [t for t in s.en if t[0] == 'E']
        if not big: s.en['E9'] = [['usize'], ['bool', 'u32'], ['f32']]; s.o.append('#[derive(Debug, Clone, Copy, PartialEq)] enum E9 { V0(usize), V1(bool, u32), V2(f32) }'); big = ['E9']
        calls = ''
        for i in range(6):
            t = r.choice(big[-2:]); u = r.choice([t, f'Option<{t}>']); val = lambda: s.val(t) if u == t else r.choice(['None', f'Some({s.val(t)})', f'Some({s.val(t)})'])
            ch = lambda d: s.change(t, 'x', d) if u == t else f'match x {{ Some(x) => {{ {s.change(t, "x", d)} }} None => *x = {val()} }}'
            inl = r.choice(['#[inline(never)] ', '', ''])
            s.o.append(f'{inl}fn c{i}(x: &mut {u}, q: &mut QT, n: usize, t: &mut String) -> u64 {{ let mut s = 0u64; {ch(3)} s }}')
            s.o.append(f'#[inline(never)] fn l{i}(x: &mut {u}, q: &mut QT, m: usize, t: &mut String) -> u64 {{ let mut s = 0u64; for n in 0..m {{ {ch(3)} s = s.wrapping_add(c{i}(x, q, n, t)); {r.choice(["", "*x = " + val() + ";", "let y = *x; *q = bump(*q); if y != *x { s += 1000 }", "let y = std::mem::replace(x, " + val() + "); if yes(n, 2) { *x = y }"])} }} s }}')
            s.o.append(f'#[inline(never)] fn r{i}(n: usize) -> {u} {{ let mut e = if yes(n, 0) {{ {val()} }} else if yes(n, 1) {{ {val()} }} else {{ {val()} }}; if yes(n, 2) {{ e = {val()} }} let mut l = [{val()}, e, {val()}]; if yes(n, 3) {{ l.swap(0, 1) }} l[(n + 1) % 3] = {val()}; l[1] }}')
            calls += f'  let (mut q, mut t) = (0 as QT, String::new()); let mut v: Vec<{u}> = (0..7).map(r{i}).collect(); println!("{i} {{v:?}}"); for (k, x) in v.iter_mut().enumerate() {{ let s = l{i}(x, &mut q, k, &mut t); println!("{{s}} {{x:?}} {{q}}"); }} println!("{{t}} {{:?}}", v.iter().map(|a| v.iter().position(|b| a == b)).collect::<Vec<_>>());\n'
        import re; return re.sub(r'\bs \+= ([^;{}]*);', r's = s.wrapping_add(\1);', '\n'.join(s.o)).replace('s += 1000', 's = s.wrapping_add(1000)') + f'\ntype QT = {s.q}; fn bump(x: QT) -> QT {{ if x > 99 as QT {{ 0 as QT }} else {{ x + 1 as QT }} }}\n' + 'fn main() {\n' + calls + '}\n'
def run(c, env=None, t=60):
    try: p = sp.run(c, capture_output=True, timeout=t, env={**os.environ, **(env or {})}); return p.returncode, p.stdout, p.stderr
    except sp.TimeoutExpired: return 'no end', b'', b''
def one(i):
    f = f'{D}/{seed + i}'; g = G(random.Random(seed + i)); open(f + '.rs', 'w').write(g.text()); out = []
    r = run(['rustc', '--edition', '2024', '-Awarnings', '-Cdebuginfo=0', '-Coverflow-checks=off', f + '.rs', '-o', f + '.r'], t=200)
    if r[0]: tally['rustc refuses'] += 1; return [f'RUSTC {f} {r[2][:300]}'] if tally['rustc refuses'] < 3 else []
    want = run([f + '.r'])[:2]; os.remove(f + '.r'); bad = False
    for mode in ('--release',) if want[0] else ('', '--release'):
        sums = []
        for bits in ('0', str(8126 & ~{'u8': 256, 'u16': 1024, 'f64': 4096, 'i32': 4}[g.q])) if os.environ.get('PON_MIX_DIFF') else ('0',):
            b = run([P, 'build', '--no-daemon', *filter(None, [mode]), f + '.rs', '-o', f + '.p'], {'PON_MIX': bits})
            if b[0]: tally['Pon refuses' if b[0] == 1 and b'internal' not in b[2] else 'CRASH'] += 1; out.append(f'REFUSED {f} {b[2][:200]}'); bad = b[0] != 1 or b'internal' in b[2]; break
            sums.append(hashlib.sha256(open(f + '.p', 'rb').read()).hexdigest()); got = run([f + '.p'])[:2]
            if got != want: bad = True; tally['DIFFERENT'] += 1; a, c = want[1].split(b'\n'), got[1].split(b'\n'); k = next((k for k, (x, y) in enumerate(zip(a, c)) if x != y), 0); out.append(f'DIFFERENT {f}.rs {mode} mix {bits} exit {want[0]} {got[0]} line {k}: {a[k][:200]} | {c[k][:200]}')
            else: tally['same'] += 1
        if len(set(sums)) > 1: tally['other code with more bits ' + mode] += 1; out.append(f'OTHER CODE {f}.rs {mode}'); bad = True
    if os.path.exists(f + '.p'): os.remove(f + '.p')
    if not bad: os.remove(f + '.rs')
    return out
with ThreadPoolExecutor(jobs) as pool:
    for o in pool.map(one, range(count)):
        for l in o: print(l, flush=True)
print(dict(tally), D); sys.exit(any(k in tally for k in ('DIFFERENT', 'CRASH')))
