"""run.py N TAG=PON.. -- FILE..: time of programs built by several compilers and rustc -O, alternating; least and middle of N runs."""
import subprocess as sp, sys, os, time, statistics as st
i=sys.argv.index('--'); N=int(sys.argv[1]); tags=dict(a.split('=') for a in sys.argv[2:i]); files=sys.argv[i+1:]
WORK=dict(vm='60000',deflate='200000',bank='20000',sql='150',lang='24',regex='600',sheet='1000',layout='300',editor='8000',convert='1500',resolver='1500',netsim='1500',chess='4') if '--large' in sys.argv else {}; files=[f for f in files if f!='--large']
print('program    '+' '.join(f'{g:>16}' for g in [*tags,'rustc']))
for f in files:
    n=os.path.basename(f).split('.')[0]; exe={}
    for g,p in tags.items():
        b=sp.run([p,'build','--no-daemon','--release',f,'-o',f'./{n}.{g}'],capture_output=True,text=True)
        if b.returncode: print(n,g,b.stderr[:300],b.stdout[:300])
        else: exe[g]=f'./{n}.{g}'
    if sp.run(['rustc','-O','--edition','2024','--crate-name',n,'--crate-type','bin',f,'-o',f'./{n}.rustc'],capture_output=True).returncode==0: exe['rustc']=f'./{n}.rustc'
    t={g:[] for g in exe}; out={}
    for k in range(N):
        for g in (list(exe) if k%2 else list(exe)[::-1]):
            a=time.perf_counter(); r=sp.run([exe[g]]+([WORK[n]] if n in WORK else []),capture_output=True); t[g].append(time.perf_counter()-a); out[g]=(r.returncode,r.stdout)
    b=min(t[list(tags)[0]]); m=st.median(t[list(tags)[0]])
    print(f'{n:10} '+' '.join(f'{min(t[g])*1e3:6.1f} {min(t[g])/b:4.2f} {st.median(t[g])/m:4.2f}' if g in t else ' '*16 for g in [*tags,'rustc']),'' if len(set(out.values()))==1 else 'OUTPUT DIFFERS',flush=True)
