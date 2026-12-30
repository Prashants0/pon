"""deep.py PON..: how long `pon check` takes for types that are nested deeper and deeper."""
import sys, os, subprocess as sp, time, tempfile
D = tempfile.mkdtemp()
def nest(n, step, base='u32'):
    t = base
    for i in range(n): t = step(t, i)
    return t
S = {
 'result': lambda n: f'struct R(u32);\nfn f(x: {nest(n, lambda t, i: f"Result<{t}, u64>", "R")}) {{ if let Ok(_y) = x {{}} }}\n',
 'tuple option': lambda n: f'fn f(x: &{nest(n, lambda t, i: f"Option<({t}, bool)>")}) -> bool {{ x.is_some() }}\n',
 'generic': lambda n: f'struct W<T>(T, u8); enum E<T> {{ A(T), B(u64), C }}\nfn f<T: Clone>(x: &{nest(n, lambda t, i: ["W<%s>", "E<%s>", "Option<%s>", "(%s, u16)"][i % 4] % t, "T")}, y: T) -> T {{ y.clone() }}\nfn g() {{ let v: Vec<{nest(n, lambda t, i: ["W<%s>", "E<%s>", "Option<%s>", "(%s, u16)"][i % 4] % t, "i64")}> = Vec::new(); println!("{{}}", v.len()); }}\n',
 'open': lambda n: 'fn f() { let mut a = None; ' + ''.join(f'let a{i} = ' + (f'Some((a{i-1}, {i}));' if i else 'Some((a, 1));') + ' ' for i in range(n)) + f'let mut b = a{n-1}.clone(); a = Some(5u8); let c: Option<u8> = a; println!("{{}} {{:?}}", b.is_some(), c); b = None; }}\n',
 'open ok': lambda n: 'fn f() { let a0 = Ok(None); ' + ''.join(f'let a{i} = if {i} > 2 {{ Ok(a{i-1}) }} else {{ Err({i}) }}; ' for i in range(1, n)) + f'let mut v = Vec::new(); if false {{ v.push(a{n-1}); }} let z: Result<Option<String>, u8> = Ok(None); println!("{{}}", v.len()); }}\n',
 'array': lambda n: f'fn f(x: &{nest(n, lambda t, i: f"[Option<{t}>; 1]")}) -> usize {{ x.len() }}\n',
 'box list': lambda n: f'enum L<T> {{ N(T, Box<L<T>>), E }}\nfn f(x: &{nest(n, lambda t, i: f"L<{t}>")}) -> bool {{ matches!(x, L::E) }}\n',
 'double zero': lambda n: '#[derive(Clone, Copy)] struct Z;\n' + ''.join(f'type T{i} = ({"Z" if i == 0 else f"T{i-1}"}, {"Z" if i == 0 else f"T{i-1}"});\n' for i in range(n)) + f'fn f(x: Option<T{n-1}>) -> bool {{ x.is_some() }}\n',
 'double struct': lambda n: 'struct S0(Option<bool>);\n' + ''.join(f'struct S{i}(Option<S{i-1}>, Result<u8, S{i-1}>);\n' for i in range(1, n)) + f'fn f(x: &S{n-1}) -> bool {{ x.0.is_some() }}\n',
 'closures': lambda n: 'fn f() { let c0 = || 1u8; ' + ''.join(f'let c{i} = move || {{ let x = Some(&c{i-1}); x.unwrap()() }}; ' for i in range(1, n)) + f'println!("{{}}", c{n-1}()); }}\n',
}
for name, make in S.items():
    for n in (4, 8, 12, 16, 20, 26):
        f = f'{D}/a.rs'; open(f, 'w').write(make(n) + 'fn main() {}\n'); out = []
        for p in sys.argv[1:]:
            t = time.time()
            try: r = sp.run([os.path.abspath(p), 'check', '--no-daemon', f], capture_output=True, text=True, timeout=20); say = str(r.returncode) + ((' ' + r.stderr.split('\n')[0][:70]) if r.returncode else '')
            except sp.TimeoutExpired: say = 'NO END'
            out.append(f'{(time.time() - t) * 1000:7.0f} ms {say}')
        print(f'{name:14} {n:3}  ' + ' | '.join(out), flush=True)
