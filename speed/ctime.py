"""Instructions of the compiler itself for programs/large, before and now, with and without --release; and the size of the programs made."""
import subprocess as sp, re, glob, os
tot={}
for f in sorted(glob.glob('programs/large/*.rs')):
    n=os.path.basename(f)[:-3]; row=[]
    for m in ('', '--release'):
        v=[]
        for p in ('before','now'):
            r=sp.run(['valgrind','--tool=cachegrind','--cache-sim=no','--cachegrind-out-file=/dev/null','./'+p,'build','--no-daemon']+m.split()+[f,'-o',f'./{n}.{p}'],capture_output=True,text=True)
            v.append(sum(int(x.replace(',','')) for x in re.findall(r'I\s+refs:\s+([\d,]+)',r.stderr))); tot[m,p]=tot.get((m,p),0)+v[-1]
            s=os.path.getsize(f'./{n}.{p}'); tot[m,p,'size']=tot.get((m,p,'size'),0)+s; v.append(s)
        row.append(f'{m or "debug":10} {v[0]/1e6:9.2f} {v[2]/1e6:9.2f} {v[2]/v[0]:.4f}  bytes {v[1]:7} {v[3]:7} {v[3]/v[1]:.4f}')
    print(f'{n:10}',' | '.join(row),flush=True)
for m in ('','--release'): print(m or 'debug','instructions',round(tot[m,'now']/tot[m,'before'],5),'bytes',round(tot[m,'now','size']/tot[m,'before','size'],5))
