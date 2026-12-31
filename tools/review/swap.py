"""Pairs of sums with delayed copies under pressure: the copy and the sum change places between register and stack."""
from runner import main
import os
BIG = bool(os.environ.get('BIG'))
def gen(r):
    T = r.choice(['f64', 'f64', 'f32']); P = r.randint(1, 9); k = r.randint(14, 30) if BIG else r.randint(0, 14); v = [f'x{i}' for i in range(k)]
    def two(f): return ' '.join(f(g) for g in range(P))
    late = [r.random() < .8 for _ in range(P)]; c = [r.randrange(4) for _ in range(P)]
    add = lambda g, o: f'(s{g}, u{g}) = (s{g} + {["b[i]", "a[i]", f"b[i + {o}]", "t"][c[g]]}, u{g} + {["b[i]", "a[i + 1]", f"b[i + {o + 1}]", "t"][c[g]]});'
    copy = lambda g: f'(l{g}, m{g}) = (s{g}, u{g});' if late[g] else ''
    blocks = [two(lambda g: copy(g) + ' ' + add(g, 0))]
    for _ in range(r.randint(1, 3)):
        gs = [g for g in range(P) if r.random() < .8]
        b = ' '.join(copy(g) + ' ' + add(g, r.randrange(4)) + (' ' + copy(g) + ' ' + add(g, 1) if r.random() < .3 else '') for g in gs)
        blocks.append(f'if {r.choice(["i % 3 != 1", "a[i] > b[i]", "i % 2 == 0"])} {{ {b} }}' + (f' else {{ {" ".join(copy(g) + " " + add(g, 2) for g in gs if r.random() < .5)} }}' if r.random() < .4 else ''))
    rot = f'({", ".join(v)}) = ({", ".join(f"{v[(i + 1) % k]} * t + b[i + {i}]" for i in range(k))});' if k > 1 else ''
    out = ', '.join(f'{x}{g}' for g in range(P) for x in 'sulm')
    nl = '\n        '
    return f'''fn f(a: &[{T}], b: &[{T}], n: usize, t: {T}) {{
    {two(lambda g: f"let (mut s{g}, mut u{g}, mut l{g}, mut m{g}) = (t, a[{g}], 1.0, 2.0);")}
    {f"let ({', '.join('mut ' + x for x in v)}) = ({', '.join(f'b[{i}]' for i in range(k))});" if k > 1 else ""}
    let mut i = 0;
    while i < n {{
        i += 1;
        {nl.join(blocks)}
        {rot}
    }}
    println!("{{:?}} {{:?}}", [{out}], {" + ".join(v) if k > 1 else "t"});
}}
fn main() {{
    let a: Vec<{T}> = (0..48).map(|i| (i * i * 7 % 41) as {T} * 0.5 - 5.0).collect();
    let b: Vec<{T}> = (0..48).map(|i| (i * i * 5 % 37) as {T} * 0.5 - 5.0).collect();
    for n in 0..9 {{ f(&a, &b, n, 1.0); }}
}}
'''
if __name__ == '__main__': main(gen)
