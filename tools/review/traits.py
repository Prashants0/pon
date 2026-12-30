"""traits.py SEED COUNT JOBS RUSTC(0/1) OLD NEW [ASSERTING]: random programs about traits implemented by hand for `dyn`, `Box` and
some lifetimes. OLD and NEW must say the same, byte for byte; each function is one line, whose errors are compared with rustc's."""
import sys, os, re, random, subprocess as sp, tempfile, collections
from concurrent.futures import ThreadPoolExecutor
if __name__ == '__main__': seed, count, jobs, judge = map(int, sys.argv[1:5]); pons = [os.path.abspath(p) for p in sys.argv[5:]]
D = tempfile.mkdtemp(prefix='traits'); tally = collections.Counter()
FNS = {'Clone': 'fn clone(&self) -> Self { %s }', 'PartialEq': 'fn eq(&self, _o: &Self) -> bool { true }', 'PartialOrd': 'fn partial_cmp(&self, _o: &Self) -> Option<std::cmp::Ordering> { None }',
       'Debug': 'fn fmt(&self, f: &mut std::fmt::Formatter<\'_>) -> std::fmt::Result { f.write_str("x") }', 'Default': 'fn default() -> Self { %s }', 'Hash': 'fn hash<H: std::hash::Hasher>(&self, _h: &mut H) {}'}
