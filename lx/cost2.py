"""cost.py PON BASE: processor time of `check` and `build` for functions with many patterns of arrays, n and 2n."""
import time, subprocess, sys, os, resource, tempfile
T = tempfile.mkdtemp(); PRE = 'struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }\n'
J = lambda n, f: '\n'.join(f(i) for i in range(n)); three = lambda i: f'[D({i}), D({i + 1}), D({i + 2})]'
G = {
 'struct of n arrays, one taken apart per branch': lambda n: PRE + 'struct S { ' + ', '.join(f'a{i}: [D; 3]' for i in range(n)) + ' }\nfn f(k: i32, s: S) {\n' + J(n, lambda i: f'if k == {i} {{ let [_, x, _] = s.a{i}; print!("{{}}", x.0); }}') + '}\nfn main() { f(3, S { ' + ', '.join(f'a{i}: {three(i)}' for i in range(n)) + ' }); }',
 'the same with return': lambda n: PRE + 'struct S { ' + ', '.join(f'a{i}: [D; 3]' for i in range(n)) + ' }\nfn f(k: i32, s: S) {\n' + J(n, lambda i: f'if k == {i} {{ let [_, x, _] = s.a{i}; print!("{{}}", x.0); return; }}') + '}\nfn main() { f(3, S { ' + ', '.join(f'a{i}: {three(i)}' for i in range(n)) + ' }); }',
 'array of an enum with n variants': lambda n: PRE + 'enum E { ' + ', '.join(f'V{i}(D)' for i in range(n)) + ' }\nfn f(v: [E; 2]) { match v {\n' + J(n, lambda i: f'[E::V{i}(x), _] => print!("{i} {{}}", x.0),') + '\n} }\nfn main() { f([E::V0(D(1)), E::V1(D(2))]); }',
 'the same, both places': lambda n: PRE + 'enum E { ' + ', '.join(f'V{i}(D)' for i in range(n)) + ' }\nfn f(v: [E; 2]) { match v {\n' + J(n, lambda i: f'[E::V{i}(x), E::V{i}(y)] => print!("{i} {{}}", x.0 + y.0),') + '\n_ => {} } }\nfn main() { f([E::V0(D(1)), E::V1(D(2))]); }',
 'let-else after let-else': lambda n: PRE + 'fn f(k: i32) {\n' + J(n, lambda i: f'let a{i} = [Some(D({i})), None, Some(D(2))]; let [Some(x{i}), _, _] = a{i} else {{ return }};') + '}\nfn main() { f(3); }',
 'question marks after n arrays': lambda n: PRE + 'fn o(k: i32) -> Option<i32> { Some(k) }\nfn f(k: i32) -> Option<i32> {\n' + J(n, lambda i: f'let a{i} = {three(i)}; let [_, x{i}, _] = a{i};') + '\n' + J(n, lambda i: f'o({i})?;') + '\nNone }\nfn main() { f(3); }',
 'n arrays, then a branch for each': lambda n: PRE + 'fn f(k: i32) {\n' + J(n, lambda i: f'let a{i} = {three(i)};') + '\n' + J(n, lambda i: f'if k == {i} {{ let [_, x, _] = a{i}; print!("{{}}", x.0); }}') + '}\nfn main() { f(3); }',
 'the same with else and match': lambda n: PRE + 'fn f(k: i32) {\n' + J(n, lambda i: f'let a{i} = {three(i)};') + '\n' + J(n, lambda i: f'match k {{ {i} => {{ let [_, x, _] = a{i}; print!("{{}}", x.0); }} 7 => {{ print!("7"); }} _ => {{ print!("8"); }} }}') + '}\nfn main() { f(3); }',
 'blocks with labels in each other': lambda n: PRE + 'fn f(k: i32) {\n' + J(n // 10, lambda i: f"'b{i}: {{ let a{i} = {three(i)}; let [_, x{i}, _] = a{i};") + '\n' + J(n // 10, lambda i: f"if k == {i} {{ break 'b{i}; }}") + '}' * (n // 10) + '}\nfn main() { f(3); }',
 'one array of n, one place per branch': lambda n: PRE + f'fn f(k: i32, a: [D; {n}]) {{\n' + J(n, lambda i: f'if k == {i} {{ let [' + '_, ' * i + 'x, ..] = a; print!("{}", x.0); return; }') + '}\nfn main() { f(3, [' + ', '.join(f'D({i})' for i in range(n)) + ']); }',
 'closures': lambda n: PRE + 'fn f(k: i32) {\n' + J(n, lambda i: f'let a{i} = {three(i)}; let c{i} = move || {{ let [_, x, _] = a{i}; if k == {i} {{ return; }} print!("{{}}", x.0); }}; c{i}();') + '}\nfn main() { f(3); }',
 'loop, continue after each': lambda n: PRE + 'fn f(k: i32) { for j in 0..2 {\n' + J(n, lambda i: f'let a{i} = {three(i)}; let [_, x{i}, _] = a{i}; if j == {i} {{ continue; }}') + '} }\nfn main() { f(3); }',
 'enum of enums without values, n/50 deep': lambda n: 'use std::convert::Infallible;\nenum E0 { A(Infallible), B(Infallible) }\n' + J(n // 50, lambda i: f'enum E{i + 1} {{ A(E{i}), B(E{i}) }}') + f'\nfn f(r: Result<i32, E{n // 50}>) -> i32 {{ let Ok(n) = r; n }}\nfn main() {{ println!("{{}}", f(Ok(3))); }}',
 'enum with n variants, one without values': lambda n: 'use std::convert::Infallible;\nenum E { ' + ', '.join(f'V{i}(u8)' for i in range(n)) + ', X(Infallible) }\nfn f(e: E) -> u8 { match e {\n' + J(n, lambda i: f'E::V{i}(n) => n,') + '\n} }\nfn main() { println!("{}", f(E::V1(3))); }',
 'let Ok(..) many times': lambda n: 'use std::convert::Infallible;\nfn f(k: u8) -> u8 { let mut s = 0;\n' + J(n, lambda i: f'let r: Result<u8, (u8, Infallible)> = Ok(k); let Ok(x) = r; s ^= x;') + '\ns }\nfn main() { println!("{}", f(3)); }',
}
def cpu(*c):
    b = 9e9
    for _ in range(2):
        a = resource.getrusage(resource.RUSAGE_CHILDREN); p = subprocess.run(['timeout', '60', *c], capture_output=True, text=True); e = resource.getrusage(resource.RUSAGE_CHILDREN)
        t = e.ru_utime + e.ru_stime - a.ru_utime - a.ru_stime; b = min(b, t)
        if p.returncode or t > 5: return f'{t * 1000:.0f}(exit {p.returncode} {(p.stdout + p.stderr)[:70]!r})'
    return f'{b * 1000:.0f}'
for name, g in G.items():
    print(name)
    for n in (300, 600, 1200):
        if ('both places' in name or 'per branch' in name) and n > 600: continue
        open(f'{T}/a.rs', 'w').write(g(n) + '\n')
        for m in (['check'], ['build', '--release']): print(f'  n={n} {" ".join(m)}: ' + ', '.join(f'{w} {cpu(q, m[0], "--no-daemon", *m[1:], T + "/a.rs", *(["-o", T + "/x"] if m[0] == "build" else []))} ms' for w, q in (('new', sys.argv[1]), ('base', sys.argv[2]))), flush=True)
