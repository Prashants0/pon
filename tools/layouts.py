"""layouts.py TOVI [SEED] [COUNT] [WORKERS]: random nested types whose values are made, matched, changed through `&mut`, replaced,
taken, moved in parts, compared, copied and dropped, also in constants and statics. Tovi must do what rustc does, in both modes.
From seed 1000000 on: more numbers beside bools in enums of other numbers, lists of up to usize::MAX elements without size, and types
that are nested deeply. From 3000000 on: also bools, chars, bytes and options of them where another variant has an address or a length.
What differs stays in the folder that is printed at the end. With TOVI_RUSTC_ANSWERS=FOLDER what rustc's programs print is kept there."""
import hashlib, json, os, random, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

TOVI = os.path.abspath(sys.argv[1])
SEED, COUNT, WORKERS = (int(sys.argv[i]) if len(sys.argv) > i else d for i, d in ((2, 1), (3, 12), (4, 2)))
HEAD = '''use std::rc::Rc; use std::collections::{BTreeMap, HashMap};
#[derive(Debug, Clone, PartialEq, PartialOrd)] struct D(u32);
impl Drop for D { fn drop(&mut self) { println!("-{}", self.0); } }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum K { A, B, C }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum Far { P = -3, Q = 700, R = 5 }
#[derive(Debug, Clone, PartialEq, PartialOrd)] struct Unit;
#[inline(never)] fn same<T>(x: T) -> T { x }
#[inline(never)] fn pick<T>(c: bool, a: T, b: T) -> T { if c { a } else { b } }
static N1: u32 = 77; static N2: u32 = 78;
'''
class Gen:
    def __init__(g, seed): g.r = random.Random(seed); g.PLAIN = g.NUMBERS if seed % 3 == 0 else g.PLAIN; g.decls = []; g.kinds = {}; g.out = [HEAD]; g.n = 0
    # A type is a tuple: ('u8',) or ('Option', T) or ('Tuple', [T..]) or ('Array', T, n) or ('Name', name, ..)
    def text(g, t):
        k = t[0]
        if k == 'Tuple': return '(' + ''.join(g.text(x) + ', ' for x in t[1]) + ')'
        if k == 'Array': return f'[{g.text(t[1])}; {t[2]}]'
        if k == 'Result': return f'Result<{g.text(t[1])}, {g.text(t[2])}>'
        if k in ('Option', 'Box', 'Vec', 'Rc'): return f'{k}<{g.text(t[1])}>'
        if k == 'Name': return t[1]
        return k
    PLAIN = ['bool'] * 4 + ['char', 'u8', 'u8', 'u16', 'u32', 'u64', 'i64', 'f64', 'f32', 'i128', '()', 'K', 'K', 'Far', "&'static u32", "&'static str", 'Unit', 'i16']
    # Small enums of these have different scalars at the same bytes, and are in registers all the same.
    NUMBERS = ['u8', 'u16', 'u32', 'u32', 'i32', 'u64', 'i64', 'i64', 'f64', 'f64', 'f32', 'i16', 'i8', 'char', 'bool']
    OWN = ['String', 'String', 'D', 'D']
    def type(g, depth, own):
        r = g.r
        if depth == 0 or r.random() < .3: return (r.choice(g.OWN) if own and r.random() < .35 else r.choice(g.PLAIN),)
        k = r.random()
        sub = lambda: g.type(depth - 1, own)
        if k < .33: return ('Option', sub())
        if k < .42: return ('Result', sub(), sub())
        if k < .54: return ('Tuple', [sub() for _ in range(r.randint(1, 3))])
        if k < .60: return ('Array', sub(), r.randint(1, 3))
        if own and k < .72: return (r.choice(['Box', 'Box', 'Vec', 'Rc']), sub())
        names = [d for d in g.decls if own or not g.owns(d)]
        return r.choice(names) if names else ('bool',)
    def owns(g, t):
        if t[0] in ('String', 'D', 'Box', 'Vec', 'Rc'): return True
        if t[0] == 'Name': return any(g.owns(f) for _, fs in t[2] for f in fs)
        return any(g.owns(x) for y in t[1:] for x in (y if isinstance(y, list) else [y]) if isinstance(x, tuple))
    def has(g, t, *names):
        if t[0] in names: return True
        if t[0] == 'Name': return any(g.has(f, *names) for _, fs in t[2] for f in fs)
        return any(g.has(x, *names) for y in t[1:] for x in (y if isinstance(y, list) else [y]) if isinstance(x, tuple))
    def declare(g):
        r, i = g.r, len(g.decls)
        own = r.random() < .55
        if r.random() < .3: name, ways = f'S{i}', [(None, [g.type(2, own) for _ in range(r.randint(1, 4))])]
        else: name, ways = f'E{i}', [(f'V{j}', [] if r.random() < .35 else [g.type(2, own) for _ in range(r.randint(1, 3))]) for j in range(r.randint(1, 5))]
        t = ('Name', name, ways)
        copy = '' if g.owns(t) or g.has(t, 'Unit') else 'Copy, '
        # Nothing with a copy of its own in something that is not one.
        if copy and any(d in str(t) for d in [f"'{x[1]}'" for x in g.decls if not g.copies(x)]): copy = ''
        g.kinds[name] = bool(copy)
        body = f'struct {name}({", ".join(map(g.text, ways[0][1]))});' if ways[0][0] is None else f'enum {name} {{ ' + ', '.join(w + (f'({", ".join(map(g.text, fs))})' if fs else '') for w, fs in ways) + ' }'
        g.out.append(f'#[derive(Debug, Clone, {copy}PartialEq, PartialOrd)] {body}\n')
        g.decls.append(t)
        # Look at everything, and change every number in it.
        for how, sign, sep in (('look', 'x: &{0}, h: &mut u64', ''), ('poke', 'x: &mut {0}', '')):
            g.out.append(f'fn {how}_{name}({sign.format(name)}) {{ match x {{ ' + ' '.join(f'{name}{"::" + w if w else ""}{g.names(fs)} => {{ {" ".join(getattr(g, how)(f, f"a{j}") for j, f in enumerate(fs))} }}' for w, fs in ways) + ' } }\n')
    def copies(g, t): return g.kinds.get(t[1], True)
    def names(g, fs, by=''): return f'({", ".join(f"{by}a{j}" for j in range(len(fs)))})' if fs else ''
    def var(g): g.n += 1; return f'v{g.n}'
    # Statements about the reference `x` to a value of type `t`.
    def look(g, t, x):
        k = t[0]
        add = lambda e: f'*h = h.wrapping_mul(31).wrapping_add({e});'
        if k == 'bool': return add(f'*{x} as u64')
        if k in ('char', 'K', 'Far', 'u8', 'u16', 'u32', 'u64', 'i64', 'i16', 'i128', 'i8', 'i32'): return add(f'*{x} as i64 as u64' if k != 'char' else f'*{x} as u64')
        if k in ('f64', 'f32'): return add(f'(*{x} * 4.0) as i64 as u64')
        if k == "&'static u32": return add(f'**{x} as u64')
        if k in ('String', "&'static str"): return add(f'{x}.len() as u64')
        if k == 'D': return add(f'{x}.0 as u64')
        if k in ('()', 'Unit'): return ''
        if k == 'Name': return f'look_{t[1]}({x}, h);'
        y = g.var()
        if k == 'Option': return f'if let Some({y}) = {x} {{ {g.look(t[1], y)} }} else {{ {add("3")} }}'
        if k == 'Result': return f'match {x} {{ Ok({y}) => {{ {g.look(t[1], y)} }} Err({y}) => {{ {add("5")} {g.look(t[2], y)} }} }}'
        if k == 'Tuple': return ''.join(f'{{ let {y} = &{x}.{i}; {g.look(f, y)} }} ' for i, f in enumerate(t[1]))
        if k in ('Box', 'Rc'): return f'{{ let {y} = &**{x}; {g.look(t[1], y)} }}'
        return f'for {y} in {x}.iter() {{ {g.look(t[1], y)} }}'
    def poke(g, t, x):
        k = t[0]
        if k == 'bool': return f'*{x} = !*{x};'
        if k == 'char': return f"*{x} = if *{x} == 'a' {{ '\\u{{10FFFF}}' }} else {{ 'a' }};"
        if k == 'K': return f'*{x} = match *{x} {{ K::A => K::B, K::B => K::C, K::C => K::A }};'
        if k == 'Far': return f'*{x} = match *{x} {{ Far::P => Far::Q, Far::Q => Far::R, Far::R => Far::P }};'
        if k in ('u8', 'u16', 'u32', 'u64', 'i64', 'i16', 'i128', 'i8', 'i32'): return f'*{x} = !*{x};'
        if k in ('f64', 'f32'): return f'*{x} += 0.5;'
        if k == "&'static u32": return f'*{x} = &N2;'
        if k == "&'static str": return f'*{x} = &{x}[..{x}.len() / 2];'
        if k == 'String': return g.r.choice([f"{x}.push('p');", f'{x}.clear();', f'*{x} = String::new();'])
        if k == 'D': return f'{x}.0 += 1000;'
        if k in ('()', 'Unit', 'Rc'): return ''
        if k == 'Name': return f'poke_{t[1]}({x});'
        y = g.var()
        if k == 'Option':
            # What is there may also go away, and come back.
            how = g.r.randint(0, 3 - t[1][0].startswith('&'))
            if how == 0: return f'if let Some({y}) = {x} {{ {g.poke(t[1], y)} }} else {{ *{x} = {g.value(t)}; }}'
            if how == 1: return f'if {x}.is_some() {{ let {y} = {x}.take(); }} else {{ *{x} = Some({g.value(t[1])}); }}'
            if how == 2: return f'let {y} = {x}.replace({g.value(t[1])}); drop({y});'
            return f'if let Some({y}) = {x}.as_mut() {{ {g.poke(t[1], y)} }}'
        if k == 'Result': return f'match {x} {{ Ok({y}) => {{ {g.poke(t[1], y)} }} Err({y}) => {{ {g.poke(t[2], y)} }} }}'
        if k == 'Tuple': return ''.join(f'{{ let {y} = &mut {x}.{i}; {g.poke(f, y)} }} ' for i, f in enumerate(t[1]))
        if k == 'Box': return f'{{ let {y} = &mut **{x}; {g.poke(t[1], y)} }}'
        return f'for {y} in {x}.iter_mut() {{ {g.poke(t[1], y)} }}'
    def value(g, t):
        r, k = g.r, t[0]
        if k == 'bool': return r.choice(['true', 'false'])
        if k == 'char': return r.choice(["'a'", "'\\0'", "'\\u{10FFFF}'", "'\\u{D7FF}'"])
        if k in ('K', 'Far'): return f'{k}::{r.choice("ABC" if k == "K" else "PQR")}'
        if k in ('u8', 'u16', 'u32', 'u64'): return r.choice(['0', '1', '2', '3', str(2 ** int(k[1:]) - 1), str(2 ** (int(k[1:]) - 1))])
        if k in ('i64', 'i16', 'i128', 'i8', 'i32'): return r.choice(['0', '1', '-1', '-65', f'{k}::MIN', f'{k}::MAX'])
        if k in ('f64', 'f32'): return r.choice(['0.0', '-1.5', '2.25', '100.0'])
        if k == "&'static u32": return r.choice(['&5', '&N1'])
        if k == "&'static str": return r.choice(['""', '"x"', '"some"'])
        if k == 'String': return r.choice(['String::new()', '"s".to_string()', 'String::from("text")'])
        if k == 'D': g.n += 1; return f'D({g.n})'
        if k == '()': return '()'
        if k == 'Unit': return 'Unit'
        if k == 'Option': return 'None' if r.random() < .4 else f'Some({g.value(t[1])})'
        if k == 'Result': return f'Ok({g.value(t[1])})' if r.random() < .5 else f'Err({g.value(t[2])})'
        if k == 'Tuple': return '(' + ''.join(g.value(x) + ', ' for x in t[1]) + ')'
        if k == 'Array': return '[' + ', '.join(g.value(t[1]) for _ in range(t[2])) + ']'
        if k == 'Vec': return 'vec![' + ', '.join(g.value(t[1]) for _ in range(r.randint(0, 2))) + ']'
        if k in ('Box', 'Rc'): return f'{k}::new({g.value(t[1])})'
        w, fs = r.choice(t[2])
        return t[1] + (f'::{w}' if w else '') + (f'({", ".join(map(g.value, fs))})' if fs else '')
    # Take a value apart: some of what is in it moves out, the rest stays and goes away.
    def apart(g, t, x, depth=0):
        r, k = g.r, t[0]
        if depth > 3 or r.random() < .15: return f'let moved = {x}; println!("m {{:?}}", moved);'
        y = g.var()
        if k == 'Option': return f'if let Some({y}) = {x} {{ {g.apart(t[1], y, depth + 1)} }} else {{ println!("none"); }}'
        if k == 'Result': return f'match {x} {{ Ok({y}) => {{ {g.apart(t[1], y, depth + 1)} }} Err(e) => println!("e {{:?}}", e) }}'
        if k == 'Tuple' or k == 'Name':
            arms, all = [], [(None, t[1])] if k == 'Tuple' else t[2]
            for w, fs in all:
                names = [r.choice(['_', f'{y}_{j}', f'{y}_{j}', f'ref {y}_{j}']) for j in range(len(fs))]
                path = '' if k == 'Tuple' else t[1] + (f'::{w}' if w else '')
                show = ' '.join(f'println!("{j} {{:?}}", {n.replace("ref ", "")});' for j, n in enumerate(names) if n != '_')
                arms.append(f'{path}{"(" + "".join(n + ", " for n in names) + ")" if fs else ""} => {{ {show} }}')
            return f'match {x} {{ {" ".join(arms)} }} println!("apart");'
        if k == 'Box': return f'let {y} = *{x}; {g.apart(t[1], y, depth + 1)}'
        return f'println!("{{:?}}", {x});'
    def test(g, i):
        t = g.type(3, True) if g.r.random() < .5 else g.r.choice(g.decls)
        if t[0][0] == '&': t = ('Option', t)
        T, v = g.text(t), lambda: g.value(t)
        fixed = not g.has(t, 'String', 'D', 'Box', 'Vec', 'Rc')
        o = [f'struct P{i} {{ x: u8, t: {T}, y: u16, z: bool, more: [Option<{T}>; 2] }}\n']
        if fixed: o.append(f'static T{i}: [{T}; 2] = [{v()}, {v()}]; const C{i}: (u8, Option<{T}>, u8) = (1, Some({v()}), 2);\n')
        o.append(f'#[inline(never)] fn change{i}(x: &mut {T}, h: &mut u64) {{ {{ let x = &*x; {g.look(t, "x")} }} {g.poke(t, "x")} }}\n')
        o.append(f'#[inline(never)] fn maybe{i}(n: u32) -> Option<{T}> {{ if n % 2 == 0 {{ None }} else {{ Some({v()}) }} }}\n')
        o.append(f'fn first{i}(n: u32) -> Option<{T}> {{ let x = maybe{i}(n)?; Some(x) }}\n')
        o.append(f'fn test{i}() {{ println!("test {i}"); let mut h = 1u64; let mut a: {T} = {v()}; let b: {T} = same({v()});\n')
        o.append('  println!("{:?} {:?} {} {} {:?}", a, b, a == b, a != a.clone(), a.partial_cmp(&b));\n')
        o.append(f'  for _ in 0..3 {{ change{i}(&mut a, &mut h); println!("{{h}} {{:?}}", a); }}\n')
        o.append(f'  let mut p = P{i} {{ x: 255, t: {v()}, y: 65535, z: true, more: [{v()} , {v()}].map(Some) }};\n')
        o.append(f'  p.more[1] = None; change{i}(&mut p.t, &mut h); if let Some(m) = &mut p.more[0] {{ change{i}(m, &mut h); }}\n')
        o.append('  println!("{} {} {} {:?} {:?} {}", p.x, p.y, p.z, p.t, p.more, p.more[0] == p.more[1]);\n')
        o.append('  let old = std::mem::replace(&mut p.more[0], None); println!("{:?} {:?}", old, p.more[0].is_none()); p.more.swap(0, 1);\n')
        o.append(f'  let mut list = vec![maybe{i}(1), maybe{i}(2), Some(a.clone()), first{i}(3), first{i}(4)]; list.swap(0, 1);\n')
        o.append('  println!("{:?} {}", list, list.iter().filter(|x| x.is_some()).count()); let last = list.remove(2); list.truncate(3); println!("{:?} {:?}", last, list);\n')
        o.append(f'  let nested: Option<Option<{T}>> = pick(h % 2 == 0, Some(None), Some(maybe{i}(1))); println!("{{:?}} {{}}", nested, nested == Some(None));\n')
        o.append(f'  let mut late: Option<{T}>; if h % 3 == 0 {{ late = first{i}(1); }} else {{ late = None; }} println!("{{:?}}", late.take()); println!("{{:?}}", late); late.insert({v()}); println!("{{:?}} {{:?}}", late.replace({v()}), late.is_none());\n')
        o.append(f'  #[derive(Default)] struct Usual{i} {{ a: Option<{T}>, b: (u8, Option<bool>), c: [Option<{T}>; 2], d: Option<char> }} let mut u = Usual{i}::default(); println!("{{:?}} {{:?}} {{:?}} {{:?}}", u.a, u.b, u.c, u.d);\n')
        o.append(f'  u.c[1] = Some({v()}); println!("{{:?}}", u.c[1].as_ref()); println!("{{:?}}", std::mem::take(&mut u.c[1])); println!("{{}}", u.c[1].as_ref().is_some());\n')
        o.append(f'  let mut few: Result<{T}, (u16, bool)> = pick(h % 2 == 0, Ok({v()}), Err((3, true))); if let Err(e) = few.as_mut() {{ e.1 = false; }} println!("{{:?}} {{:?}} {{:?}}", few.as_ref(), few.is_err(), few.as_ref().ok()); println!("{{:?}}", few.err());\n')
        o.append(f'  let mut map: BTreeMap<u8, {T}> = BTreeMap::new(); map.insert(2, {v()}); map.insert(1, {v()}); if let Some(m) = map.get_mut(&1) {{ change{i}(m, &mut h); }}\n')
        o.append(f'  println!("{{:?}} {{:?}}", map.get(&2), map.get(&3)); println!("{{:?}}", map.insert(1, {v()})); let gone = map.remove(&2); println!("{{:?}} {{:?}} {{:?}}", gone, map.remove(&2).is_none(), map.pop_first());\n')
        o.append(f'  let mut hash: HashMap<u32, (Option<{T}>, bool)> = HashMap::new(); hash.insert(7, (maybe{i}(1), true)); hash.entry(8).or_insert((None, false)).1 = true; println!("{{:?}} {{:?}}", hash.get(&7), hash.get(&8)); println!("{{:?}} {{:?}}", hash.remove(&9), hash.remove(&7));\n')
        o.append(f'  let make = |n: u32| -> Result<Option<{T}>, u8> {{ if n == 0 {{ Err(9) }} else {{ Ok(maybe{i}(n)) }} }}; println!("{{:?}} {{:?}} {{:?}}", make(0), make(1), make(2));\n')
        o.append(f'  let far: Box<dyn Fn(u32) -> Option<{T}>> = Box::new(|n| if n == 0 {{ None }} else {{ maybe{i}(n) }}); println!("{{:?}} {{:?}}", far(0), far(3).map(|x| (x, 5u8)));\n')
        o.append(f'  match (maybe{i}(1), maybe{i}(h as u32 % 4)) {{ (Some(x), None) => println!("one {{:?}}", x), (Some(x), Some(y)) => println!("two {{:?}} {{}}", x, x == y), _ => println!("none") }}\n')
        o.append(f'  let mut pile = vec![(1u8, maybe{i}(1)), (2, None), (3, maybe{i}(3))]; while let Some((n, x)) = pile.pop() {{ let Some(x) = x else {{ println!("{{n}} no"); continue }}; println!("{{n}} {{:?}}", x); if n == 3 {{ pile[0].1.take(); }} }}\n')
        o.append(f'  let many: Vec<{T}> = (0..5u32).filter_map(maybe{i}).collect(); println!("{{:?}} {{:?}} {{:?}}", many.first(), many.iter().rev().nth(1), many.get(7)); let both: Option<Vec<{T}>> = (0..3u32).map(maybe{i}).collect(); println!("{{:?}}", both);\n')
        if fixed: o.append(f'  println!("{{:?}} {{:?}} {{}}", T{i}, C{i}, Some(T{i}[0].clone()) == C{i}.1); let mut s = T{i}[1].clone(); change{i}(&mut s, &mut h); println!("{{:?}} {{h}}", s);\n')
        o.append(f'  {{ let whole: {T} = {v()}; {g.apart(t, "whole")} }} {{ let whole = Some((a, 7u8, b)); if let Some((x, n, _)) = whole {{ println!("{{:?}} {{n}}", x); }} println!("end"); }}\n}}\n')
        g.out += o
    def extra(g): return ''
    def program(g):
        for _ in range(g.r.randint(4, 9)): g.declare()
        n = 6
        for i in range(n): g.test(i)
        g.out.append('fn main() { ' + ' '.join(f'test{i}();' for i in range(n)) + g.extra() + ' }\n')
        return ''.join(g.out)

