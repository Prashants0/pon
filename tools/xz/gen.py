import random,sys
def gen(seed):
    R=random.Random(seed); o=[]
    o.append('''use std::panic::*; use std::sync::*; use std::cell::*; use std::thread;
struct D(i64, f64, String);
impl D { fn new(n: i64, x: f64) -> D { D(n, x, format!("s{n}")) } }
impl Drop for D { fn drop(&mut self) { println!("  drop {} {:.3} {}", self.0, self.1, self.2); } }
impl std::fmt::Debug for D { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "D{}", self.0) } }
fn res(b: bool, a: D, c: D) -> Result<D, (D, i64)> { if b { Ok(a) } else { Err((c, a.0)) } }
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
                c=R.randint(0,44)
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
                elif c>38:
                    v=new('v'); mk=lambda: f'D::new({se(vs)} + {R.randint(1,9)*100}, {R.choice(fs)})'; cond=f'{se(vs)} > {R.randint(0,30)}'; t=f'res({cond}, {mk()}, {mk()})'
                    if c==39: L.append(f'{p}let {v} = {t}.{R.choice(["unwrap()","expect(\"exp\")"])}.0;'); vs.append(v)
                    elif c==40: L.append(f'{p}let {v} = {t}.{R.choice(["unwrap_err().1","expect_err(\"exe\").0.0","as_ref().unwrap().0","ok().unwrap().0","err().expect(\"er\").1"])};'); vs.append(v)
                    elif c==41:
                        L.append(f'{p}let {v}m = Mutex::new({mk()}); let _ = catch_unwind(AssertUnwindSafe(|| {{ let mut g = {v}m.lock().unwrap(); g.0 ^= 1; if {cond} {{ panic!("poison") }} }}));')
                        L.append(f'{p}let {v}e = catch_unwind(AssertUnwindSafe(|| {v}m.lock().unwrap().0)).is_err(); println!("  lock {{}} {{}}", {v}e, matches!({v}m.try_lock(), Err(TryLockError::WouldBlock)));')
                        L.append(f'{p}let {v} = {v}m.{R.choice(["lock()","into_inner()"])}.unwrap_or_else(|e| e.into_inner()).0;'); vs.append(v)
                    elif c==42: L.append(f'{p}let {v} = ({mk()}, {t}.unwrap(), {mk()}); let {v} = {v}.1.0;'); vs.append(v)
                    elif c==43: L.append(f'{p}let {v} = {{ let c = std::cell::OnceCell::new(); c.set({mk()}).unwrap(); if {cond} {{ c.set({mk()}).unwrap(); }} c.get().unwrap().0 }};'); vs.append(v)
                    else: L.append(f'{p}let {v} = {{ let (t, r) = std::sync::mpsc::channel(); t.send({mk()}).unwrap(); if {cond} {{ drop(r); t.send({mk()}).unwrap(); 0 }} else {{ r.recv().unwrap().0 }} }};'); vs.append(v)
                elif c>24:
                    mine=[d for d in ds if d[1]==ind]; mk=lambda: f'D::new({se(vs)} + {R.randint(1,9)*100}, {R.choice(fs)})'; cond=f'{se(vs)} > {R.randint(0,20)}'
                    if c<28:
                        if not mine: continue
                        d=R.choice(mine); ds.remove(d); n_=d[0]; k_=R.randint(0,7)
                        if k_==0: L.append(f'{p}if {cond} {{ drop({n_}); }}')
                        elif k_==1: v=new('d'); L.append(f'{p}let {v} = if {cond} {{ {n_} }} else {{ {mk()} }};'); ds.append((v,ind))
                        elif k_==2: v=new('v'); L.append(f'{p}let {v} = (move || {{ if {cond.replace("d.0","n").replace("h","h")} {{ drop({n_}); 1i64 }} else {{ {n_}.0 }} }})();'); vs.append(v)
                        elif k_==3: L.append(f'{p}match {se(vs)} {{ 0..=9 => drop({n_}), 10..=20 => {{ let q = {n_}; if q.0 & 1 == 0 {{ panic!("arm {{}}", q.0) }} }} _ => {{}} }}')
                        elif k_==4: v=new('v'); L.append(f'{p}let {v}o = Some({n_}).filter(|q| q.0 & 3 != {R.randint(0,3)});'); L.append(f'{p}let {v} = match {v}o {{ Some(q) if {cond} => q.0, Some(q) => {{ let z = q; z.0 ^ 1 }} None => 3 }};'); vs.append(v)
                        elif k_==5: v=new('v'); L.append(f'{p}let {v}o = if {cond} {{ Some({n_}) }} else {{ None }};'); L.append(f'{p}let Some({v}d) = {v}o else {{ return ({R.choice(vs)}, {R.choice(fs)}) }};'); ds.append((v+'d',ind))
                        elif k_==6: v=new('m'); L.append(f'{p}let mut {v} = {n_};'); L.append(f'{p}for _ in 0..{R.randint(1,4)} {{ if {cond} {{ drop({v}); {v} = {mk()}; }} else if {se(vs)} == 3 {{ {v} = {mk()}; }} }}'); ds.append((v,ind))
                        else: v=new('m'); i_=new('i'); L.append(f'{p}let mut {v} = Some({n_});'); L.append(f'{p}for {i_} in 0..{R.randint(1,4)}i64 {{ if {i_} == ({se(vs)} & 3) {{ if let Some(q) = {v}.take() {{ if q.0 & 7 == {R.randint(0,7)} {{ panic!("take") }} }} }} else {{ {v} = Some({mk()}); }} }}')
                    elif c<31:
                        v=new('t'); L.append(f'{p}let {v} = ({mk()}, {R.choice(vs)}, {mk()});'); L.append(f'{p}if {cond} {{ drop({v}.{R.choice([0,2])}); }}' if R.random()<.6 else f'{p}let (_, _, {v}z) = {v}; let _ = {v}z.0;')
                    elif c==31:
                        v=new('b'); L.append(f'{p}let {v} = Box::new(({mk()}, {mk()}));'); L.append(f'{p}if {cond} {{ let q = {v}.{R.choice([0,1])}; if q.0 & 3 == {R.randint(0,3)} {{ panic!("box {{}}", q.0) }} }}')
                    elif c==32:
                        v=new('u'); L.append(f'{p}let {v}: D;'); L.append(f'{p}if {cond} {{ {v} = {mk()}; }} else {{ {v} = {mk()}; }}'); ds.append((v,ind))
                    elif c==33:
                        v=new('a'); L.append(f'{p}for q in [{mk()}, {mk()}, {mk()}] {{ if q.0 & 3 == {R.randint(0,3)} {{ {R.choice(["break",chr(112)+"anic!(\"arr\")","continue"])} }} let _k = q; }}')
                    elif c==34:
                        v=new('a'); L.append(f'{p}for q in vec![{mk()}, {mk()}, {mk()}] {{ if q.0 & 3 == {R.randint(0,3)} {{ {R.choice(["break",chr(112)+"anic!(\"vec\")","continue"])} }} let _k = q; }}')
                    elif c==35:
                        v=new('h'); L.append(f'{p}let {v} = Two {{ a: {mk()}, n: {R.choice(vs)}, b: {mk()} }};'); L.append(f'{p}'+R.choice([f'let Two {{ a, .. }} = {v}; let _ = a.0;',f'if {cond} {{ drop({v}.b); }} else {{ drop({v}.a); }}',f'if {cond} {{ let Two {{ a, b, n: _ }} = {v}; drop(b); drop(a); }}',f'let {v}k = Two {{ a: {mk()}, ..{v} }}; let _ = {v}k.b.0;']))
                    elif c==36:
                        v=new('r'); L.append(f'{p}let {v}: Result<D, (D, D)> = if {cond} {{ Ok({mk()}) }} else {{ Err(({mk()}, {mk()})) }};'); L.append(f'{p}match {v} {{ Ok(q) => {{ if q.0 & 3 == 1 {{ panic!("ok") }} }} Err((q, _)) => {{ if q.0 & 3 == 2 {{ panic!("err") }} }} }}')
                    elif c==37:
                        v=new('v'); L.append(f'{p}let {v} = {{ let mut q = {mk()}; let w = std::mem::replace(&mut q, {mk()}); let e = [q, w]; if e[1].0 & 7 == {R.randint(0,7)} {{ panic!("rep") }} let [e0, e1] = e; e0.0 ^ e1.0 }};'); vs.append(v)
                    else:
                        v=new('v'); L.append(f"{p}let {v} = 'o: {{ let q = {mk()}; if {cond} {{ break 'o q.0 }} let w = (q, {mk()}); if w.1.0 & 3 == 0 {{ break 'o w.0.0 }} drop(w.1); 6 }};"); vs.append(v)
            if depth==0:
                L.append(f'{p}println!("  f{k} {{}} {{:.3}}", {" ^ ".join(vs[-6:])}, {" + ".join(fs[-5:])});'); L.append(f'{p}({ie(vs)}, {fe(fs,vs)})')
        SC=R.random()<.5
        L.append(f'{R.choice(["#[inline(never)] ","",""])}fn f{k}(n: i64, x: f64, d: &D) -> (i64, f64) {{'); block(1,['n','d.0'],['x','d.1'],[('d',-1)] if False else [],0,False); L.append('}')
        o.append('\n'.join(L).replace('&&','&'))
    o.append('fn main() {')
    o.append(f'    for i in 0..{R.randint(8,16)}i64 {{ for w in 0..{NF} {{ let q = D::new(i + 1, 0.25); let r = catch_unwind(AssertUnwindSafe(|| match w {{ '+' '.join(f'{k} => f{k}(i * {R.randint(1,9)} + {R.randint(0,5)}, i as f64 * 0.5 + 1.0, &q),' for k in range(NF))+' _ => (0, 0.0) }));\n        match r { Ok((a, b)) => println!("{w} {i} ok {a} {b:.3}"), Err(e) => println!("{w} {i} err {}", text(e)) } } }')
    o.append('}'); return '\n'.join(o)+'\n'
if __name__=='__main__': print(gen(int(sys.argv[1])))
