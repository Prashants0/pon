#!/usr/bin/env python3
"""loops.py PON [FROM TO]: random methods that work on fields in loops and panic at a
step that the program is told; `Drop` prints all fields. Compares both modes with rustc.

What a loop or a block has written must be in memory where a panic lets a drop see it."""
import os, random, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

HEAD = '''use std::cell::{Cell, RefCell};
#[derive(Debug, Clone, Copy, PartialEq)] struct P { x: i32, y: i64, z: u8 }
#[derive(Debug)] struct H { n: i32, m: i64, b: u8, f: f64, t: bool, a: [i32; 5], p: P, o: Option<Box<i32>>, v: Vec<i32>, s: String, c: Cell<i32>, w: Option<i32> }
impl Drop for H { fn drop(&mut self) { println!("{} {} {} {} {} {:?} {:?} {:?} {:?} {:?} {:?} {:?}", self.n, self.m, self.b, self.f, self.t, self.a, self.p, self.o, self.v, self.s, self.c, self.w); } }
fn new() -> H { H { n: 0, m: 0, b: 1, f: 0.5, t: false, a: [1, 2, 3, 4, 5], p: P { x: 1, y: 2, z: 3 }, o: Some(Box::new(7)), v: vec![4, 5, 6, 7], s: String::from("s"), c: Cell::new(3), w: None } }
struct K { left: i32 }
impl K {
    #[inline(never)] fn far(&mut self) -> i32 { self.left -= 1; if self.left == 0 { panic!("far") } self.left }
    fn near(&mut self) -> i32 { self.left -= 1; if self.left == 0 { panic!("near") } self.left }
    fn at(&mut self, a: &[i32]) -> i32 { self.left -= 1; let i = if self.left == 0 { 99 } else { (self.left & 1) as usize }; a[i] }
    fn div(&mut self) -> i32 { self.left -= 1; 100 / self.left }
    fn get(&mut self) -> i32 { self.left -= 1; let o = if self.left == 0 { None } else { Some(self.left) }; o.unwrap() }
    fn sum(&mut self) -> i32 { self.left -= 1; (if self.left == 0 { i32::MAX } else { 1 }).checked_add(5).expect("sum") }
}
'''
FIELDS = ['n', 'm', 'b', 'p.x', 'p.y', 'p.z']

