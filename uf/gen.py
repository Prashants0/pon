import random,sys
PRE='''use std::cell::Cell; use std::rc::Rc;
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("d{}", self.0); } }
struct H { s: String, k: i32 } impl Drop for H { fn drop(&mut self) { println!("h{}{}", self.s, self.k); } }
struct L { a: i64, b: i64, c: i64, d: [i32; 3] } impl Drop for L { fn drop(&mut self) { println!("l{} {} {} {}", self.a, self.b, self.c, self.d[1]); } }
struct S { x: G, n: i32, y: H }
enum E { A(G, i32), B { g: H, v: Vec<G> }, C }
trait T { fn id(&self) -> i32; fn eat(&mut self, c: &C, g: G) { t(c); let _u = g; t(c); } }
impl T for G { fn id(&self) -> i32 { self.0 } } impl T for H { fn id(&self) -> i32 { self.k } fn eat(&mut self, c: &C, g: G) { self.k += g.0; t(c); } }
struct C { n: Cell<i32>, id: Cell<i32> }
fn t(c: &C) -> i32 { let v = c.n.get(); c.n.set(v - 1); if v == 0 { panic!("t") } v & 3 }
fn z(c: &C) -> i32 { let v = c.n.get(); c.n.set(v - 1); if v == 0 { 0 } else { 2 } }
fn ix(c: &C) -> usize { let v = c.n.get(); c.n.set(v - 1); if v == 0 { 99 } else { (v & 1) as usize } }
fn big(c: &C) -> i32 { let v = c.n.get(); c.n.set(v - 1); if v == 0 { i32::MAX } else { 5 } }
fn nid(c: &C) -> i32 { let v = c.id.get() + 1; c.id.set(v); v }
fn gg(c: &C) -> G { let i = nid(c); t(c); G(i) }
fn hh(c: &C) -> H { let i = nid(c); H { s: String::from("s"), k: i + t(c) } }
fn ll(c: &C) -> L { let i = nid(c) as i64; let l = L { a: i, b: i * 2, c: i * 3, d: [i as i32; 3] }; t(c); l }
fn og(o: Option<G>) -> Option<G> { o }
fn q(c: &C) -> Result<G, H> { let g = gg(c); if t(c) == 1 { Err(hh(c)) } else { Ok(g) } }
'''
TY={'G':'G','H':'H','L':'L','S':'S','E':'E','O':'Option<G>','V':'Vec<G>','B':'Box<G>','R':'Rc<G>','P':'(G, H)','M':'String','I':'i32','W':'Vec<Option<H>>','D':'Box<dyn T>'}
class Gen:
    def __init__(s,seed): s.r=random.Random(seed); s.n=0; s.fns=[]
    def name(s): s.n+=1; return f'v{s.n}'
    def i(s,env,d):
        r=s.r; o=['str(r)','t','z','ix','big','fld','len','id']
        k=r.choice(o)
        if k=='t': return 't(c)'
        if k=='z': return '(8 / z(c))'
        if k=='ix': return 'AR[ix(c)]'
        if k=='big': return '(big(c) + 1)'
        for n,(ty,st) in r.sample(list(env.items()),len(env)):
            if st!='ok' : continue
            b=ty.lstrip('&m')
            if b=='G' : return f'{n}.0'
            if b=='H': return f'{n}.k'
            if b=='V': return f'({n}.len() as i32)'
            if b=='S': return f'({n}.x.0 + {n}.n)'
            if b=='L': return f'({n}.b as i32)'
            if b=='D': return f'{n}.id()'
            if b=='R' or b=='B': return f'{n}.0'
        return str(r.randint(0,9))
    def take(s,ty,env):
        c=[n for n,(t,st) in env.items() if t==ty and st=='ok']
        if c and s.r.random()<.5:
            n=s.r.choice(c)
            env[n]=(ty,'gone'); return n
    def e(s,ty,env,d,mv=True):
        r=s.r
        if ty=='I': return s.i(env,d)
        if mv:
            x=s.take(ty,env)
            if x: return x
        if d>0:
            k=r.random()
            if k<.10:
                a=dict(env); y=s.name(); t1=r.choice('GHLSPV'); e1=s.e(t1,a,d-1); a[y]=(t1,'ok')
                b=s.stmts(a,d-1,1); v=s.e(ty,a,d-1)
                s.merge(env,[a]); return f'{{ let mut {y}: {TY[t1]} = {e1}; {b} {v} }}'
            if k<.18:
                cond=s.cond(env,d); a=dict(env); b=dict(env); x=s.e(ty,a,d-1); y=s.e(ty,b,d-1); s.merge(env,[a,b]); return f'if {cond} {{ {x} }} else {{ {y} }}'
            if k<.24:
                f=[f for f in s.fns if f[2]==ty]
                if f: return s.call(r.choice(f),env,d)
            if k<.28:
                y=s.name(); a=dict(env); o=s.e('O',env,d-1); a=dict(env); a[y]=('G','ok'); x=s.e(ty,a,d-1); b=dict(env); z=s.e(ty,b,d-1); s.merge(env,[a,b]); return f'match og({o}) {{ Some(mut {y}) => {x}, None => {z} }}'
            if k<.31:
                e1=s.e(ty,dict(env),0,False); return f'(|| -> {TY[ty]} {{ let _k = G(nid(c)); {e1} }})()'
        ref=[n for n,(t,st) in env.items() if t=='m'+ty and st=='ok']
        if ref and r.random()<.2 and mv:
            n=r.choice(ref); return f'std::mem::replace({n}, {s.e(ty,env,0,False)})'
        d-=1; e=lambda t: s.e(t,env,d,mv)
        if ty=='G':
            v=[n for n,(t,st) in env.items() if t in('V','mV') and st=='ok']
            if v and mv and r.random()<.3: return r.choice([f'{r.choice(v)}.pop().unwrap_or_else(|| gg(c))',f'{r.choice(v)}.remove(ix(c))'])
            return r.choice(['gg(c)','G(nid(c))',f'G({s.i(env,d)})'] + (['q(c).unwrap_or_else(|h: H| G(h.k))','*Box::new(gg(c))'] if d>=0 else []))
        if ty=='H': return r.choice(['hh(c)',f'H {{ k: {s.i(env,d)}, s: {e("M")} }}'])
        if ty=='L': return r.choice(['ll(c)',f'L {{ a: 1, c: {s.i(env,d)} as i64, b: 7, d: [1, {s.i(env,d)}, 3] }}'])
        if ty=='S': return r.choice([f'S {{ x: {e("G")}, n: {s.i(env,d)}, y: {e("H")} }}',f'S {{ y: {e("H")}, x: {e("G")}, n: t(c) }}'])
        if ty=='E': return r.choice([f'E::A({e("G")}, {s.i(env,d)})',f'E::B {{ v: {e("V")}, g: {e("H")} }}','E::C'])
        if ty=='O': return r.choice([f'Some({e("G")})','None',f'q(c).ok()',f'Some({e("G")}).map(|g: G| {{ t(c); g }})',f'Some({e("G")}).filter(|g: &G| t(c) + g.0 > 1)'])
        if ty=='V':
            v=[n for n,(t,st) in env.items() if t in('V','mV') and st=='ok']
            if v and mv and r.random()<.3:return f'{r.choice(v)}.drain(..).map(|g| {{ t(c); g }}).collect::<Vec<G>>()'
            return r.choice([f'vec![{e("G")}, {e("G")}]',f'vec![{e("G")}, {e("G")}, {e("G")}]','(0..3).map(|i| { t(c); G(i + nid(c)) }).collect::<Vec<G>>()','Vec::<G>::new()',f'{e("V") if d>0 else "vec![gg(c)]"}.into_iter().filter(|g| t(c) != 1 || g.0 > 2).collect::<Vec<G>>()'])
        if ty=='B': return f'Box::new({e("G")})'
        if ty=='R':
            v=[n for n,(t,st) in env.items() if t=='R' and st=='ok']
            return f'{r.choice(v)}.clone()' if v else f'Rc::new({e("G")})'
        if ty=='P': return f'({e("G")}, {e("H")})'
        if ty=='M': return r.choice(['String::from("m")',f'format!("f{{}}", {s.i(env,d)})'])
        if ty=='W': return f'vec![{r.choice(["None","Some(hh(c))"])}, Some({e("H")})]'
        if ty=='D': return f'Box::new({e(r.choice("GH"))})'
    def merge(s,env,alts):
        for n in env:
            sts=[a[n][1] for a in alts if n in a]+([env[n][1]] if False else [])
            if any(x!='ok' for x in sts): env[n]=(env[n][0],'gone')
    def cond(s,env,d): return s.r.choice(['t(c) > 1','t(c) == 2',f'{s.i(env,d)} > 3',f'{{ let k = {s.e("G",env,0,False)}; k.0 & 1 == 0 }}','t(c) < 3 && t(c) > 0'])
    def call(s,f,env,d):
        n,ps,_=f; out=[]; used=set()
        for p in ps:
            b=p.lstrip('&m')
            if p[0]=='&' or p[0]=='m':
                want=[x for x,(t,st) in env.items() if st=='ok' and x not in used and t in ((b,'m'+b) if p[0]=='m' else (b,'m'+b,'&'+b))]
                if want:
                    x=s.r.choice(want); used.add(x); t=env[x][0]
                    out.append(x if t[0]==p[0] else ('&mut ' if p[0]=='m' else '&')+('*' if t[0]=='m' else '')+x)
                else: out.append(('&mut ' if p[0]=='m' else '&')+f'({s.e(b,{},0,False)})')
            else:
                a={k:v for k,v in env.items() if k not in used}; out.append(s.e(b,a,d-1))
                for k in a: 
                    if k in env: env[k]=a[k]
        return f'{n}(c, {", ".join(out)})'
    def stmts(s,env,d,k,loop=False): return ' '.join(s.stmt(env,d,loop) for _ in range(k))
    def stmt(s,env,d,loop=False):
        r=s.r; k=r.random()
        live=[(n,t) for n,(t,st) in env.items() if st=='ok']; own=[(n,t) for n,t in live if t[0] not in '&m' and t!='I']; ch=[(n,t) for n,t in live if t[0]!='&' and t!='I']
        if k<.30 or not live:
            ty=r.choice('GGHLSEOVBRPWD'); e=s.e(ty,env,d); n=s.name(); env[n]=(ty,'ok'); return f'let mut {n}: {TY[ty]} = {e};'
        if k<.42 and ch:
            n,t=r.choice(ch); a={x:v for x,v in env.items() if x!=n}; e=s.e(t.lstrip('m'),a,d)
            for x in a: env[x]=a[x]
            return f'{"*" if t[0]=="m" else ""}{n} = {e};'
        if k<.47:
            x=[n for n,(t,st) in env.items() if st=='gone' and t[0] not in '&m' and t!='I']
            if x and not loop:
                n=r.choice(x); e=s.e(env[n][0],env,d); env[n]=(env[n][0],'ok'); return f'{n} = {e};'
        if k<.53 and ch:
            n,t=r.choice(ch); b=t.lstrip('m')
            a={x:v for x,v in env.items() if x!=n}
            if b=='S': o=f'{n}.x = {s.e("G",a,d-1)};'
            elif b=='V': o=r.choice([f'{n}.push({s.e("G",a,d-1)});',f'{n}[ix(c)] = {s.e("G",a,d-1)};',f'{n}.insert(ix(c), {s.e("G",a,d-1)});',f'{n}.retain(|g| t(c) + g.0 != 3);',f'for g in {n}.iter_mut() {{ g.0 += t(c); }}',f'for g in {n}.iter_mut() {{ *g = gg(c); }}'])
            elif b=='O': o=r.choice([f'let _ = {n}.take(); t(c);',f'{n}.replace(gg(c));',f'if let Some(g) = &mut {n} {{ *g = gg(c); }}'])
            elif b=='P': o=f'{n}.1 = {s.e("H",a,d-1)};'
            elif b=='D': o=f'{n}.eat(c, {s.e("G",a,d-1)});'
            elif b=='G': o=f'{n}.0 += {s.i(a,d)};'
            elif b=='L': o=f'{n}.b += {s.i(a,d)} as i64; {n}.c = {n}.b + 1; t(c); {n}.b -= 2;'
            elif b=='H': o=f'{n}.s.push_str("q"); {n}.k = {s.i(a,d)};'
            else: o=f't(c);'
            for x in a: env[x]=a[x]
            return o
        if k<.60 and own and d>0:
            n,t=r.choice(own); 
            cond=s.cond({x:v for x,v in env.items() if x!=n},d)
            if loop: return f'if {cond} {{ let _w = {s.e("G",{},0)}; t(c); }}'
            env[n]=(t,'gone'); return f'if {cond} {{ {r.choice([f"drop({n});",f"let _w = {n}; t(c);"])} }} t(c);'
        if k<.66 and own and not loop:
            n,t=r.choice(own)
            if t=='P': env[n]=(t,'part'); y=s.name(); env[y]=('G','ok'); return f'let mut {y} = {n}.0;'
            if t=='S': env[n]=(t,'part'); y=s.name(); env[y]=('H','ok'); return f'let mut {y} = {n}.y;'
            if t=='E':
                env[n]=(t,'gone'); a=dict(env); a['ga']=('G','ok'); b=dict(env); b['gb']=('H','ok'); x=s.stmts(a,d-1,1); y=s.stmts(b,d-1,1); s.merge(env,[a,b])
                return f'match {n} {{ E::A(mut ga, _) if t(c) != 2 => {{ {x} }} E::B {{ g: mut gb, .. }} => {{ {y} }} E::A(..) => {{ t(c); }} E::C => {{}} }}'
            if t=='V': env[n]=(t,'gone'); return f'for g in {n} {{ let _p = G(nid(c)); if t(c) == 1 {{ {r.choice(["continue","break"])}; }} let _q = g; t(c); }}'
            env[n]=(t,'gone'); return f'drop({n});'
        if k<.76 and d>0:
            y=s.name(); a={x:(t,st) for x,(t,st) in env.items()}
            inner={x:v for x,v in a.items() if v[0][0] in '&m'}; b=s.stmts(inner,d-1,r.randint(1,3),True)
            return f'for {y} in 0..{r.randint(2,3)} {{ {b} if t(c) == {r.randint(0,2)} {{ {r.choice(["break","continue"])}; }} }}'
        if k<.82 and d>0:
            a=dict(env); b=s.stmts(a,d-1,2,loop); s.merge(env,[a]); return f'{{ {b} }}'
        if k<.90 and s.fns:
            f=r.choice(s.fns); x=s.call(f,env,d); return r.choice([f'{x};',f'let _ = {x};'])
        if k<.94: return f'println!("p{{}} {{}}", {s.i(env,d)}, {s.i(env,d)});'
        return f't(c);'
    def fn(s,i):
        r=s.r; ret=r.choice('GHLSEOVBRPI'); ps=[r.choice(['','','&','m'])+r.choice('GHLSOVPE') for _ in range(r.randint(1,3))]
        env={}; sig=[]
        for p in ps:
            n=s.name(); b=p.lstrip('&m'); env[n]=(p,'ok'); sig.append(('' if p[0] in '&m' else 'mut ')+f'{n}: '+{'&':'&','m':'&mut '}.get(p[0],'')+TY[b])
        b=s.stmts(env,2,r.randint(2,5)); e=s.e(ret,env,1); nm=f'f{i}'
        s.fns.append((nm,ps,ret)); return f'fn {nm}(c: &C, {", ".join(sig)}) -> {TY[ret]} {{\n    '+b.replace('; ',';\n    ')+f'\n    {e}\n}}\n'
def make(seed):
    g=Gen(seed); out=PRE+'const AR: [i32; 2] = [4, 5];\n'
    for i in range(g.r.randint(3,6)): out+=g.fn(i)
    env={}; b=g.stmts(env,2,g.r.randint(4,8))
    out+='fn main() {\n    let k: i32 = std::env::args().nth(1).unwrap().parse().unwrap();\n    let cc = C { n: Cell::new(if k == 0 { 1 << 20 } else { k }), id: Cell::new(10) }; let c = &cc;\n    '+b.replace('; ',';\n    ')+'\n    println!("T{}", (1 << 20) - c.n.get());\n}\n'
    return out
if __name__=='__main__': print(make(int(sys.argv[1])))