MORE = '''#[inline(never)] fn yes(n: u32, k: u32) -> bool { (n * 5 + k * 3) % 7 < 3 }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] struct Nb { x: u32, b: bool }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] struct Bn(bool, i64);
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] struct Bf(f32, bool, u8);
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum Mix { A(Nb), B(f32), C }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum Len { N(usize), I(i64), F(f64), T(&'static str), Z }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum Num { I(i64), N(usize), T(&'static str), Z }
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum Wid { W(i32), N(usize), T(&'static str), Z }
static MANY: [(); usize::MAX] = [(); usize::MAX]; const UNIT: Unit = Unit; static UNITS: [Unit; usize::MAX] = [UNIT; usize::MAX];
#[derive(Clone)] struct Lv(Vec<()>); #[derive(Clone, Copy)] struct Ls(&'static [()]); #[derive(Clone, Copy)] struct Lu(&'static [Unit]); #[derive(Clone)] struct Lb(Box<[()]>);
''' + ''.join('''impl std::fmt::Debug for @ { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "@:{}", self.0.len()) } }
impl PartialEq for @ { fn eq(&self, o: &@) -> bool { self.0.len() == o.0.len() } }
impl PartialOrd for @ { fn partial_cmp(&self, o: &@) -> Option<std::cmp::Ordering> { self.0.len().partial_cmp(&o.0.len()) } }
'''.replace('@', t) for t in ('Lv', 'Ls', 'Lu', 'Lb'))
class More(Gen):
    LONG = {'Lv': 'Lv(vec![(); {}])', 'Ls': 'Ls(&MANY[..{}])', 'Lu': 'Lu(&UNITS[..{}])', 'Lb': 'Lb(vec![(); {}].into())'}
    FEW = {'Nb': 'Nb {{ x: {}, b: {} }}', 'Bn': 'Bn({1}, {0})', 'Bf': 'Bf({0} as f32, {1}, 9)'}
    # The number may stand before or behind the length that lies at the same place. With more variants a fault can hide.
    LENS = {'Len': dict(N='usize', I='i64', F='f64', T="&'static str"), 'Num': dict(I='i64', N='usize', T="&'static str"), 'Wid': dict(W='i32', N='usize', T="&'static str")}
    PLAIN = ['bool', 'char', 'u8', 'u32', 'i64', 'f64', 'f32', 'usize', 'usize', 'Nb', 'Nb', 'Bn', 'Bf', 'Mix', 'Mix', 'Len', 'Num', 'Wid', 'K', "&'static str", 'Ls', 'Lu', '()']
    NUMBERS = ['u32', 'i64', 'f64', 'f32', 'usize', 'Nb', 'Bn', 'Bf', 'Mix', 'Len', 'Num', 'Wid', 'bool', 'u8']
    OWN = ['String', 'D', 'Lv', 'Lb']
    free = False
    def __init__(g, seed): super().__init__(seed); g.out.append(MORE); g.deep = seed % 4 == 1
    def type(g, depth, own):
        t = super().type(depth, own)
        for _ in range(g.r.randint(5, 14) if g.deep and depth == 3 else 0):
            k = g.r.random()
            t = ('Option', t) if k < .4 else ('Result', t, (g.r.choice(g.PLAIN),)) if k < .8 else ('Tuple', [t, (g.r.choice(g.PLAIN),)])
        return t
    def owns(g, t): return t[0] in ('Lv', 'Lb') or super().owns(t)
    def has(g, t, *names): return super().has(t, *names, *(g.LONG if 'String' in names else ()))
    def look(g, t, x):
        k = t[0]
        if k == 'usize': return g.look(('u64',), x)
        if k in g.LONG: return f'*h = h.wrapping_mul(31).wrapping_add({x}.0.len() as u64);'
        if k == 'Nb': return g.look(('bool',), f'&{x}.b') + g.look(('u32',), f'&{x}.x')
        if k == 'Bn': return g.look(('bool',), f'&{x}.0') + g.look(('i64',), f'&{x}.1')
        if k == 'Bf': return g.look(('bool',), f'&{x}.1') + g.look(('f32',), f'&{x}.0')
        if k == 'Mix': return f'match {x} {{ Mix::A(n) => {{ {g.look(("Nb",), "n")} }} Mix::B(f) => {{ {g.look(("f32",), "f")} }} Mix::C => *h = h.wrapping_add(1) }}'
        if k in g.LENS: return g.each(k, x, '*h ^= *n as u64', g.look(('f64',), 'n'), '*h = h.wrapping_add(n.len() as u64)', '*h = h.wrapping_add(1)')
        return super().look(t, x)
    def each(g, k, x, number, float, text, none):
        do = lambda T: float if T == 'f64' else text if T[0] == '&' else number
        return f'match {x} {{ ' + ' '.join(f'{k}::{w}(n) => {{ {do(T)} }}' for w, T in g.LENS[k].items()) + f' {k}::Z => {none} }}'
    def poke(g, t, x):
        k = t[0]
        if k == 'usize': return f'*{x} = !*{x};'
        if k in g.LONG: return f'*{x} = {g.value(t)};'
        if k == 'Nb': return f'{x}.b = !{x}.b;'
        if k == 'Bn': return f'{x}.0 = !{x}.0; {x}.1 = !{x}.1;'
        if k == 'Bf': return f'{x}.1 = !{x}.1; {x}.0 += 1.0;'
        if k == 'Mix': return f'match {x} {{ Mix::A(n) => {{ {g.poke(("Nb",), "n")} }} Mix::B(f) => *f += 1.0, Mix::C => *{x} = {g.value(t)} }}'
        if k in g.LENS: return g.each(k, x, '*n = !*n', '*n += 1.0', '*n = "poked"', f'*{x} = {g.value(t)}')
        return super().poke(t, x)
    def value(g, t):
        r, k = g.r, t[0]
        if k == 'usize': return r.choice(['0', '1', '5', 'usize::MAX', 'usize::MAX - 64', 'usize::MAX - 65', '1 << 63'])
        if k in g.LONG: return g.LONG[k].format(r.choice(['0', '3', '1 << 63', 'usize::MAX'] + [f'usize::MAX - {i}' for i in (1, 63, 64, 64, 65, 66, 127, 128)]))
        if k in g.FEW: return g.FEW[k].format(r.choice(['0', '1', '2', '4', '70000']), r.choice(['true', 'false']))
        if k == 'Mix': return r.choice([f'Mix::A({g.value(("Nb",))})', 'Mix::B(1.5)', 'Mix::C'])
        if k in g.LENS: w = r.choice([*g.LENS[k], 'Z']); return f'{k}::{w}' + (f'({g.value((g.LENS[k][w],))})' if w != 'Z' else '')
        if g.free and r.random() < .3: g.free = False; v = f'if yes(n, {r.randint(0, 9)}) {{ {super().value(t)} }} else {{ {super().value(t)} }}'; g.free = True; return f'({v})'
        return super().value(t)
    # Values that are one variant or another in registers, by ways that come together, before they are stored. Their address is not taken.
    def extra(g):
        calls = ''
        for i in range(6):
            # Small ones, which are in registers, every time.
            t = [(g.r.choice(['Num', 'Num', 'Wid', 'Len', 'Mix']),), ('Option', (g.r.choice(['Len', 'Num', 'Wid', 'Mix', 'Nb', 'Bn', 'Bf']),)), ('Result', (g.r.choice(g.NUMBERS),), (g.r.choice(g.NUMBERS),))][i] if i < 3 else g.type(g.r.randint(1, 3), True) if g.r.random() < .5 else g.r.choice(g.decls)
            T, g.free = g.text(t), True
            v = [g.value(t) for _ in range(6)]
            g.free = False
            g.out.append(f'#[inline(never)] fn join{i}() {{ println!("join {i}"); let (mut all, mut some, mut h): (Vec<{T}>, Vec<Option<{T}>>, u64) = (vec![], vec![], 1);\n'
                f'  for n in 0..12u32 {{ let v: {T} = if yes(n, 0) {{ {v[0]} }} else if yes(n, 1) {{ {v[1]} }} else {{ {v[2]} }}; all.push(v); let w = if yes(n, 2) {{ Some({v[4]}) }} else if yes(n, 4) {{ Some({v[5]}) }} else {{ None }}; some.push(w); }}\n'
                f'  for n in 0..12u32 {{ if yes(n, 3) {{ all[n as usize] = {v[3]}; }} }} println!("{{:?}} {{:?}}", all, some);\n'
                f'  for x in all.iter_mut() {{ {{ let x = &*x; {g.look(t, "x")} }} {g.poke(t, "x")} }} println!("{{h}} {{:?}}", all); }}\n'.replace('*h', 'h').replace(', h);', ', &mut h);'))
            calls += f' join{i}();'
        return calls

