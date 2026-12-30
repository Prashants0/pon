"""Sums that go through several steps per turn, with steps that branch, are needed only behind the loop, meet, or change lanes; ways out of
inner loops right into the next loop or the next turn of the outer one; many vectors in use across calls behind the loop."""
from runner import main
def gen(r):
    fs = []
    for f in range(8):
        T = r.choice(['f64', 'f64', 'f32']); G = r.choice([1, 1, 2, 2, 3, 4, 6, 9]); n = [r.choice([2, 2, 3, 4]) for _ in range(G)]; num = [0]
        twist = r.choice([0, 0, .1, .3])
        def leaf(iv):
            c = r.randrange(6); o = r.randrange(3)
            return [lambda k: f'a[{iv} + {k}]', lambda k: f'b[{iv} * 2 + {k}]', lambda k: 't', lambda k: f'{k + o}.5', lambda k: f'b[{iv}]', lambda k: f'p{k}'][c]
        def update(iv):
            g = r.randrange(G); m = r.randint(1, 4); num[0] += 1; u = num[0]; out = '{ '
            steps = [(r.randrange(i + 1) if r.random() < .5 else i, r.choice('++-*'), leaf(iv), r.random() < .25) for i in range(m)]
            last = r.randint(max(1, m - 1), m); late = r.randint(0, m); shift = r.random() < .08; both = r.random() < .06
            ks = list(range(n[g])); order = both or r.random() < .5
            name = lambda i, k: f's{g}{k}' if i == 0 else f'e{i}_{k}'
            def step(i, k):
                of, op, l, back = steps[i]
                if r.random() < twist: of = r.randrange(i + 1)
                if r.random() < twist / 3: op = r.choice('+-')
                a, b = name(of, k), l(k)
                if both and i == m - 1: b = name(of, (k + 1) % n[g])
                if op == '*': b = f'({b} * 0.01)'
                return f'let {name(i + 1, k)} = {b} {op} {a}; ' if back and op != '-' or back and r.random() < .3 else f'let {name(i + 1, k)} = {a} {op} {b}; '
            if order: out += ''.join(step(i, k) for i in range(m) for k in ks)
            else: out += ''.join(step(i, k) for k in ks for i in range(m))
            if r.random() < .6: out += ''.join(f'l{g}{k} = {name(late, k)}; ' for k in ks)
            out += '(' + ', '.join(f's{g}{k}' for k in ks) + ') = (' + ', '.join(name(last, (k + 1) % n[g] if shift else k) for k in ks) + '); '
            return out + '}'
        def test(iv): return r.choice([f'a[{iv}] > t', f'{iv} % 3 == 1', f'b[{iv}] < a[{iv} + 1]', f'm & (1 << ({iv} % 8)) != 0', f'{iv} == 7'])
        def call(): return r.choice(['z = say(z);', 'z += deep(z % 3 + 1, 1.0, 0.5) as usize % 9;', 'c[z % 9] = deep(z % 4 + 1, 0.5, 2.0) as ' + T + ';'])
        def use():
            g = r.randrange(G); k = r.randrange(n[g]); return r.choice([f'c[{k} + z % 5] += s{g}{k} - l{g}{k};', f'q += s{g}0 as f64 * 0.5 - s{g}1 as f64;', f'q = q * 0.5 + l{g}{k} as f64;'])
        def way(labs):
            l = r.choice(labs); w = r.choice(['break ', 'break ', 'continue ']) + l + ';'
            return f"{r.choice(['', '', call(), 'q += 1.0;', use()])} {w}"
        def body(d, iv, labs):
            out = [update(iv)]
            for _ in range(r.randint(0, 3)):
                c = r.random()
                if c < .45: out.append(update(iv))
                elif c < .7 and d: out.append(f'if {test(iv)} {{ {body(d - 1, iv, labs)} }}' + (f' else {{ {body(d - 1, iv, labs)} }}' if r.random() < .4 else ''))
                elif c < .95: out.append(f'if {test(iv)} {{ {way(labs)} }}')
                else: out.append(f'if {test(iv)} {{ {call()} return done(q, z, &[{all_}]); }}')
            r.shuffle(out); return ' '.join(out)
        all_ = ', '.join(f'{x}{g}{k} as f64' for x in 'sl' for g in range(G) for k in range(n[g]))
        def loop(d, labs):
            num[0] += 1; i = f'i{num[0]}'; lab = f"'w{num[0]}"; me = labs + [lab]; top = r.choice(['n', 'n', '12', '3', 'n / 2'])
            if d:
                b = (body(0, i, me) if r.random() < .4 else '') + ' '.join(loop(d - 1, me) + (' ' + r.choice(['', '', call(), use(), use()])) for _ in range(r.randint(1, 3))) + (body(0, i, me) if r.random() < .3 else ''); top = r.choice(['3', 'n / 3'])
            else: b = body(2, i, me)
            return r.choice([f'{lab}: for {i} in 0..{top} {{ {b} }}', f'let mut {i} = 0; {lab}: while {i} < {top} {{ {i} += 1; {b} }}', f'let mut {i} = 0; {lab}: loop {{ if {i} >= {top} {{ {r.choice(["", call(), use()])} break; }} {i} += 1; {b} }}'])
        text = ''
        for _ in range(r.randint(1, 3)): text += loop(r.choice([0, 0, 1]), []) + '\n    ' + ' '.join(r.choice([call, use, use])() for _ in range(r.choice([0, 0, 1, 3]))) + '\n    '
        init = ' '.join(f'let mut s{g}{k}: {T} = {r.choice(["0.0", "t", "p1", "a[2]"])}; let mut l{g}{k}: {T} = 1.0;' for g in range(G) for k in range(n[g]))
        fs.append((T, f'''fn f{f}(a: &[{T}], b: &[{T}], c: &mut [{T}], n: usize, t: {T}, m: usize) -> u64 {{
    let (p0, p1, p2, p3) = (a[1], b[2] * 0.5, a[3] - 1.0, b[4] + t); let mut z = m % 7; let mut q = 0.0f64; {init}
    {text}
    q += (p0 + p1 + p2 + p3) as f64; done(q, z, &[{all_}])
}}'''))
    calls = '\n'.join(f'''        for (n, t, m) in [(12, 1.0, 0), (1, 5.0, 3), (9, 2.0, 0x55), (12, 99.0, 0)] {{ let mut c = {T}s(q + 2); let h = f{i}(&{T}s(q), &{T}s(q + 1), &mut c, n, t, m); println!("f{i} {{q}} {{n}} {{h:x}} {{:x}}", c.iter().fold(0u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64)))); }}''' for i, (T, _) in enumerate(fs))
    mk = '\n'.join(f'fn {T}s(q: usize) -> Vec<{T}> {{ (0..48).map(|i| {{ let i = i + q; if q == 3 {{ [0.0, -0.0, {T}::INFINITY, 1.0, -3.0, {T}::MIN_POSITIVE][i * 5 % 6] }} else {{ ((i * i * 7 + q * 5) % 41) as {T} * 0.3 - 5.0 }} }}).collect() }}' for T in ('f32', 'f64'))
    return f'''fn bits(x: f64) -> u64 {{ if x != x {{ 1 }} else {{ x.to_bits() }} }}
fn deep(n: usize, x: f64, y: f64) -> f64 {{ if n == 0 {{ x - y }} else {{ x * 0.5 + y * deep(n - 1, x + 1.0, y - 0.5) }} }}
fn say(n: usize) -> usize {{ println!("say {{n}} {{:?}}", deep(n % 4 + 1, n as f64, 0.5)); n % 5 + 1 }}
fn done(q: f64, z: usize, s: &[f64]) -> u64 {{ for x in s {{ print!("{{:x}} ", bits(*x)); }} println!("{{z}} {{:x}}", bits(q)); s.iter().fold(z as u64, |h, x| h.wrapping_mul(1099511628211) ^ bits(*x)) }}
{mk}
{chr(10).join(x for _, x in fs)}
fn main() {{
    for q in 0..4 {{
{calls}
    }}
}}
'''
if __name__ == '__main__': main(gen)