PATH = {'Debug': 'std::fmt::Debug', 'Hash': 'std::hash::Hash'}
ALL = ['Clone', 'PartialEq', 'Debug', 'Hash']
def program(r):
    o = ['trait Tr { fn n(&self) -> i32 { 1 } }', 'trait Gt<X> { fn g(&self, x: X) -> i32 { 2 } }', 'impl Tr for i32 {}', 'impl Tr for String {}', 'impl<X: Clone> Gt<X> for i32 {}', 'impl<T: Tr> Tr for Vec<T> {}']
    def hand(k, gen, ty, make, where=''):
        test = '#[cfg(test)] ' if r.random() < .06 else ''
        o.append(f'{test}impl{gen} {PATH.get(k, k)} for {ty} {where} {{ {FNS[k].replace("%s", make)} }}')
    def many(gen, shorts, p=.5):
        """For each trait: derived, by hand for all, or for some."""
        d = []
        for k in ALL:
            x = r.random()
            if x < .3: d.append(k)
            elif x < .3 + p:
                gen_, ty, make, where = r.choice(shorts); hand(k, gen_, ty, make, where)
                if ty == 'P<i32>' and r.random() < .5: hand(k, "<'a>", "P<&'a i32>", 'P(self.0)')
        if 'PartialOrd' in d and 'PartialEq' not in d: d.remove('PartialOrd')
        return '#[derive(' + ', '.join(d) + ')] ' if d else ''
    d = many('', [("<'a>", "R<'a>", 'R(self.0)', '')] * 30 + [('', "R<'static>", 'R(self.0)', '')]); o.append(d + "struct R<'a>(&'a i32);"); o.append("impl<'a> Tr for R<'a> {}")
    d = many('', [('<T: Clone>', 'P<T>', 'P(self.0.clone())', ''), ('', 'P<i32>', 'P(self.0)', ''), ('<T: Tr + Clone>', 'P<T>', 'P(self.0.clone())', ''), ('<T>', 'P<T>', 'P(self.0.clone())', 'where T: Clone, Vec<T>: Tr'), ("<'a>", "P<&'a i32>", 'P(self.0)', '')] * 6 + [("<T: Clone + 'static>", 'P<T>', 'P(self.0.clone())', '')] + [('', "P<&'static i32>", 'P(self.0)', '')]); o.append(d + 'struct P<T>(T);'); o.append('impl<T: Tr> Tr for P<T> {}')
    d = many('', [('', 'E', 'E::A', ''), ('', 'E', 'E::A', '')]); o.append(d + 'enum E { A, B(i32), C { x: Box<E> } }'); o.append('impl Tr for E {}')
    # A type that has itself in it.
    d = many('', [('<T: Clone>', 'N<T>', 'N(self.0.clone(), None)', ''), ('<T>', 'N<T>', 'N(self.0.clone(), None)', 'where T: Clone, P<T>: Clone'), ('<T: Clone>', 'N<T>', 'N(self.0.clone(), None)', ''), ("<'a>", "N<&'a i32>", 'N(self.0, None)', ''), ("<T: Clone + 'static>", 'N<T>', 'N(self.0.clone(), None)', '')] * 6 + [('', "N<&'static i32>", 'N(self.0, None)', '')]); o.append(d + 'struct N<T>(T, Option<Box<N<T>>>);')
    for k in ALL:
        if k != 'Clone' and r.random() < .35: g, t = r.choice([('', 'dyn Tr'), ("<'a>", "dyn Tr + 'a"), *([('', "dyn Tr + 'static")] if r.random() < .1 else []), ('<X>', 'dyn Gt<X>'), ('', 'dyn Gt<i32>')]); hand(k, g, f'({t})' if '+' in t else t, '')
        if k == 'Clone' and r.random() < .5: g, t = r.choice([('', 'Box<dyn Tr>'), ("<'a>", "Box<dyn Tr + 'a>"), ('', 'Box<dyn Gt<i32>>')]); hand(k, g, t, 'Box::new(1)')
    o.append(("" if r.random() < .75 else "#[derive(" + r.choice(['Clone', 'PartialEq', 'Debug']) + ")] ") + "struct W<'a> { r: R<'a>, p: P<i32> }")
    o.append("#[derive(" + r.choice(['Clone', 'PartialEq', 'Debug']) + ")] struct B<'a> { b: Box<dyn Tr + 'a> }" if r.random() < .15 else "struct B<'a> { b: Box<dyn Tr + 'a> }")
    o.append("mod hid { use super::*; pub struct H(i32); " + ''.join(r.choice(['', f'impl Clone for H {{ fn clone(&self) -> Self {{ H(1) }} }} ', 'impl PartialEq for H { fn eq(&self, _o: &H) -> bool { true } } ']) for _ in range(1)) + "pub fn h() -> H { H(2) } pub fn some() -> impl Clone + PartialEq { P(3).0 } trait Un { fn u(&self) -> i32 { 1 } } impl Un for i32 {} }")
    o += ['fn cl<T: Clone>(x: &T) -> T { x.clone() }', 'fn eq<T: PartialEq + ?Sized>(x: &T, y: &T) -> bool { x == y }', 'fn sh<T: std::fmt::Debug + ?Sized>(x: &T) -> String { format!("{x:?}") }', 'fn hf(f: for<\'x> fn(&\'x i32) -> R<\'x>) {}', "fn st<T: Clone + 'static>(x: T) {}"]
    fn = len(o)
    def value(short):
        """An expression, whether it borrows `l`."""
        l = '&l' if short else '&7'
        return r.choice([f'R({l})', f'P({l})', f'P(R({l}))', 'P(4)', 'P(String::new())', 'E::B(1)', 'E::A', f'N({l}, None)', 'N(3, None)', f'W {{ r: R({l}), p: P(1) }}', f'B {{ b: Box::new(R({l})) }}', 'hid::h()', 'hid::some()',
            f'(Box::new(R({l})) as Box<dyn Tr + \'_>)', '(Box::new(5) as Box<dyn Tr>)', '(Box::new(5) as Box<dyn Gt<i32>>)', f'Some(R({l}))', f'vec![R({l})]', f'(R({l}), 1)', f'[P(R({l})), P(R(&8))]', f'std::rc::Rc::new(P({l}))', f'Ok::<R, E>(R({l}))', 'P(Box::new(5) as Box<dyn Tr>)', f'P(P(P({l})))', f'(|| R({l}))()'])
    def body():
        s = r.random() < .6; v = value(s); a = f'let l = 5; let a = {v}; '
        return a + r.choice(['let b = a.clone();', 'let b = cl(&a);', 'let b = a == a;', 'let b = eq(&a, &a);', 'let b = format!("{:?}", a);', 'let b = sh(&a);', 'let b = vec![a; 3];', 'let b = a < a;', 'let b = (&a).clone(); drop(b);',
            'let mut v = Vec::new(); let w = v.clone(); v.push(a);', 'let mut v = None; let same = v == v; v = Some(a);', 'let f = |x: &_| cl(x); let b = f(&a);', 'let b = Some(&a).cloned();', 'let b = [&a].iter().map(|x| (*x).clone()).collect::<Vec<_>>();',
            'let b = Some(a); let c = b.clone().or(b);', 'st(a);', 'let b = assert_eq!(a, a);', 'let b = vec![a].contains(&' + v + ');', 'let mut s = std::collections::HashSet::new(); let c = s.len(); s.insert(a);', 'let b: Box<dyn std::fmt::Debug + \'_> = Box::new(a);', 'let b: &dyn Tr = &a; let c = b == b;', 'let b: &dyn Tr = &a; let c = sh(b);'])
    for i in range(r.randint(6, 14)):
        x = r.random()
        if x < .65: o.append(f'fn f{i}() {{ {body()} }}')
        else:
            ty = r.choice(['P<T>', 'N<T>', 'Vec<P<T>>', 'Option<T>', "(R<'a>, T)", "R<'a>", "B<'a>", "Box<dyn Tr + 'a>", "P<R<'a>>", "P<&'a i32>", "N<&'a i32>", "W<'a>"])
            bound = r.choice(['', 'T: Clone', 'T: Clone + Tr', 'T: PartialEq', 'T: Copy + PartialEq + std::fmt::Debug', *([f'{ty}: Clone', f'{ty}: PartialEq'] if "'a" not in ty else []), "for<'x> R<'x>: Clone", 'P<T>: Clone', "T: 'static + Clone"])
            o.append(f"fn f{i}<'a, T>(x: &{ty}, y: &'a i32, t: &T) where {bound} {{ " + r.choice(['let c = x.clone(); drop(c);', 'let c = cl(x);', 'let c = x == x;', 'let c = eq(x, x);', 'let c = sh(x);', 'let c = vec![t.clone(); 2];', 'let c = P(t.clone()).clone();', 'let c = R(y).clone();', 'let c = P(R(y)) == P(R(y));', 'let f = |q: &T| q.clone(); let c = f(t);']) + ' }')
    o.append('fn main() {}')
    return '\n'.join(o) + '\n', fn
