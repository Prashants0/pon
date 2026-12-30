"""shift.py N TAG=PON.. -- FILE..: as run.py, but each program in three layouts: as it is, and with one or two small functions in front that run once.
Per layout the least time of N runs against the first tag, then the mean of the three layouts."""
import subprocess as sp, sys, os, time, re, math
i=sys.argv.index('--'); N=int(sys.argv[1]); tags=dict(a.split('=') for a in sys.argv[2:i]); files=sys.argv[i+1:]
WORK=dict(vm='600000',deflate='200000',bank='20000',sql='150',lang='24',regex='600',sheet='1000',layout='300',editor='8000',convert='1500',resolver='1500',netsim='1500',chess='4')
FRONT=['', 'fn shift_a(n: u64) -> u64 { if n < 2 { 1 } else { shift_a(n / 3) + n } }\n', 'fn shift_a(n: u64) -> u64 { if n < 2 { 1 } else { shift_a(n / 3) + n } }\nfn shift_b(n: u64) -> u64 { if n < 3 { 1 } else { let a = shift_b(n / 2); let b = shift_b(n / 5); a * 7 + b * 3 + (n ^ a) } }\n']
L=int(os.environ.get("LAYOUTS","3"))
CALL=['', ' if std::env::args().count() > 90 { println!("{}", shift_a(9)); }', ' if std::env::args().count() > 90 { println!("{} {}", shift_a(9), shift_b(9)); }']
print('program    '+' '.join(tags))
for f in files:
    n=os.path.basename(f).split('.')[0]; src=open(f).read(); row={g:[] for g in tags}; bad=''; ms=0
    for k in range(L):
        m=re.search(r'^fn main\(\)[^{]*\{',src,re.M); at=m.end(); lead=re.match(r'(?:#!\[[^\]]*\]\s*|//[^\n]*\n\s*)*',src).end()
        t=src[:lead]+FRONT[k]+src[lead:at]+CALL[k]+src[at:]; name=f'{n}_{k}'+os.path.splitext(f)[1]; open(name,'w').write(t); exe={}
        for g,p in tags.items():
            b=sp.run([p,'build','--no-daemon','--release',name,'-o',f'./{n}.{g}{k}'],capture_output=True,text=True)
            if b.returncode: bad+=f' {g}{k} not built: {b.stderr[:200]}'
            else: exe[g]=f'./{n}.{g}{k}'
        if len(exe)<len(tags): continue
        least=dict.fromkeys(exe,1e9); out=set()
        for r in range(N):
            for g in (list(exe) if r%2 else list(exe)[::-1]):
                a=time.perf_counter(); q=sp.run([exe[g]]+([WORK[n]] if n in WORK else []),capture_output=True); least[g]=min(least[g],time.perf_counter()-a); out.add((q.returncode,q.stdout))
        if len(out)>1: bad+=' OUTPUT DIFFERS'
        b=least[list(tags)[0]]; ms=max(ms,b*1e3)
        for g in tags: row[g].append(least[g]/b)
        for g in tags: os.remove(exe[g])
    print(f'{n:10} {ms:6.1f} | '+' | '.join(' '.join(f'{x:.3f}' for x in v)+f'  {math.exp(sum(map(math.log,v))/max(len(v),1)):.3f}' for g,v in row.items() if g!=list(tags)[0]),bad,flush=True)
