"""fuzz.py FROM TO : random programs; rustc against pon0 (the commit) and pon1 (pad fault patched)"""
import sys,os,re,random,time
sys.path.insert(0,os.path.dirname(__file__)); import gen,cmp
from concurrent.futures import ThreadPoolExecutor
W=cmp.W; d=W+'/fz'; a,b=int(sys.argv[1]),int(sys.argv[2]); T0=time.time(); LIM=float(os.environ.get('LIM','55'))
def one(s):
    if time.time()-T0>LIM: return s,'skip',[],0
    f=f'{d}/g{s}.rs'; open(f,'w').write(gen.make(s)); res=[]; cases=0
    try:
        for rel in (0,1):
            c,o,e=cmp.run(['rustc','--edition=2024','-Awarnings','-Cdebuginfo=0',f,'-o',f'{d}/g{s}r']+(['-O'] if rel else []),None,50)
            if c: return s,'invalid '+e.decode()[:300],[],0
            pons=[]
            for k in os.environ.get('PONS','pon0 pona').split():
                c,o,e=cmp.run([f'{W}/pon0','build',*(['--release'] if rel else []),'--no-daemon',f,'-o',f'{d}/g{s}{k}'],{'PON_TEST_UNWIND':'1'} if k=='pona' else None,30)
                if c: return s,f'refused {k} {c} '+(o+e).decode()[:400],[],0
                pons.append(k)
            r=cmp.run([f'{d}/g{s}r','0']); m=re.search(rb'T(-?\d+)',r[1]); n=int(m[1]) if m else 60
            R=random.Random(s); ks=[0]+sorted(R.sample(range(1,n+1),min(n,14)))
            for k in ks:
                r=cmp.run([f'{d}/g{s}r',str(k)]); 
                for p in pons:
                    q=cmp.run([f'{d}/g{s}{p}',str(k)]); cases+=1
                    if r[:2]!=q[:2] or cmp.norm(r[2])!=cmp.norm(q[2]): res.append((p,rel,k,r[0],q[0],'text' if r[:2]==q[:2] else 'out'))
                    elif k%3==1 or p=='pona':
                        note=f'{d}/n{s}'
                        if os.path.exists(note): os.remove(note)
                        g=cmp.run([f'{d}/g{s}{p}',str(k)],{'PON_SYSTEM_MALLOC':'1','DYLD_INSERT_LIBRARIES':W+'/guard.dylib','PON_GUARD':f'{d}/n{s}'})
                        if g[:2]!=q[:2] or b'guard:' in g[2]: res.append((p,rel,k,'guard',g[0],g[2].decode()[-120:]))
                        elif p=='pona' and r[0]!=-6 and os.path.exists(note) and not open(note).read().startswith('0 0'): res.append((p,rel,k,'LEAK',open(note).read().strip()))
        return s,'ok',res,cases
    finally:
        for x in ('r','pon0','pona'):
            if os.path.exists(f'{d}/g{s}{x}'): os.remove(f'{d}/g{s}{x}')
with ThreadPoolExecutor(int(os.environ.get('J','4'))) as ex: out=list(ex.map(one,range(a,b)))
print('programs',sum(o[1]=='ok' for o in out),'skipped',sum(o[1]=='skip' for o in out),'cases',sum(o[3] for o in out))
for p in ('pon0','pona'):
    for rel in (0,1): print(p,'release' if rel else 'debug','programs with differences',sum(any(x[0]==p and x[1]==rel for x in o[2]) for o in out),'cases',sum(x[0]==p and x[1]==rel for o in out for x in o[2]))
for o in out:
    if o[1] not in('ok','skip'): print(o[0],o[1])
    y=o[2] 
    if y: print(o[0],y[:3])
