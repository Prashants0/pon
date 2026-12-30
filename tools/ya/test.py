import subprocess as sp,sys,os,pathlib
D=pathlib.Path(os.environ['D'])
pon=pathlib.Path('target/release/pon').resolve()
for name in sys.argv[1:]:
 for rel in [False,True]:
    for compiler in [['rustc','--edition=2024','-Awarnings']+['-O']*rel,[str(pon),'build','--no-daemon']+['--release']*rel]:
        print(name,rel,compiler[0].split('/')[-1],flush=True)
        try:
            out=sp.run(compiler+[name+'.rs','-o','run'],cwd=D,capture_output=True,timeout=60)
            if out.returncode: print(out.returncode,(out.stdout+out.stderr)[:500]); continue
            r=sp.run(['./run'],cwd=D,capture_output=True,timeout=4)
            print(r.returncode,r.stdout[:200],r.stderr[:120],flush=True)
            (D/(name+str(rel)+compiler[0].split('/')[-1])).write_bytes(r.stdout)
        except sp.TimeoutExpired: print('timeout',flush=True)