class Bits(More):
    """The same with the smallest things beside addresses and lengths, most of them written through `&mut`."""
    WAYS = {'Bit': dict(B='bool', N='usize', C='char', Y='u8'), 'Txt': dict(T="&'static str", B='bool', O='Option<bool>'), 'Two': dict(P='(bool, u8)', N='usize', Q='Option<char>', T="&'static str"),
        'Sho': dict(H='u16', R="&'static u32", B='bool', I='i8'), 'Hid': dict(A='Nb', N='(usize, usize)', L='(i64, bool)')}
    SMALL = [*WAYS] * 3 + ['bool', 'bool', 'u8', 'char', "&'static str", 'usize', 'u32', 'f64']
    PLAIN = More.PLAIN + SMALL
    NUMBERS = SMALL
    PARTS = {'Option<bool>': ('Option', ('bool',)), 'Option<char>': ('Option', ('char',)), '(bool, u8)': ('Tuple', [('bool',), ('u8',)]), '(usize, usize)': ('Tuple', [('usize',), ('usize',)]), '(i64, bool)': ('Tuple', [('i64',), ('bool',)])}
    def __init__(g, seed):
        super().__init__(seed)
        g.out.append('\n'.join(f'#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)] enum {k} {{ ' + ', '.join(f'{w}({t})' for w, t in ways.items()) + ', Z }' for k, ways in g.WAYS.items()))
    def ways(g, k): return [(w, g.PARTS.get(t, (t,))) for w, t in g.WAYS[k].items()]
    def look(g, t, x):
        if t[0] not in g.WAYS: return super().look(t, x)
        return f'match {x} {{ ' + ' '.join(f'{t[0]}::{w}(n) => {{ {g.look(p, "n")} }}' for w, p in g.ways(t[0])) + f' {t[0]}::Z => *h = h.wrapping_add(1) }}'
    def poke(g, t, x):
        if t[0] not in g.WAYS: return super().poke(t, x)
        # Something in it, or all of it, or both one after the other.
        whole = lambda: g.r.choice(['', '', f'*{x} = {g.value(t)};'])
        return f'match {x} {{ ' + ' '.join(f'{t[0]}::{w}(n) => {{ {g.poke(p, "n")} {whole()} }}' for w, p in g.ways(t[0])) + f' {t[0]}::Z => *{x} = {g.value(t)} }}'
    def value(g, t):
        if t[0] not in g.WAYS: return super().value(t)
        w, p = g.r.choice([*g.ways(t[0]), ('Z', None)])
        return f'{t[0]}::{w}' + (f'({g.value(p)})' if p else '')
    def extra(g):
        calls = super().extra()
        for i in range(6):
            k = (g.r.choice([*g.WAYS]),); t = g.r.choice([k, k, ('Option', k), ('Result', ("&'static str",), ('bool',)), ('Result', ('String',), ('bool',)), ('Result', k, (g.r.choice(g.SMALL),))]); T = g.text(t)
            g.free = True; v = [g.value(t) for _ in range(5)]; g.free = False
            # Written behind a pointer, by a value that came from several ways, while another pointer writes; then read again.
            g.out.append(f'#[inline(never)] fn put{i}(x: &mut {T}, q: &mut u8, n: u32, new: {T}) -> {T} {{ {g.poke(t, "x")} *q = q.wrapping_add(1); let old = std::mem::replace(x, new); if yes(n, 5) {{ *x = {v[0]}; }} {g.poke(t, "x")} if yes(n, 6) {{ *x = {v[1]}; }} old }}\n'
                f'#[inline(never)] fn puts{i}() {{ let mut q = 0; let mut all: Vec<{T}> = vec![]; for n in 0..6u32 {{ all.push({v[2]}); all.push({v[3]}); }} for n in 0..12u32 {{ let new = {v[4]}; let old = put{i}(&mut all[n as usize], &mut q, n, new); println!("{{old:?}} {{:?}} {{q}}", all[n as usize]); }} println!("{{:?}}", all); }}\n')
            calls += f' puts{i}();'
        return calls

