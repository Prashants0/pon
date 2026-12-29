"""cost.py PON BASE: processor time of `check` and `build` for functions with many patterns of arrays, n and 2n."""
import subprocess, sys, os, resource, tempfile
T = tempfile.mkdtemp(); PRE = 'struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }\n'
J = lambda n, f: '\n'.join(f(i) for i in range(n)); three = lambda i: f'[D({i}), D({i + 1}), D({i + 2})]'
G = {
 'values that stay, a return after each': lambda n: PRE + 'fn f(k: i32) {\n' + J(n, lambda i: f'let a{i} = {three(i)}; let [_, x{i}, _] = a{i}; if k == {i} {{ return; }}') + '}\nfn main() { f(3); }',
 'the same without the pattern': lambda n: PRE + 'fn f(k: i32) {\n' + J(n, lambda i: f'let a{i} = {three(i)}; let x{i} = D(1); if k == {i} {{ return; }}') + '}\nfn main() { f(3); }',
 'blocks one after the other': lambda n: PRE + 'fn f(k: i32) {\n' + J(n, lambda i: f'{{ let a = {three(i)}; let [_, x, _] = a; if k == {i} {{ print!("{{}}", x.0); }} }}') + '}\nfn main() { f(3); }',
 'one variable written again': lambda n: PRE + 'fn f(k: i32) { let mut a = [D(1), D(2), D(3)];\n' + J(n, lambda i: f'if k != {i} {{ let [_, x, _] = a; a = [D({i}), x, D(0)]; }}') + '}\nfn main() { f(3); }',
 'match with many arms': lambda n: PRE + 'fn f(k: i32, a: [D; 3]) { match a {\n' + J(n, lambda i: f'[x, _, y] if k == {i} => print!("{{}}", x.0 + y.0),') + '\n_ => {} } }\nfn main() { f(3, [D(1), D(2), D(3)]); }',
 'a loop with many breaks': lambda n: PRE + "fn f(k: i32) { 'o: loop {\n" + J(n, lambda i: f"let a{i} = {three(i)}; if k == {i} {{ let [x, ..] = a{i}; print!(\"{{}}\", x.0); if k > 5 {{ continue 'o; }} break 'o; }}") + "\nbreak; } }\nfn main() { f(3); }",
 'ints only': lambda n: 'fn f(k: i32) -> i32 { let mut s = 0;\n' + J(n, lambda i: f'let a{i} = [k, {i}, 2]; let [x{i}, y{i}, _] = a{i}; s += x{i} ^ y{i}; if s == {i} {{ return s; }}') + ' s }\nfn main() { println!("{}", f(3)); }',
 'wide array': lambda n: PRE + f'fn f(a: [D; {n}], k: bool) {{ let [' + ', '.join(f'x{i}' if i % 2 else '_' for i in range(n)) + '] = a; if k { return; } print!("|"); }\nfn main() { f([' + ', '.join(f'D({i})' for i in range(n)) + '], false); }',
 'variants of deep types': lambda n: 'use std::convert::Infallible;\n#[derive(Clone, Copy)] struct T0 { a: u8, b: u16 }\n' + J(7, lambda i: f'#[derive(Clone, Copy)] struct T{i + 1} {{ ' + ', '.join(f'f{j}: T{i}' for j in range(1 + n // 200)) + ' }') + '\nenum E { A(u8), B(T7), C(T7, Infallible) }\n' + J(20, lambda i: f'fn f{i}(e: E) -> u8 {{ match e {{ E::A(x) => x, E::B(_) => 1 }} }}') + '\nfn main() { println!("{}", f0(E::A(3))); }',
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
        if name == 'wide array' and n > 600: continue
        open(f'{T}/a.rs', 'w').write(g(n) + '\n')
        for m in (['check'], ['build'], ['build', '--release']): print(f'  n={n} {" ".join(m)}: ' + ', '.join(f'{w} {cpu(q, m[0], "--no-daemon", *m[1:], T + "/a.rs", *(["-o", T + "/x"] if m[0] == "build" else []))} ms' for w, q in (('new', sys.argv[1]), ('base', sys.argv[2]))), flush=True)
