# ring.py PON SEED SECONDS: small random programs whose modules bring each other everything with `*`; rustc against Pon.
import sys,os,random,subprocess,time
from concurrent.futures import ThreadPoolExecutor
pon,seed,end=sys.argv[1],int(sys.argv[2]),time.time()+float(sys.argv[3]); D=os.path.dirname(os.path.abspath(__file__))+f'/r{seed}'; os.makedirs(D,exist_ok=True)
def make(s):
    r=random.Random(s); n=r.choice([2,3,4,5]); ms='abcde'[:n]; vis=['pub ','pub ','pub ','pub(crate) ','pub(super) ','']
    out=[]
    for m in ms:
        b=[]
        for t in 'ST':
            x=r.random()
            if x<.22: b.append(r.choice(vis)+f'struct {t};')
            elif x<.3: b.append(r.choice(vis)+f'use super::{r.choice(ms)}::{t};')
        for _ in range(r.choice([0,1,1,2,2])): b.append(r.choice(vis)+f'use super::{r.choice(ms)}::*;')
        r.shuffle(b); out.append(f'pub mod {m} {{ {" ".join(b)}@{m} }}')
    t=r.choice('ST'); m=r.choice(ms); u=f'o::{m}::{t}'
    x=r.random(); text='mod o { '+'\n'.join(out)+' }\n'
    if x<.5: text+=f'fn f(_: Option<{u}>) {{}}\n'
    elif x<.7: text+=f'mod p {{ use crate::o::{m}::*; fn f(_: Option<{t}>) {{}} }}\n'
    else: k=r.choice(ms); text=text.replace('@'+k,f' fn f(_: Option<{r.choice([t,f"super::{m}::{t}"])}>) {{}}')
    for k in ms: text=text.replace('@'+k,'')
    return text+'fn main() {}\n'
def one(k):
    n={}
    s=seed*1000000+k
    while time.time()<end:
        s+=4; t=make(s); f=f'{D}/{k}.rs'; open(f,'w').write(t)
        a=subprocess.run(['rustc','--edition=2024','-Awarnings','--emit=metadata','-o',f'{D}/{k}.m',f],capture_output=True,text=True)
        b=subprocess.run([pon,'check','--no-daemon',f],capture_output=True,text=True)
        ok,mine=a.returncode==0,b.returncode==0
        c='same' if ok and mine else 'both refuse' if not ok and not mine else 'WRONG ACCEPT' if mine else 'needless '+b.stderr[:18].split(']')[0]
        n[c]=n.get(c,0)+1
        if c=='WRONG ACCEPT' and n[c]<4: print(c,s,'\n'+t+a.stderr.split('\n')[0])
        elif c.startswith('needless') and n[c]<2: print(c,s,'\n'+t+b.stderr.split('\n')[0])
    return n
with ThreadPoolExecutor(4) as e: print(list(e.map(one,range(4))))