class Gen:
    def __init__(g, seed): g.r = random.Random(seed); g.loops = 0
    def pick(g, *a): return g.r.choice(a)
    def risk(g): return g.pick('k.far()', 'k.near()', 'k.at(&[8, 9])', 'k.at(a)', 'k.div()', 'k.get()', 'k.sum()')
    def num(g):
        f = g.r.choice(FIELDS)
        return g.pick(str(g.r.randint(1, 9)), f'(h.{f} as i32)', 'i', '(h.a[(i & 3) as usize])', 'h.c.get()', '(h.v.len() as i32)', 'q')
    def step(g, deep):
        r, f = g.r, g.r.choice(FIELDS)
        ty = {'n': 'i32', 'm': 'i64', 'b': 'u8', 'p.x': 'i32', 'p.y': 'i64', 'p.z': 'u8'}[f]
        kind = r.randrange(24 if deep < 2 else 19)
        if kind < 5: return f'h.{f} = h.{f}.{g.pick("wrapping_add", "wrapping_mul", "wrapping_sub")}({g.num()} as {ty});'
        if kind < 7: return f'h.{f} = {g.num()} as {ty};'
        if kind == 7: return f'h.a[({g.num()} & 3) as usize] = {g.num()};'
        if kind == 8: return g.pick('h.o = None;', 'h.o = Some(Box::new(i));', 'let old = h.o.take(); q ^= old.map_or(1, |b| *b & 7);', 'if let Some(b) = &mut h.o { **b = b.wrapping_add(i); }')
        if kind == 9: return g.pick('h.v.push(i);', 'h.v.pop();', 'h.v.clear();', 'if let Some(x) = h.v.last_mut() { *x = i; }', 'h.v = vec![i, q];')
        if kind == 10: return g.pick('h.s.push(\'x\');', 'h.s = format!("{i}");', 'h.s.clear();')
        if kind == 11: return g.pick('h.c.set(i);', 'h.c.set(h.c.get().wrapping_add(1));', 'h.t = !h.t;', 'h.f += 0.5;', 'h.f *= -1.5;', 'h.w = Some(i);', 'h.w = None;')
        if kind == 12: return g.pick('h.p = P { x: i, ..h.p };', 'h.p = P { x: q, y: i as i64, z: 9 };', 'h.a = [i; 5];', 'let w = h.p; h.p.x = w.y as i32;', 'std::mem::swap(&mut h.n, &mut h.p.x);', 'h.a.swap(0, 3);')
        if kind < 16: return f'q ^= {g.risk()};'
        if kind == 16: return f'h.{f} = h.{f}.wrapping_add({g.risk()} as {ty});'
        if kind == 17: return f'{{ let r = &mut h.{f}; *r = 5; q ^= {g.risk()}; *r = 6; }}'
        if kind == 18: return f'if {g.num()} % 3 == 1 {{ {g.step(deep + 1)} }} else {{ {g.step(deep + 1)} }}'
        return g.loop(deep + 1)
    def body(g, deep): return ' '.join(g.step(deep) for _ in range(g.r.randint(1, 4)))
    def loop(g, deep):
        r, n = g.r, g.r.randint(2, 6); b = g.body(deep)
        kind = r.randrange(11)
        if kind < 3: return f'for i in 0..{n} {{ {b} }}'
        if kind == 3: return f'{{ let mut i = 0; while i < {n} {{ i += 1; {b} }} }}'
        if kind == 4: return f'{{ let mut i = 0; loop {{ {b} i += 1; if i > {n} {{ break }} }} }}'
        if kind == 5: return f'for &i in a {{ {b} }}'
        if kind == 6: return f'for x in h.a.iter_mut() {{ *x = x.wrapping_add(1); q ^= {g.risk()}; *x ^= q; }}'
        if kind == 7: return f'for x in h.v.iter_mut() {{ *x = q; q ^= {g.risk()}; }}'
        f = r.choice(['n', 'p.x'])
        c = f'{{ h.{f} = h.{f}.wrapping_add(x); q ^= {g.risk()}; h.m += 1; '
        it = g.pick('a.iter().copied()', '(0..5)', 'a.to_vec().into_iter()', 'std::collections::VecDeque::from(a.to_vec()).into_iter()')
        if kind == 8: return f'q ^= {it}.{g.pick("any", "all")}(|x| {c} x == q }}) as i32;'
        if kind == 9: return f'q ^= {it}.{g.pick("find(|&x|", "position(|x|")} {c} x == q }}).map_or(1, |x| x as i32);'
        return g.pick(f'q ^= {it}.try_fold(0, |s: i32, x| {c} s.checked_add(x) }}).unwrap_or(3);', f'{it}.for_each(|x| {c} }});', f'q ^= {it}.map(|x| {c} x ^ q }}).fold(0, |s, x| s ^ x);')
    def program(g):
        out, calls = [HEAD], []
        for j in range(10):
            b, i, q = g.body(0) + ' ' + g.loop(0) + ' ' + g.body(0), 'let i = 2;', 'let mut q = 1;'
            hint = g.pick('', '#[inline(never)] ')
            kind = g.r.randrange(4)
            if kind == 0: out.append(f'{hint}fn f{j}(h: &mut H, k: &mut K, a: &[i32]) -> i32 {{ {i} {q} {b} q }}'); call = f'let mut h = new(); f{j}(&mut h, k, a)'
            elif kind == 1: out.append(f'impl H {{ {hint}fn f{j}(&mut self, k: &mut K, a: &[i32]) -> i32 {{ let h = self; {i} {q} {b} q }} }}'); call = g.pick(f'let mut h = Box::new(new()); h.f{j}(k, a)', f'let mut h = vec![new(), new()]; h[1].f{j}(k, a)', f'let h = RefCell::new(new()); h.borrow_mut().f{j}(k, a)')
            elif kind == 2: out.append(f'{hint}fn f{j}(mut h: H, k: &mut K, a: &[i32]) -> i32 {{ {i} {q} {b} q }}'); call = f'f{j}(new(), k, a)'
            else: call = f'let mut h = new(); {i} {q} {b} q'
            calls.append(f'{j} => {{ {call} }}')
        out.append('fn main() { let n: Vec<i32> = std::env::args().skip(1).map(|a| a.parse().unwrap()).collect(); let k = &mut K { left: n[1] }; let a: &[i32] = &[3, 1, 4, 1, 5]; let r = match n[0] { ' + ' '.join(calls) + ' _ => 0 }; println!("end {r}"); }')
        return '\n'.join(out)

def run(c):
    try: p = subprocess.run(c, capture_output=True, text=True, errors='replace', timeout=20)
    except subprocess.TimeoutExpired: return 'timeout', '', ''
    return p.returncode, p.stdout, p.stderr
def one(seed):
    d = tempfile.mkdtemp(prefix='loops'); src = d + '/p.rs'; open(src, 'w').write(Gen(seed).program())
    try:
        r = run(['rustc', '--edition', '2024', '-Awarnings', src, '-o', d + '/r'])
        if r[0]: return seed, 'invalid', r[2].strip().split('\n')[0]
        for mode in ([], ['--release']):
            p = run([PON, 'build', '--no-daemon', *mode, src, '-o', d + '/p'])
            if p[0]: return seed, 'refused', (p[1] + p[2]).strip().split('\n')[0][:200]
            for j in range(10):
                for step in (1, 2, 3, 4, 6, 9, 14, 1000000):
                    a, b = run([d + '/r', str(j), str(step)])[:2], run([d + '/p', str(j), str(step)])[:2]
                    if a != b:
                        shutil.copy(src, f'/tmp/loops{seed}.rs'); return seed, 'WRONG', f'{mode} {j} {step} /tmp/loops{seed}.rs\n  rustc {a}\n  pon   {b}'
        return seed, 'ok', ''
    finally: shutil.rmtree(d)

if __name__ == '__main__':
    PON = os.path.abspath(sys.argv[1]); lo, hi = (int(x) for x in sys.argv[2:4]) if len(sys.argv) > 3 else (0, 20)
    count = {}
    with ThreadPoolExecutor(4) as e:
        for seed, kind, text in e.map(one, range(lo, hi)):
            count[kind] = count.get(kind, 0) + 1
            if kind != 'ok': print(seed, kind, text, flush=True)
    print(count); sys.exit('WRONG' in count)
