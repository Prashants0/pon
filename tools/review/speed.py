import pathlib,statistics,time,subprocess as sp,sys,random
def run(cmd):
    t=time.perf_counter()
    p=sp.run(cmd,capture_output=True,timeout=90)
    if p.returncode: raise Exception((cmd,p.stderr[:200]))
    return time.perf_counter()-t,p.stdout
files=sorted(pathlib.Path('crates/pon_fuzz/bench').glob('*.pon'))
tools=['./before','./after']
for f in files:
    for i,t in enumerate(tools): run([t,'build','--no-daemon','--release',f,'-o','x'+str(i)])
    run(['rustc','-O','--edition=2024','-Awarnings','--crate-name','bench',f,'-o','x2'])
    times=[[],[],[]];outputs=set()
    for j in range(5):
        for i in ([0,1,2] if j%2==0 else [2,1,0]):
            d,s=run(['./x'+str(i)])
            times[i].append(d);outputs.add(s)
    a,b,c=map(statistics.median,times)
    print('speed',f.stem,round(a/c,3),round(b/c,3),round(b/a,3),len(outputs),flush=True)
for f in [*files, *sorted(pathlib.Path('programs/large').glob('*.rs'))]:
    times=[[],[]]
    try:
        for j in range(7):
            for i in ([0,1] if j%2==0 else [1,0]):
                times[i].append(run([tools[i],'check','--no-daemon',f])[0])
        a,b=map(statistics.median,times)
        print('check',f.stem,round(a*1000,3),round(b*1000,3),round(b/a,3),flush=True)
    except Exception as e: print('skipped',f,str(e)[:130])
