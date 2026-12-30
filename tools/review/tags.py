"""Signalling NaNs in rows of numbers. For each lane it is known whether the number was only moved or negated (then its bits count), or came out of arithmetic (then only whether it is a NaN). Rows share halves and lanes with each other."""
import runner
def text(r):
    fns, calls = [], []
    for k in range(r.randint(2, 4)):
        W = 4; rows = []; s = []; loop = r.random() < .5; ind = '        ' if loop else '    '; ix = 'i' if loop else r.choice(['0', 'n']); bad = r.randrange(4); outs = []; n = 0
        if loop: s.append('    for i in 0..n {')
        # state: 'n' a number, 'm' a NaN that was only moved, 'o' out of arithmetic with one
        def row(e, st):
            nonlocal n
            s.append(f'{ind}let v{n} = [{", ".join(e)}];'); rows.append((f'v{n}', st)); n += 1
        for a in ('a', 'b')[:r.randint(1, 2)]: row([f'{a}[{ix}][{j}]' for j in range(4)], ['m' if j == bad else 'n' for j in range(4)])
        s.append(f'{ind}let e = [t + 0.5, t * 1.5, t, t - 0.25];')
        lit = lambda: r.choice(['1.5', '2.5', '0.5', '3.25', '-2.0'])
        for m in range(r.randint(2, 9)):
            x, sx = r.choice(rows[-4:]); y, sy = r.choice(rows[-4:]); c = r.random(); e, st = [], []
            if c < .5:      # one lane or two are only moved, as a rule that of the NaN
                rest = {bad} if r.random() < .8 else {r.randrange(4), bad}
                op = r.choice('***+-'); kind = r.choice(['t', 'c', 'cs', 'row', 'e']); one = lit()
                for j in range(4):
                    if j in rest: e.append(f'{x}[{j}]'); st.append(sx[j]); continue
                    o, so = {'t': ('t', 'n'), 'c': (one, 'n'), 'cs': (lit(), 'n'), 'row': (f'{y}[{j}]', sy[j]), 'e': (f'e[{j}]', 'n')}[kind]
                    e.append(f'{x}[{j}] {op} {o}'); st.append('n' if sx[j] == so == 'n' else 'o')
            elif c < .68:   # all lanes
                op = r.choice('*+-'); kind = r.choice(['c', 't', 'row']); one = lit()
                for j in range(4):
                    o, so = {'t': ('t', 'n'), 'c': (one, 'n'), 'row': (f'{y}[{j}]', sy[j])}[kind]
                    e.append(f'{x}[{j}] {op} {o}'); st.append('n' if sx[j] == so == 'n' else 'o')
            elif c < .82: e = [f'-{x}[{j}]' for j in range(4)]; st = list(sx)
            elif c < .95:   # halves of two rows
                for j in range(4): z, sz = ((x, sx), (y, sy))[j // 2]; e.append(f'{z}[{j}]'); st.append(sz[j])
            else:
                p = list(range(4)); r.shuffle(p)
                e = [f'{x}[{j}]' for j in p]; st = [sx[j] for j in p]; 
            row(e, st)
        used = r.sample(rows, min(len(rows), r.randint(1, 4)))
        if rows[-1] not in used: used.append(rows[-1])
        for q, (v, st) in enumerate(used):
            outs.append(st)
            for j in range(4): s.append(f'{ind}o[{q}][{ix}][{j}] = {v}[{j}];')
        if loop: s.append('    }')
        fns.append(f'#[inline(never)]\nfn f{k}(a: &[[f32; 4]; 5], b: &[[f32; 4]; 5], t: f32, n: usize, o: &mut [[[f32; 4]; 5]; {len(outs)}]) {{\n' + '\n'.join(s) + '\n}\n')
        num = lambda: r.choice(['1.0', '2.5', '0.3', '7.0', '-3.5'])
        arr = lambda nm: f'    let {nm} = black_box([' + ', '.join('[' + ', '.join(f'f32::from_bits({r.choice(["0x7f80_0001", "0xffa0_1234", "0x7fc0_0077"])})' if j == bad else num() for j in range(4)) + ']' for _ in range(5)) + ']);'
        mask = '[' + ', '.join('[' + ', '.join('true' if x == 'o' else 'false' for x in st) + ']' for st in outs) + ']'
        calls.append('\n'.join(['    {', arr('a'), arr('b'), f'    let mut o = black_box([[[0.0f32; 4]; 5]; {len(outs)}]);', f'    for n in 0..5usize {{ f{k}(&a, &b, black_box({num()}), n, &mut o); }}', f'    let open = {mask};', f'    for (x, m) in o.iter().zip(&open) {{ for y in x {{ for (z, m) in y.iter().zip(m) {{ if *m && z.is_nan() {{ print!(" nan") }} else {{ print!(" {{:x}}", z.to_bits()) }} }} print!(";"); }} println!(); }}', '    }']))
    return 'use std::hint::black_box;\n' + '\n'.join(fns) + 'fn main() {\n' + '\n'.join(calls) + '\n}\n'
if __name__ == '__main__': runner.main(text)
