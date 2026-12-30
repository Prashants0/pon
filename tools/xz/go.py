# go.py PON FIRST_SEED SECONDS: the thread and panic programs of the review, Pon against rustc on this machine
import subprocess,sys,os,time,re,glob
from concurrent.futures import ThreadPoolExecutor
H=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,H); import gen
PON=os.path.abspath(sys.argv[1]); W='/tmp/xzw'; os.makedirs(W,exist_ok=True); os.chdir(W); ALLOW=['-Awarnings','-Aunconditional_panic','-Aarithmetic_overflow']
def run(c,t=90):
    try: p=subprocess.run(c,capture_output=True,timeout=t,stdin=subprocess.DEVNULL); return p.returncode,p.stdout.decode('utf8','replace'),p.stderr.decode('utf8','replace')
    except subprocess.TimeoutExpired: return 'no end','',''
def err(e): return sorted(re.sub(r'^(thread .*) \(\d+\) panicked',r'\1 panicked',l) for l in e.split('\n') if l and not re.match(r'note: |stack backtrace|\s+\d+: |\s+at ',l))
def pair(src,name,times=1,stderr=False):
    out=[]
    for m,(ro,po) in {'debug':([],[]),'release':(['-O'],['--release'])}.items():
        a,b=f'{W}/{name}.{m}.r',f'{W}/{name}.{m}.p'
        r=run(['rustc','--edition','2024',*ALLOW,*ro,src,'-o',a],200)
        if r[0]: return [f'{name} rustc {[l for l in r[2].split(chr(10)) if l.startswith("error")][:1]}']
        want=run([a]); r=run([PON,'build','--no-daemon',*po,src,'-o',b],200)
        if r[0]: out.append(f'{name} {m} NO BUILD {r[0]} {(r[1]+r[2])[:300]!r}'); continue
        for k in range(times):
            got=run([b])
            if got[:2]!=want[:2]:
                w,g=want[1].split('\n'),got[1].split('\n'); i=next((i for i,(p,q) in enumerate(zip(w,g)) if p!=q),min(len(w),len(g)))
                out.append(f'{name} {m} DIFF exit {want[0]} {got[0]} line {i+1} rustc {w[i:i+2]} pon {g[i:i+2]} {got[2][-200:]!r}'); break
            if stderr and err(want[2])!=err(got[2]): out.append(f'{name} {m} STDERR {[l for l in err(want[2]) if l not in err(got[2])][:4]} {[l for l in err(got[2]) if l not in err(want[2])][:4]}'); break
        for f in (a,b):
            if os.path.exists(f): os.remove(f)
    return out
def ask(f):
    b=os.path.basename(f)[:-3]; r=run(['rustc','--edition','2024',*ALLOW,'--emit=metadata',f,'-o',f'{W}/{b}.m'],200)
    l=next((l for l in r[2].split('\n') if l.startswith('error')),''); return [b,'E' if r[0] else 'V',l[:12],l]
def judged(j):
    b=j[0]; f=f'{H}/{b[0]}/{b}.rs'
    if j[1]=='E':
        r=run([PON,'check','--no-daemon',f]); l=next((l for l in (r[2]+r[1]).split('\n') if l.startswith('error')),'')
        if r[0]==0: return [f'{b} WRONG ACCEPT {j[2]} {j[3][:90]}']
        return [f'{b} E {r[0]} {l[:140]}'] if r[0]!=1 else []
    return pair(f,b,2,True)
with ThreadPoolExecutor(4) as p:
    def show(title,it):
        n=0
        for r in it:
            n+=1
            for l in r: print(l,flush=True)
        print('==',title,n,'done',flush=True)
    show('own',p.map(lambda f: pair(f,os.path.basename(f)[:-3],4,'/a' in f),sorted(glob.glob(H+'/[askt]?.rs'))))
    P=os.path.join(H,'..','..','programs'); show('programs',p.map(lambda f: pair(f,'p_'+os.path.basename(f)[:-3],1),sorted(glob.glob(P+'/large/*.rs')+glob.glob(P+'/ordinary/*.rs'))))
    def forced(f):
        n='x_'+os.path.basename(f)[:-3]; t=open(f,errors='replace').read(); out=[]
        if 'thread' in t or 'catch_unwind' in t or run(['rustc','--edition','2024',*ALLOW,f,'-o',f'{W}/{n}.r'],200)[0]: return []
        want=run([f'{W}/{n}.r']); open(f'{W}/{n}.rs','w').write(t+'\n#[allow(dead_code)] fn zz_th() { std::thread::spawn(|| 1).join().unwrap(); }\n')
        for m in ([],['--release']):
            r=run([PON,'build','--no-daemon',*m,f'{W}/{n}.rs','-o',f'{W}/{n}.p'],200)
            if r[0]: out.append(f'{n} FORCED {m} NO BUILD {(r[1]+r[2])[:160]!r}'); continue
            got=run([f'{W}/{n}.p'])
            if got[:2]!=want[:2]: out.append(f'{n} FORCED {m} DIFF {want[0]} {got[0]} {got[2][-160:]!r}')
        for e in ('r','p','rs'):
            if os.path.exists(f'{W}/{n}.{e}'): os.remove(f'{W}/{n}.{e}')
        return out
    show('forced threads',p.map(forced,[f for f in sorted(glob.glob(P+'/**/*.rs',recursive=True)) if '/fixtures/' not in f]))
    show('small',p.map(lambda f: judged(ask(f)),sorted(glob.glob(H+'/[cdefhil]/*.rs'))))
    end=time.time()+float(sys.argv[3]); done=[0]
    def rnd(s):
        if time.time()>end: return []
        f=f'{W}/g{s}.rs'; open(f,'w').write(gen.gen(s)); done[0]+=1; r=pair(f,f'g{s}',1,True)
        os.remove(f); return r
    show('random',p.map(rnd,range(int(sys.argv[2]),int(sys.argv[2])+4000))); print('random programs run',done[0])
