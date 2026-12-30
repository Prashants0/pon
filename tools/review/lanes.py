"""Rows of two, four or more numbers, of which some lanes are made otherwise: moved, equal, from another block, constants. With TAG=1 one lane is a signalling NaN that is only moved."""
import os, runner
TAG = os.environ.get('TAG') == '1'
def text(r):
    fns, calls = [], []
    for k in range(r.randint(2, 4)):
        ty = 'f32' if TAG or r.random() < .75 else 'f64'; W = r.choice([2, 4, 4, 4, 8]) if not TAG else 4
        loop = r.random() < .5; s = []; rows = []; bad = r.randrange(W) if TAG else -1
        lit = lambda: r.choice(['1.0', '0.5', '1.5', '2.5', '-1.0', '0.0', '-0.0', '3.25', '0.1'] if not TAG else ['1.5', '2.5', '0.5', '3.25'])
        ind = '    '
        s.append(f'{ind}let mut acc: {ty} = 0.0;')
        # Numbers from the block before
        for j in range(4): s.append(f'{ind}let e{j}: {ty} = p[{r.randrange(W)}] {r.choice("+-*")} t;' if not TAG else f'{ind}let e{j}: {ty} = t + {j}.5;')
        if r.random() < .5: s.append(f'{ind}let e0 = if n > {r.randint(0, 9)} {{ e1 * t }} else {{ e2 }};')
        if loop: s.append(f'{ind}for i in 0..n {{'); ind += '    '
        ix = 'i' if loop else r.choice(['0', '1', 'n'])
        src = lambda: [f'a[{ix}][{j}]' for j in range(W)]
        def load(name):
            order = list(range(W))
            if r.random() < .2 and not TAG: r.shuffle(order)
            arr = r.choice(['a', 'a', 'b']) if not TAG else 'a'
            s.append(f'{ind}let {name} = [{", ".join(f"{arr}[{ix}][{j}]" for j in order)}];')
            rows.append(name)
        load('r0')
        if r.random() < .6 and not TAG: load('r1')
        for m in range(r.randint(1, 7)):
            name = f'v{m}'; x = r.choice(rows); y = r.choice(rows)
            op = r.choice(['*', '*', '*', '+', '-', '/', 'sqrt', 'neg'] if not TAG else ['*'] * 5 + ['+'])
            kind = r.choice(['row', 'const', 'one', 'consts', 'outer'] if not TAG else ['one', 'consts', 'consts', 'outer'])
            c1 = lit(); lanes = []; odd = r.random() < .6 or TAG
            oddlane = bad if TAG else r.randrange(W); how = r.choice(['move', 'same', 'outer', 'const', 'swap', 'move'])
            for j in range(W):
                l = f'{x}[{j}]'
                rr = {'row': f'{y}[{j}]', 'const': c1, 'one': 't', 'consts': lit(), 'outer': f'e{j % 4}'}[kind]
                if TAG and j == bad: lanes.append(l); continue
                if odd and j == oddlane and not TAG:
                    if how == 'move': lanes.append(l); continue
                    if how == 'same' and j: lanes.append(lanes[-1]); continue
                    if how == 'outer': lanes.append(r.choice(['e0', 'e1', 't'])); continue
                    if how == 'const': lanes.append(lit() + f'_{ty}'); continue
                    if how == 'swap': l, rr = rr if kind not in ('const', 'consts') else f'{rr}_{ty}', l
                lanes.append(f'({l}).sqrt()' if op == 'sqrt' else f'-({l})' if op == 'neg' else f'{l} {op} {rr}')
            s.append(f'{ind}let {name} = [{", ".join(lanes)}];'); rows.append(name)
            if r.random() < .15 and not TAG: s.append(f'{ind}acc += {" + ".join(f"{name}[{j}]" for j in range(W))};')
        for q in range(r.randint(1, 2)):
            v = rows[-1 - q] if q < len(rows) else rows[-1]
            how = r.choice(['store', 'store', 'part', 'ret', 'add'] if not TAG else ['store', 'ret', 'store'])
            if how == 'store':
                o = r.choice([ix, ix, '0']);
                for j in range(W): s.append(f'{ind}o[{o}][{j}] = {v}[{j}];')
            elif how == 'part':
                for j in range(r.randint(1, W)): s.append(f'{ind}o[{ix}][{j}] = {v}[{j}];')
            elif how == 'add':
                for j in range(W): s.append(f'{ind}o[{ix}][{j}] {r.choice("+-")}= {v}[{j}];')
            else: s.append(f'{ind}let z{q} = {v}; h = h.wrapping_mul(31).wrapping_add(z{q}[(n + {r.randrange(W)}) % {W}].B() as u64);')
        if loop: s.append('    }')
        fns.append(f'#[inline(never)]\nfn f{k}(a: &[[{ty}; {W}]], b: &[[{ty}; {W}]], p: &[{ty}; {W}], t: {ty}, n: usize, o: &mut [[{ty}; {W}]]) -> u64 {{\n    let mut h = 7u64;\n' + '\n'.join(s) + '\n    h.wrapping_add(acc.B() as u64)\n}\n')
        val = lambda: r.choice(['0.0', '-0.0', '1.0', '-2.5', '3.7', '1e30', '-1e-30', '0.3', '7.0', '12.5']) if not TAG else r.choice(['1.0', '2.5', '0.3', '7.0'])
        def arr(nm): return f'    let {nm} = black_box([' + ', '.join('[' + ', '.join(f'{ty}::from_bits({"0x7f80_0001"})' if TAG and j == bad else val() for j in range(W)) + ']' for _ in range(5)) + ']);'
        body = ['{', arr('a'), arr('b'), f'    let mut o = black_box([[{val()}{"" if TAG else ""}; {W}]; 5]);', f'    for n in 0..5usize {{ let h = f{k}(&a, &b, &a[n], black_box({val()}), n, &mut o); println!("{k} {{n}} {{h}}"); }}', '    for x in &o { for y in x { print!(" {:x}", y.B()); } println!(); }', '}']
        calls.append('    ' + '\n    '.join(body))
    b = '''trait Bits2 { fn B(self) -> u64; }
impl Bits2 for f32 { #[inline(always)] fn B(self) -> u64 { NAN self.to_bits() as u64 } }
impl Bits2 for f64 { #[inline(always)] fn B(self) -> u64 { NAN self.to_bits() } }
'''.replace('NAN', '' if TAG else 'if self != self { return 1; }')
    return 'use std::hint::black_box;\n' + b + '\n'.join(fns) + 'fn main() {\n' + '\n'.join(calls) + '\n}\n'
if __name__ == '__main__': runner.main(text)