def lines(text): return {int(m) for m in re.findall(r'(?:^|\n)\s*(?:-->|at)?\s*\S*\.rs:(\d+):\d+', text)}
def one(i):
    r = random.Random(seed * 1000003 + i); t, fn = program(r); f = f'{D}/t{i}.rs'; open(f, 'w').write(t)
    said = []
    for p in pons:
        try: q = sp.run([p, 'check', '--no-daemon', f], capture_output=True, timeout=60); said.append((q.returncode, (q.stdout + q.stderr).decode('utf8', 'replace')))
        except sp.TimeoutExpired: said.append(('no end', ''))
    keep = False; out = []
    if len(set(said)) > 1: keep = True; out.append(f'DIFFERENT {f}: ' + ' | '.join(str(s)[:300] for s in said)); tally['different'] += 1
    if any(s[0] not in (0, 1) for s in said) or any('internal' in s[1] or 'panicked' in s[1] for s in said): keep = True; tally['crash'] += 1; out.append(f'CRASH {f} {str(said)[:600]}')
    tally['accepted' if said[0][0] == 0 else 'refused'] += 1
    if judge:
        q = sp.run(['rustc', '--edition', '2024', '-Awarnings', '--emit=metadata', '--error-format=short', '-o', f + '.m', f], capture_output=True, text=True); os.path.exists(f + '.m') and os.remove(f + '.m')
        errs = [(int(m[1]), m[2], m[3]) for m in re.finditer(r'\.rs:(\d+):\d+: error(\[E\d+\])?:? ?(.*)', q.stderr)]
        theirs = {}; [theirs.setdefault(a, (b, c)) for a, b, c in errs]
        ours = {}
        for m in re.finditer(r'error\[([\w-]+)\]: (.*)\n(?:.*\n){0,3}?\s*-->\s*\S+?:(\d+)', said[0][1]): ours.setdefault(int(m[3]), (m[1], m[2]))
        # An error in what is declared can hide others, so then only the whole is compared.
        if os.environ.get('WHY') and theirs: a = min(theirs); out.append(f'WHY {theirs[a]} | {t.splitlines()[a-1][:200]}')
        if os.environ.get('WHY') and ours: a = min(ours); out.append(f'WHYPON {ours[a]} | {t.splitlines()[a-1][:200]}')
        if any(a <= fn for a in theirs) or any(a <= fn for a in ours):
            tally['wrong declarations'] += 1
            if not theirs and said[0][0] and not all(v[0] == 'unsupported' for v in ours.values()): out.append(f'REFUSED {f} {list(ours.items())[:2]}'); tally['refused though valid'] += 1; keep = True
            if theirs and said[0][0] == 0: out.append(f'ACCEPTED {f} {list(theirs.items())[:2]}'); tally['accepted though wrong'] += 1; keep = True
        else:
            for a in range(fn + 1, t.count('\n') + 1):
                x, y = a in theirs, a in ours; tally['functions ' + ('both refuse' if x and y else 'both accept' if not x and not y else 'only rustc refuses' if x else 'only Pon refuses')] += 1
                if x != y and not (y and ours[a][0] == 'unsupported'): keep = True; out.append(f'{"ONLY RUSTC" if x else "ONLY PON"} {f}:{a} {theirs.get(a) or ours.get(a)} {t.splitlines()[a-1][:260]}')
    if not keep: os.remove(f)
    return out
if __name__ == '__main__':
  with ThreadPoolExecutor(jobs) as pool:
      for o in pool.map(one, range(count)):
          for l in o: print(l, flush=True)
  print(dict(tally), D)
  sys.exit(tally['different'] + tally['crash'] > 0)
