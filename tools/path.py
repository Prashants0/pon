# ring.py PON SEED SECONDS: small random programs whose modules bring each other everything with `*`; rustc against Pon.
import sys,os,random,subprocess,time
from concurrent.futures import ThreadPoolExecutor
pon,seed,end=sys.argv[1],int(sys.argv[2]),time.time()+float(sys.argv[3]); D=os.path.dirname(os.path.abspath(__file__))+f'/p{seed}'; os.makedirs(D,exist_ok=True)
def make(s):
    r=random.Random(s); n=r.choice([2,3,3,4]); ms='abcd'[:n]; vis=['pub ','pub ','pub ','pub(crate) ','','']
    way=lambda: r.choice(['crate::*','crate::*']+[f'crate::{r.choice(ms)}::*']*3+[f'crate::{r.choice(ms)}::{r.choice(ms)}::*']*3+[f'crate::{r.choice(ms)}::{r.choice(ms+"T")}']*2+[f'crate::{r.choice(ms)}::{r.choice(ms)}::T as {r.choice("TU")}'])
    out=[]
    for m in ms:
        b=[r.choice(vis)+f'use {way()};' for _ in range(r.choice([0,0,1,1,2]))]
        if r.random()<.7: b.append(r.choice(vis)+'use crate::*;')
        if r.random()<.12: b.append(r.choice(vis)+'struct T;')
        r.shuffle(b); out.append(r.choice(['pub ','pub ',''])+f'mod {m} {{ {" ".join(b)} }}')
    if r.random()<.9: out.append('pub struct T;')
    if r.random()<.3: out.append(r.choice(vis)+f'use {way()};')
    if r.random()<.6: out.append(f'fn f() {{ use {way()}; }}')
    if r.random()<.5: out.append(f'fn g(_: Option<crate::{r.choice(ms)}::T>) {{}}')
    r.shuffle(out)
    return '\n'.join(out)+'\nfn main() {}\n'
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
