"""Many numbers read from arrays and structs on the stack and used much later, while the places are written: directly, by index, through references, by calls, copies, in halves, on other ways through the code."""
import runner
def text(r):
    fns, calls = [], []
    for k in range(r.randint(1, 3)):
        ty = r.choice(['f64', 'f64', 'f64', 'i64', 'u64']); fl = ty == 'f64'; N = r.choice([4, 8, 12, 16]); M = r.choice([3, 6, 9]); ln = []; vals = []; cnt = [0]
        ops = '+-*' if fl else '+-*^&|'
        def bin(a, o, b):
            if fl or o in '^&|': return f'({a} {o} {b})'
            return f'{a}.{dict(zip("+-*", ("wrapping_add", "wrapping_sub", "wrapping_mul")))[o]}({b})'
        def place(w=False):
            c = r.random()
            if c < .5: return f'x[{r.randrange(N)}]'
            if c < .7: return f'y[{r.randrange(M)}]'
            if c < .85: return f's.{r.choice("abcd")}'
            return f'x[(i + {r.randrange(N)}) % {N}]'
        def v(): return r.choice(vals[-30:]) if vals and r.random() < .85 else r.choice(vals) if vals else 't'
        def new(e, ind):
            n = f'v{cnt[0]}'; cnt[0] += 1; ln.append(f'{ind}let {n}: {ty} = {e};'); vals.append(n); return n
        def step(ind, deep):
            c = r.random()
            if c < .33: new(place(), ind)
            elif c < .63: new(bin(v(), r.choice(ops), v()), ind)
            elif c < .80: ln.append(f'{ind}{place(True)} = {v() if r.random() < .5 else bin(v(), r.choice(ops), v())};')
            elif c < .84: ln.append(f'{ind}{place(True)} = {place()};')
            elif c < .87: ln.append(f'{ind}touch{k}(&mut {r.choice(["x", "y"])}, {r.randrange(3)});')
            elif c < .89: ln.append(f'{ind}y = [t; {M}];' if r.random() < .5 else f'{ind}let q = s; s = S{k} {{ a: q.b, b: q.a, c: q.d, d: {v()} }};')
            elif c < .91: ln.append(f'{ind}x.swap({r.randrange(N)}, {r.randrange(N)});')
            elif c < .93: ln.append(f'{ind}{{ let p = if i & 1 == 0 {{ &mut x[{r.randrange(N)}] }} else {{ &mut y[{r.randrange(M)}] }}; *p = {v()}; }}')
            elif c < .95: ln.append(f'{ind}x[{r.randrange(N)}] {r.choice("+-*") if fl else r.choice("^&|")}= {v()};')
            elif c < .96 and not fl: ln.append(f'{ind}c{k}.fetch_add({v()} as u64, Relaxed); '); new(f'c{k}.load(Relaxed) as {ty}', ind)
            elif deep < 2:
                keep = len(vals); kind = r.choice(['if', 'for', 'else'])
                ln.append(f'{ind}if {v()} > {v()} {{' if kind != 'for' else f'{ind}for i in i..i + {r.randint(1, 3)} {{')
                for _ in range(r.randint(2, 14)): step(ind + '    ', deep + 1)
                del vals[keep:]
                if kind == 'else':
                    ln.append(f'{ind}}} else {{')
                    for _ in range(r.randint(1, 8)): step(ind + '    ', deep + 1)
                    del vals[keep:]
                ln.append(f'{ind}}}')
        # Often a run of loads that all live to the end
        def burst(ind):
            m = r.randint(8, 26); at = len(vals)
            for j in range(m): new(r.choice([f'x[{j % N}]', f'y[{j % M}]', place()]), ind)
            mine = vals[at:]
            for _ in range(r.randint(0, 10)): step(ind, 1)
            r.shuffle(mine)
            if r.random() < .5:
                for j in mine[:r.randint(0, m)]: ln.append(f'{ind}h = {bin("h", r.choice("+-") if fl else r.choice("+-^"), bin(j, "*", v()))};')
            else:
                for n, j in enumerate(mine[:N]): ln.append(f'{ind}x[{n}] = {bin(j, r.choice("+-*"), v())};')
        ln.append('    for i in 0..n {'); base = len(vals)
        for _ in range(r.randint(1, 3)):
            burst('        ')
            for _ in range(r.randint(0, 14)): step('        ', 0)
        ln.append('    }'); del vals[base:]
        bits = '.to_bits()' if fl else ''
        fns.append(f'''#[derive(Clone, Copy)]
struct S{k} {{ a: {ty}, b: {ty}, c: {ty}, d: {ty} }}
#[inline(never)]
fn touch{k}(x: &mut [{ty}], i: usize) {{ let n = x.len(); x[i % n] = x[(i + 1) % n]; }}
#[inline(never)]
fn f{k}(a: &[{ty}; 16], t: {ty}, n: usize) -> u64 {{
    let c{k} = AtomicU64::new(3);
    let mut h: {ty} = t;
    let mut x: [{ty}; {N}] = std::array::from_fn(|i| a[i]);
    let mut y: [{ty}; {M}] = std::array::from_fn(|i| a[15 - i]);
    let mut s = S{k} {{ a: a[1], b: a[3], c: a[5], d: a[7] }};
''' + '\n'.join(ln) + f'''
    let mut z = c{k}.load(Relaxed);
    for v in x.iter().chain(&y).chain(&[h, s.a, s.b, s.c, s.d]) {{ z = z.rotate_left(7) ^ {"if *v != *v { 1 } else { v.to_bits() }" if fl else "*v as u64"}; }}
    z
}}
''')
        lit = lambda: r.choice(['0.5', '-1.25', '3.0', '1.0', '-0.75', '0.1', '2.0', '-0.0']) if fl else str(r.randrange(1000))
        calls.append(f'    let a = black_box([{", ".join(lit() for _ in range(16))}]);\n    for n in 0..5 {{ println!("{k} {{n}} {{:x}}", f{k}(&a, black_box({lit()}), n)); }}')
    return 'use std::hint::black_box;\nuse std::sync::atomic::{AtomicU64, Ordering::Relaxed};\n' + ''.join(fns) + 'fn main() {\n' + '\n'.join(calls) + '\n}\n'
if __name__ == '__main__': runner.main(text)
