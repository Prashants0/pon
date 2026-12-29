# small bodies: writes seen by a drop in the caller, with a panic of each kind in between
import subprocess,os,sys
from concurrent.futures import ThreadPoolExecutor
P='''use std::cell::Cell;
struct L { b: i64, c: i64, d: [i32; 4], f: f64, e: Cell<i32>, s: (u8, u16), v: Vec<i32>, o: Option<i32> }
impl Drop for L { fn drop(&mut self) { println!("{} {} {:?} {} {} {:?} {:?} {:?}", self.b, self.c, self.d, self.f, self.e.get(), self.s, self.v, self.o); } }
#[derive(Clone, Copy)] struct Q { a: [i64; 6] }
struct W { q: Q, z: i32 } impl Drop for W { fn drop(&mut self) { println!("w {:?} {}", self.q.a, self.z); } }
fn no() -> usize { std::env::args().count() - 1 }
fn t(n: usize) { if n == 0 { panic!("t") } }
'''
bodies=[]
pan={'index':'x += a[n + 2];','div':'x += 10 / n as i32;','rem':'x += 10 % n as i32;','call':'t(n);','unwrap':'x += a.get(n + 2).copied().unwrap();','slice':'x += a[n + 3..].len() as i32;','neg':'x += [1, 2][..n + 3].len() as i32;','expect':'let r: Result<i32, i32> = if n == 0 { Err(3) } else { Ok(1) }; x += r.unwrap();','assert':'assert!(n == 1, "bad");','cellb':'let rc = std::cell::RefCell::new(1); let _g = rc.borrow_mut(); if n == 0 { x += *rc.borrow(); }','str':'x += &"h\\u{e9}"[..2 + n] .len() as &i32 as *const i32 as i32;'}
del pan['str']
w={'field':('v.b = 1;','v.b = 2;'),'two':('v.b = 1; v.c = 5;','v.c = 6; v.b = 2;'),'add':('v.b += 6; v.c = v.b + 1;','v.b -= 2;'),'arr':('v.d[1] = 4;','v.d[1] = 5;'),'whole':('v.d = [1, 1, 1, 1];','v.d = [2, 2, 2, 2];'),'float':('v.f = 1.5;','v.f = 2.5;'),'cell':('v.e.set(3);','v.e.set(4);'),'small':('v.s.0 = 1; v.s.1 = 2;','v.s = (3, 4);'),'opt':('v.o = Some(1);','v.o = None;'),'vec':('v.v[0] = 7;','v.v[0] = 8;'),'swap':('std::mem::swap(&mut v.b, &mut v.c);','std::mem::swap(&mut v.b, &mut v.c);'),'take':('let k = v.o.take();','v.o = k;'),'push':('v.v.push(5);','v.v.pop();')}
shape={'plain':'%(p)s %(k)s %(q)s','loop':'for i in 0..3 { let _ = i; %(p)s %(k)s %(q)s }','late':'for i in 0..3 { %(p)s if i == 2 { %(k)s } %(q)s }','sum':'for i in 0..4 { v.c += i; %(p)s if i == 3 { %(k)s } v.b += i; } %(q)s','iff':'if a[0] > 0 { %(p)s } else { v.c = 9; } %(k)s if a[1] > 0 { %(q)s }'}
def prog(ws,ks,ss,own):
    p,q=w[ws]; b=shape[ss]%dict(p=p,q=q,k=pan[ks]); own={0:'',1:'let _o = String::from("own"); '}[own]
    return P+'#[inline(never)] fn f(a: &[i32], n: usize, v: &mut L) -> i32 { %slet mut x = 0; %s x }\nfn main() { let mut l = L { b: 7, c: 0, d: [0; 4], f: 0.5, e: Cell::new(0), s: (0, 0), v: vec![1, 2], o: Some(9) }; let n = no(); println!("{}", f(&[1, 2], n, &mut l)); }\n'%(own,b)
all=[(a,b,c,d) for a in w for b in pan for c in shape for d in (0,1)]
part,of=map(int,sys.argv[1].split('/')); S=os.environ['SS']; D=f'{S}/uf/wr'; os.makedirs(D,exist_ok=True)
pon=sys.argv[2]
def run(c,**k):
    r=subprocess.run(c,capture_output=True,text=True,timeout=20,**k); return r.returncode,r.stdout,r.stderr
def one(x):
    n='_'.join(map(str,x)); f=f'{D}/{n}'; open(f+'.rs','w').write(prog(*x)); out=[]
    try:
        c,o,e=run(['rustc','--edition=2024','-Awarnings','-Cdebuginfo=0','-Coverflow-checks=off',f+'.rs','-o',f+'r'])
        if c: return n,'invalid '+e[:200]
        r=run([f+'r'])[:2]
        for rel in (0,1):
            c,o,e=run([pon,'build',*(['--release'] if rel else []),'--no-daemon',f+'.rs','-o',f+'p'])
            if c: return n,'refused '+(o+e)[:200]
            q=run([f+'p'])[:2]
            if q!=r: out.append(('release' if rel else 'debug',r[1].strip(),q[1].strip()))
        return n,out
    finally:
        for z in ('r','p','.rs'):
            if os.path.exists(f+z): os.remove(f+z)
import time; T=time.time()
def lim(x): return None if time.time()-T>float(sys.argv[3]) else one(x)
with ThreadPoolExecutor(4) as ex: res=[r for r in ex.map(lim,all[part-1::of]) if r]
inv=[r for r in res if isinstance(r[1],str)]; print('not comparable',len(inv),[r[1][:90] for r in inv if r[1][0]=='r'][:3]); bad=[r for r in res if r[1] and not isinstance(r[1],str)]; print(len(res),'of',len(all[part-1::of]),'programs, differ',len(bad))
import collections
print(collections.Counter((r[0].split('_')[0],) for r in bad)); print(collections.Counter(r[0].split('_')[1] for r in bad)); print(collections.Counter(r[0].split('_')[2] for r in bad))
for r in bad[:14]: print(r)
