"""Vectors inside one block, more than there are registers: rows of loads, sums and stores next to each other, with single lanes, floats that go from turn to turn, branches and calls between the blocks."""
from runner import main
import os
SC = float(os.environ.get("SC", ".25"))
LIM = eval(os.environ.get("LIM", "((3, 26), (0, 18))"))
def gen(r):
    fs = []
    for f in range(4):
        T = r.choice(['f64', 'f64', 'f32']); W = r.choice([2, 2, 4]); G = r.randint(*LIM[0]); k = r.randint(*LIM[1]); xs = [f'x{i}' for i in range(k)]
        def block(o):
            out = []; ts = []
            for g in range(G):
                q = r.choice('ab'); at = r.randrange(40); out.append(' '.join(f'let v{g}_{l} = {q}[{at + l}];' for l in range(W))); ts.append(f'v{g}_')
            for s in range(r.randint(G, G * 3)):
                x, y = r.choice(ts), r.choice(ts); op = r.choice('++-*'); h = r.random(); c = r.choice(xs) if xs and h < SC else None
                sc = ' * 0.125' if op == '*' else ''
                out.append(' '.join(f'let w{s}_{l} = {x}{l} {op} {c or y + str(l)}{sc};' for l in range(W))); ts[r.randrange(len(ts))] = f'w{s}_'
                if r.random() < SC / 2 and xs: out.append(f'{r.choice(xs)} += w{s}_{r.randrange(W)} * 0.5;')
                if r.random() < .04: out.append(f'if {r.choice(ts)}0 > t {{ z += 1; }}')
                if r.random() < .03: out.append(f'z = z.wrapping_add(say(z % 9));')
            r.shuffle(ts); at = 0
            for t in ts:
                if at + W > 64: break
                out.append(' '.join(f'c[{at + l}] = {t}{l};' for l in range(W))); at += W
            return '\n        '.join(out)
        rot = f'({", ".join(xs)}) = ({", ".join(f"{xs[(i + 1) % k]} * 0.5 + c[{i}]" for i in range(k))});' if k > 1 else ''
        fs.append((T, f'''fn f{f}(a: &[{T}; 64], b: &[{T}; 64], c: &mut [{T}; 64], n: usize, t: {T}) -> usize {{
    let mut z = 1usize; {" ".join(f"let mut {x} = a[{i}];" for i, x in enumerate(xs))}
    let mut i = 0;
    while i < n {{ i += 1;
        {block(0)}
        {rot}
    }}
    {" ".join(f"c[{40 + i}] += {x};" for i, x in enumerate(xs))} z
}}'''))
    calls = '\n    '.join(f'for n in 0..4 {{ let (a, b, mut c) = ({T}s(3), {T}s(5), [0.0; 64]); let z = f{i}(&a, &b, &mut c, n, 2.0); println!("f{i} {{n}} {{z}} {{:x}} {{:?}}", c.iter().fold(7u64, |h, &x| h.wrapping_mul(31).wrapping_add(bits(x as f64))), &c[..4]); }}' for i, (T, _) in enumerate(fs))
    mk = '\n'.join(f'fn {T}s(q: usize) -> [{T}; 64] {{ let mut o = [0.0; 64]; for i in 0..64 {{ o[i] = (i * i * q % 41) as {T} * 0.25 - 4.0; }} o }}' for T in ('f32', 'f64'))
    return f'''fn bits(x: f64) -> u64 {{ if x != x {{ 1 }} else {{ x.to_bits() }} }}
fn say(n: usize) -> usize {{ if n > 7 {{ println!("say {{n}}"); }} if n == 0 {{ 1 }} else {{ say(n - 1) + 2 }} }}
{mk}
{chr(10).join(x for _, x in fs)}
fn main() {{
    {calls}
}}
'''
if __name__ == '__main__': main(gen)
