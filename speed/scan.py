"""scan.py N: forms of scanner (plain, fields overlaid, counters in a box) built by Pon and rustc; the least time of N runs in ms and against plain by Pon."""
import subprocess as sp,sys,time,os
N=int(sys.argv[1]); exe={}; out=set()
for v in ('plain','direct','packed','plain_box'):
    f=f'speed/{v}.pon'; s=open(f).read(); open(f'{v}.rs','w').write(s)
    for g,off in (('base',11),('wide',12)):
        sp.run(['./now','build','--no-daemon','--release',f,'-o',f'./{v}.{g}'],env=dict(os.environ,PON_OFF=str(off)),check=True); exe[v,g]=f'./{v}.{g}'
    sp.run(['rustc','--edition','2024','-O','-Awarnings',f'{v}.rs','-o',f'./{v}.rustc'],check=True); exe[v,'rustc']=f'./{v}.rustc'
t=dict.fromkeys(exe,1e9)
for r in range(N):
    for k in (list(exe) if r%2 else list(exe)[::-1]):
        a=time.perf_counter(); q=sp.run([exe[k]],capture_output=True); t[k]=min(t[k],time.perf_counter()-a); out.add((q.returncode,q.stdout))
print('outputs',len(out)); b=t['plain','base']
for (v,g),x in t.items(): print(f'SCAN {v:11}{g:6} {x*1e3:8.1f} {x/b:.3f}')
