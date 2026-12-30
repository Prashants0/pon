"""Random loops with sums side by side: calls on the ways out, more ways out, loops in loops, sums needed later, across calls; f32 next to f64; integers."""
from runner import main
import os
CALM = bool(os.environ.get("CALM"))
def gen(r):
    fs = []; N = 9
    for f in range(N):
        T = r.choice(['f32', 'f64', 'f64']); U = 'f64' if T == 'f32' else 'f32'
        gs = [r.choice([2, 2, 3, 4, 4]) for _ in range(r.choice([1, 1, 2, 3]))]
        if r.random() < .12: gs = [4, 4, 3, 2, 2][:r.randint(3, 5)]
        S = lambda g, k: f's{g}[{k}]' if arr[g] else f's{g}{k}'
        arr = [r.random() < .2 for _ in gs]; L = [0]
        def term(k, g, d=2):
            c = r.randrange(9)
            if d == 0 or c < 3: return lambda k: x0(k, c2)
            a, b, op = term(k, g, d - 1), term(k, g, d - 1), r.choice('+-*')
            return lambda k: f'({a(k)} {op} {b(k)})'
        def leaf():
            c = r.randrange(9); o = r.randrange(4); iv = r.choice(ivs); q = r.choice('ab'); con = r.choice(['0.5', '-0.0', '3.0', '-1.25'])
            return {0: lambda k: f'{q}[{iv} + {k}]', 1: lambda k: f'{q}[{iv} + {k}]', 2: lambda k: f'{q}[{iv} * 2 % 32 + {k} + {o}]', 3: lambda k: 't', 4: lambda k: con, 5: lambda k: f'{q}[{iv} + {o}]', 6: lambda k: f'p[{iv} % 8].{"xyzw"[k]}', 7: lambda k: f'c[{iv} + {k}]', 8: lambda k: f'({q}[{iv}] - {q}[{iv} + {k} + 1])'}[c]
        def expr(d):
            if d == 0 or r.random() < .35: return leaf()
            a, b, op = expr(d - 1), expr(d - 1), r.choice('+-*')
            return lambda k: f'({a(k)} {op} {b(k)})'
        def update():
            g = r.randrange(len(gs)); e = expr(2); op = r.choice(['+=', '+=', '+=', '-=', '*=']); st = r.choice([0, 0, 0, 0, 1, 2, 3]); ks = list(range(gs[g]))
            if r.random() < .1: ks = ks[:-1]
            if r.random() < .15: r.shuffle(ks)
            if st == 0: return ' '.join(f'{S(g, k)} {op} {e(k)};' for k in ks)
            if st == 1: return ' '.join(f'{S(g, k)} = {e(k)} - {S(g, k)};' for k in ks)
            if st == 2: return ' '.join(f'let e{k} = {e(k)};' for k in ks) + ' ' + ' '.join(f'{S(g, k)} += e{k};' for k in ks)
            return ' '.join(f'{S(g, k)} = ({S(g, k)} + {e(k)}) * t;' for k in ks)
        def test():
            iv = r.choice(ivs)
            return r.choice([f'b[{iv}] > t', f'a[{iv}] < b[{iv} + 1]', f'{iv} % 3 == 1', f'a[{iv}] != a[{iv}]', f'm & (1 << ({iv} % 16)) != 0', f'{iv} == n / 2'] + ([f'{S(0, 0)} > 50.0'] if r.random() < .1 else []))
        def call():
          if CALM: return 'k ^= {0} as i32;'.format(r.choice(ivs))
          return r.choice(['z = z.wrapping_add(say({0}));', 'say(z);', 'println!("way {{}}", {0});', 'c[{0} % 9] = poke(c, {0}) as ' + T + ';', 'z ^= (b[{0}] % 1.75).to_bits() as usize % 7;', 'z = z.wrapping_add((a[{0}] % 3.0) as usize);', 'v.push({0});']).format(r.choice(ivs))
        def leave(inl):
            l = r.choice([''] + inl); return r.choice(['break', 'break', 'continue' if (fine[l] if l else safe[0]) else 'break']) + (' ' + l if l else '') + ';'
        def block(d, inl):
            out = []
            for _ in range(r.randint(1, 3)):
                c = r.randrange(14)
                if c < 6: out.append(update())
                elif c < 8 and d: out.append(f'if {test()} {{ {block(d - 1, inl)} }}' + (f' else {{ {block(d - 1, inl)} }}' if r.random() < .4 else ''))
                elif c == 8: out.append(f'if {test()} {{ {leave(inl)} }}')
                elif c in (9, 10): out.append(f'if {test()} {{ {call()} {update() if r.random() < .3 else ""} {leave(inl)} }}')
                elif c == 11: out.append(r.choice([f'c[{ivs[-1]} + {r.randrange(4)}] = b[{ivs[-1]}];', f'k = k.wrapping_mul(31).wrapping_add({ivs[-1]} as i32);', f'u += b[{ivs[-1]}] as {U} * 0.1;', f'u += a[{ivs[-1]}] as {U}; w += a[{ivs[-1]} + 1] as {U};']))
                elif c == 12 and r.random() < .3: out.append(call())
                elif c == 13 and r.random() < .3: out.append(f'if {test()} {{ return done(&[{all_()}], z, k, u as f64, w as f64); }}')
                else: out.append(update())
            return ' '.join(out)
        all_ = lambda: ', '.join(f'{S(g, k)} as f64' for g in range(len(gs)) for k in range(gs[g]))
        def loop(d, inl):
            L[0] += 1; iv = f'i{L[0]}'; lab = f"'l{L[0]}"; ivs.append(iv); kind = r.randrange(5); inner = d > 0 and r.random() < .5; old = safe[0]; safe[0] = kind in (0, 1, 3); fine[lab] = safe[0]; me = inl + [lab]
            body = block(2 if not inner else 1, me)
            if inner: body += ' ' + loop(d - 1, me) + ' ' + (block(0, me) if r.random() < .6 else '')
            top = r.choice(['n', 'n', '5', 'n / 2', '24', '3'])
            s = {0: f'{lab}: for {iv} in 0..{top} {{ {body} }}', 1: f'{lab}: for {iv} in (0..{top}).rev() {{ {body} }}', 2: f'let mut {iv} = 0; {lab}: while {iv} < {top} {{ {body} {iv} += 1; }}',
                 3: f'{lab}: for ({iv}, _) in a[..{top}].iter().enumerate() {{ {body} }}', 4: f'let mut {iv} = 0; {lab}: loop {{ if {iv} >= {top} {{ {call() if r.random() < .3 else ""} break; }} {body} {iv} += 1; }}'}[kind]
            safe[0] = old; ivs.pop(); return s
        ivs = ['n']; safe = [True]; fine = {}; body = ''
        for _ in range(r.randint(1, 3)):
            body += loop(r.choice([0, 1, 1]), []) + '\n    '
            q = r.randrange(6)
            if q == 0: body += call() + ' '
            elif q == 3: body += f'{call()} u += ({S(0, 0)} + {S(0, 1)}) as {U}; '
            elif q == 1: body += f'c[n + 1] = {S(0, 0)} - {S(0, 1)}; '
            elif q == 2: body += f'if {S(0, 1)} > t {{ {call()} }} '
        init = ' '.join((f'let mut s{g} = [{T}::from(0u8); 4];' if arr[g] else ' '.join(f'let mut s{g}{k}: {T} = {r.choice(["0.0", "0.0", "t", "-0.0", "b[1]", "1.5"])};' for k in range(gs[g]))) for g in range(len(gs)))
        fs.append(f'''#[inline(never)] fn f{f}(a: &[{T}], b: &[{T}], c: &mut [{T}], p: &[P<{T}>], n: usize, t: {T}, m: usize) -> u64 {{
    {init} let mut z = 1usize; let mut k = 7i32; let mut u = 0.0{U}; let mut w = 0.0{U}; let mut v: Vec<usize> = vec![];
    {body}
    done(&[{all_()}], z ^ v.len(), k, u as f64, w as f64)
}}''' + f'\n// {T}')
    types = [f.rsplit(' ', 1)[1] for f in fs]
    calls = '\n'.join(f'''        for (n, t, m) in [(0, 1.0, 0), (1, 5.0, 3), (7, 11.0, 0x5555), (24, 3.0, 0x0f30), (23, 99.0, 0)] {{ let mut c = {T}s(q + 2); let h = f{i}(&{T}s(q), &{T}s(q + 1), &mut c, &p{T}(q), n, t, m); println!("f{i} {{q}} {{n}} {{h:x}} {{:x}}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }}''' for i, T in enumerate(types))
    mk = '\n'.join(f'''fn {T}s(q: usize) -> Vec<{T}> {{ (0..80).map(|i| {{ let i = i + q; if q == 4 {{ [0.0, -0.0, {T}::INFINITY, 1.0, {T}::MAX, -0.0, {T}::MIN_POSITIVE, -3.0, {T}::NAN][i * 5 % 9] }} else if q == 3 {{ -0.0 }} else {{ ((i * i * 7 + q * 5) % 41) as {T} * {r.choice(["0.3", "0.1", "1.7"])} - 5.0 }} }}).collect() }}
fn p{T}(q: usize) -> Vec<P<{T}>> {{ {T}s(q).chunks(4).map(|c| P {{ x: c[0], y: c[1], z: c[2], w: c[3] }}).collect() }}''' for T in ('f32', 'f64'))
    return f'''struct P<T> {{ x: T, y: T, z: T, w: T }}
fn bits(x: f64) -> u64 {{ if x != x {{ 1 }} else {{ x.to_bits() }} }}
fn deep(n: usize, x: f64, y: f64) -> f64 {{ if n == 0 {{ x - y }} else {{ x * 0.5 + y * deep(n - 1, x + 1.0, y - 0.5) }} }}
#[inline(never)] fn say(n: usize) -> usize {{ println!("say {{n}} {{:?}}", deep(n % 4 + 1, n as f64, 0.5)); n % 5 }}
#[inline(never)] fn poke<T: Copy + Into<f64>>(c: &mut [T], n: usize) -> f32 {{ let x: f64 = c[n % 11].into(); c[n % 7] = c[n % 13]; if x > 2.0 {{ 2.0 }} else {{ 0.5 }} }}
#[inline(never)] fn done(s: &[f64], z: usize, k: i32, u: f64, w: f64) -> u64 {{ for x in s {{ print!("{{:x}} ", bits(*x)); }} println!("{{z}} {{k}} {{:x}} {{:x}}", bits(u), bits(w)); s.iter().fold(z as u64, |h, x| h.wrapping_mul(1099511628211) ^ bits(*x)) }}
{mk}
{chr(10).join(fs)}
fn main() {{
    for q in 0..5 {{
{calls}
    }}
}}
'''
if __name__ == '__main__': main(gen)
