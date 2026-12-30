import random,sys
def gen(seed):
    R=random.Random(seed); o=[]
    o.append('''use std::panic::*; use std::sync::*; use std::cell::*; use std::thread;
struct D(i64, f64, String);
impl D { fn new(n: i64, x: f64) -> D { D(n, x, format!("s{n}")) } }
impl Drop for D { fn drop(&mut self) { println!("  drop {} {:.3} {}", self.0, self.1, self.2); } }
trait Act { fn act(&self, n: i64, x: f64) -> i64; }
impl Act for D { fn act(&self, n: i64, x: f64) -> i64 { let k = D::new(self.0 + n, x); if (n + self.0) % 7 == 3 { panic!("act {} {:.2}", n, x * self.1) } k.0.wrapping_mul(3) + self.0 } }
struct Two { a: D, n: i64, b: D }
impl Act for Two { fn act(&self, n: i64, x: f64) -> i64 { if n % 5 == 4 { let v = [1, 2, 3]; return v[(n.unsigned_abs() as usize % 9) + 3] } self.a.act(n + self.n, x) + self.b.0 } }
fn text(e: Box<dyn std::any::Any + Send>) -> String { match e.downcast::<String>() { Ok(s) => *s, Err(e) => match e.downcast::<&'static str>() { Ok(s) => s.to_string(), Err(e) => match e.downcast::<D>() { Ok(d) => format!("payload {}", d.0), Err(_) => "?".to_string() } } } }
''')
    NF=R.randint(4,7)
    def ie(vs,d=0):
        c=R.random()
        if d>2 or c<.35: return R.choice(vs)
        if c<.45: return f'({R.randint(-9,40)}i64)'
        a,b=ie(vs,d+1),ie(vs,d+1)
        return R.choice([f'({a}).wrapping_add({b})',f'({a}).wrapping_mul({b})',f'(({a}) ^ ({b}))',f'({a}).wrapping_sub({b})',f'(({a}) & 1023)',f'(({a}) >> 3)',f'({a}).max({b})'])
    def se(vs): return f'(({ie(vs)}) & {R.choice([7,15,31,63])})'
    def fe(fs,vs,d=0):
        c=R.random()
        if d>2 or c<.4: return R.choice(fs)
        if c<.5: return f'{R.randint(1,9)}.{R.randint(0,99):02}'
        if c<.6: return f'({se(vs)} as f64)'
        return f'({fe(fs,vs,d+1)} {R.choice("+-*")} {fe(fs,vs,d+1)})'
    for k in range(NF):
        n=[0]
        def new(p): n[0]+=1; return f'{p}{n[0]}'
        L=[]
        def block(ind,vs,fs,ds,depth,loop):
            vs=list(vs); fs=list(fs); ds=list(ds); p='    '*ind
            for _ in range(R.randint(3,7) if depth==0 else R.randint(1,4)):
                c=R.randint(0,24)
                if c<3: v=new('v'); L.append(f'{p}let {v} = {ie(vs)};'); vs.append(v)
                elif c<5: v=new('x'); L.append(f'{p}let {v} = {fe(fs,vs)};'); fs.append(v)
                elif c<8: v=new('d'); L.append(f'{p}let {v} = D::new({se(vs)} + {R.randint(1,9)*100}, {R.choice(fs)});'); ds.append((v,ind))
                elif c<11 and k:
                    v,w=new('v'),new('x'); a=f'&{R.choice(ds)[0]}' if ds else '&D::new(1, 0.5)'
                    L.append(f'{p}let ({v}, {w}) = f{R.randrange(k)}({se(vs)}, {R.choice(fs)}, {a});'); vs.append(v); fs.append(w)
                elif c==11: L.append(f'{p}if {se(vs)} == {R.randint(0,7)} {{ panic!("p{k} {{}} {{:.2}}", {R.choice(vs)}, {R.choice(fs)}) }}')
                elif c==12: v=new('v'); L.append(f'{p}let {v} = [{", ".join(R.choice(vs) for _ in range(6))}][{se(vs)} as usize % {R.choice([6,6,7,8])}];'); vs.append(v)
                elif c==13: v=new('v'); L.append(f'{p}let {v} = {R.randint(50,999)} {R.choice("/%")} ({se(vs)});'); vs.append(v)
                elif c==14: v=new('v'); L.append(f'{p}let {v} = Some({R.choice(vs)}).filter(|q| *q & {R.choice([3,7])} != {R.randint(0,3)}).{R.choice(["unwrap()","expect(\"none\")","unwrap_or(5)"])};'); vs.append(v)
                elif c==15 and depth<2:
                    L.append(f'{p}if {se(vs)} > {R.randint(0,9)} {{'); 
                    mine=[d for d in ds if d[1]==ind and not loop]
                    if mine and R.random()<.5:
                        d=R.choice(mine); L.append(f'{p}    drop({d[0]});'); ds.remove(d); ds2=ds
                    block(ind+1,vs,fs,ds,depth+1,loop); L.append(p+'}')
                elif c==16 and depth<2:
                    i,s=new('i'),new('m'); L.append(f'{p}let mut {s} = {R.choice(vs)}; let mut {s}f = {R.choice(fs)};'); L.append(f'{p}for {i} in 0..{R.randint(1,5)}i64 {{'); block(ind+1,vs+[i,s],fs+[s+'f'],ds,depth+1,True)
                    L.append(f'{p}    {s} = {s}.wrapping_mul(3).wrapping_add({i}); {s}f = {s}f * 0.75 + 1.0;'); L.append(p+'}'); vs.append(s); fs.append(s+'f')
                elif c==17:
                    v=new('v'); L.append(f'{p}let {v} = (0..{R.randint(2,6)}i64).map(|q| {{ let t = D::new(q + 9000, {R.choice(fs)}); if q == {se(vs)} {{ panic!("map {{}}", t.0) }} t }}).map(|d| d.0 ^ {R.choice(vs)}).fold(0i64, |a, b| a.wrapping_add(b));'); vs.append(v)
                elif c==18:
                    v=new('w'); L.append(f'{p}let mut {v}: Vec<D> = (0..{R.randint(2,6)}i64).map(|q| D::new((q * 7 + ({R.choice(vs)} & 7)) % 5 + 8000, {R.choice(fs)})).collect();')
                    L.append(f'{p}'+R.choice([f'{v}.retain(|d| {{ if d.0 == 8000 + {se(vs)} {{ panic!("retain") }} d.0 % 2 == 0 }});',f'{v}.sort_by_key(|d| d.0);',f'{v}.dedup_by_key(|d| d.0 / 2);',f'{v}.truncate({R.randint(0,3)});',f'let {v}b: Vec<D> = {v}.drain(1..).collect(); let _ = {v}b.len();',f'{v}.insert({se(vs)} as usize % 4, D::new(7777, 0.0));',f'{v}.remove({se(vs)} as usize % 6);',f'let {v}c: Vec<i64> = {v}.into_iter().map(|d| {{ assert!(d.0 != 8000 + {se(vs)}, "into {{}}", d.0); d.0 }}).collect(); let _ = {v}c;']))
                elif c==19:
                    v=new('v'); L.append(f'{p}let {v}b: Box<dyn Act> = '+(f'Box::new(D::new({se(vs)}, {R.choice(fs)}))' if R.random()<.5 else f'Box::new(Two {{ a: D::new({se(vs)}, 1.5), n: {R.choice(vs)} & 15, b: D::new(5555, {R.choice(fs)}) }})')+';'); L.append(f'{p}let {v} = {v}b.act({se(vs)}, {R.choice(fs)});'); vs.append(v)
                elif c==20:
                    v=new('v'); sv=list(vs); f=f'f{R.randrange(k)}({se(vs)}, {R.choice(fs)}, &t).0' if k else f'if {se(vs)} < 5 {{ panic!("caught") }} else {{ t.0 }}'
                    L.append(f'{p}let {v} = match catch_unwind(AssertUnwindSafe(|| {{ let t = D::new(6000, {R.choice(fs)}); {f} }})) {{ Ok(n) => n, Err(e) => {{ let s = text(e); println!("  caught {{s}} {{}} {{:.3}}", {R.choice(vs)}, {R.choice(fs)}); s.len() as i64 }} }};'); vs.append(v)
                elif c==21:
                    if ds and depth==0 and [d for d in ds if d[1]==ind]:
                        d=R.choice([d for d in ds if d[1]==ind]); v=new('h'); L.append(f'{p}let {v} = Two {{ a: {d[0]}, n: {R.choice(vs)}, b: D::new({se(vs)} + 4000, {fe(fs,vs)}) }};'); ds.remove(d); vs.append(f'{v}.n'); ds.append((f'{v}.b',-1))
                elif c==22: L.append(f'{p}if {se(vs)} == {R.randint(0,9)} {{ return ({R.choice(vs)}, {R.choice(fs)}) }}')
                elif c==23: L.append(f'{p}if {se(vs)} == {R.randint(0,5)} {{ panic_any(D::new({se(vs)}, {R.choice(fs)})) }}')
                elif c==24: v=new('v'); L.append(f'{p}let {v} = thread::scope(|s| s.spawn(|| {{ let t = D::new(3000, {R.choice(fs)}); if {se(vs)} < 6 {{ panic!("scoped {{}}", t.0) }} {R.choice(vs)} }}).join().unwrap_or_else(|e| text(e).len() as i64));' if SC else f'{p}let {v} = {{ let (q, z) = ({R.choice(vs)}, {R.choice(fs)}); thread::spawn(move || {{ let t = D::new(3000, z); if (q & 7) < 4 {{ panic!("thread {{}}", t.0) }} q }}).join().unwrap_or_else(|e| text(e).len() as i64) }};'); vs.append(v)
            if depth==0:
                L.append(f'{p}println!("  f{k} {{}} {{:.3}}", {" ^ ".join(vs[-6:])}, {" + ".join(fs[-5:])});'); L.append(f'{p}({ie(vs)}, {fe(fs,vs)})')
        SC=R.random()<.5
        L.append(f'{R.choice(["#[inline(never)] ","",""])}fn f{k}(n: i64, x: f64, d: &D) -> (i64, f64) {{'); block(1,['n','d.0'],['x','d.1'],[('d',-1)] if False else [],0,False); L.append('}')
        o.append('\n'.join(L).replace('&&','&'))
    o.append('fn main() {\n    set_hook(Box::new(|i| { let l = i.location().unwrap(); println!("  panic at {}:{}", l.line(), l.column()); }));')
    o.append(f'    for i in 0..{R.randint(8,16)}i64 {{ for w in 0..{NF} {{ let q = D::new(i + 1, 0.25); let r = catch_unwind(AssertUnwindSafe(|| match w {{ '+' '.join(f'{k} => f{k}(i * {R.randint(1,9)} + {R.randint(0,5)}, i as f64 * 0.5 + 1.0, &q),' for k in range(NF))+' _ => (0, 0.0) }));\n        match r { Ok((a, b)) => println!("{w} {i} ok {a} {b:.3}"), Err(e) => println!("{w} {i} err {}", text(e)) } } }')
    o.append('}'); return '\n'.join(o)+'\n'
if __name__=='__main__': print(gen(int(sys.argv[1])))