KEPT = tempfile.mkdtemp(prefix='layouts')
def run(seconds, *command):
    try: p = subprocess.run(command, capture_output=True, timeout=seconds)
    except subprocess.TimeoutExpired: return 'no end', '', ''
    return p.returncode, p.stdout.decode('utf8', 'replace'), p.stderr.decode('utf8', 'replace')
def look(seed):
    src = f'{KEPT}/{seed}.rs'
    open(src, 'w').write((Bits if seed >= 3000000 else More if seed >= 1000000 else Gen)(seed).program())
    kept = os.environ.get('TOVI_RUSTC_ANSWERS')
    kept = kept and f'{kept}/layouts-{hashlib.sha256(open(src, "rb").read()).hexdigest()}'
    if kept and os.path.exists(kept): want = tuple(json.load(open(kept)))
    else:
        code, _, err = run(300, 'rustc', '--edition', '2024', '-Awarnings', '-Cdebuginfo=0', src, '-o', src + '.rustc')
        if code: return seed, 'RUSTC REFUSES', err[:600]
        want = run(20, src + '.rustc')[:2]
        os.remove(src + '.rustc')
        if kept and want[0] != 'no end': json.dump(want, open(kept, 'w'))
    for mode in ([], ['--release']):
        code, out, err = run(120, TOVI, 'build', '--no-daemon', *mode, src, '-o', src + '.tovi')
        if code: return seed, 'refused' if code == 1 and 'internal' not in out + err else 'CRASH', (out + err)[:600]
        got = run(20, src + '.tovi')[:2]
        os.remove(src + '.tovi')
        if got != want:
            a, b = want[1].split('\n'), got[1].split('\n')
            i = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
            return seed, 'DIFFERENT', f'{mode} exit {want[0]} {got[0]}, line {i}:\n  rustc {a[i:i + 1]}\n  tovi   {b[i:i + 1]}'
    os.remove(src)
    return seed, 'same', ''
if __name__ == '__main__':
    bad = {}
    with ThreadPoolExecutor(WORKERS) as pool:
        for seed, what, more in pool.map(look, range(SEED, SEED + COUNT)):
            bad[what] = bad.get(what, 0) + 1
            if what != 'same': print(f'{seed}: {what}: {more}', flush=True)
    print(bad, KEPT)
    sys.exit(any(w != 'same' for w in bad))
