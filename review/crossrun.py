import subprocess,re,os,sys
S=[l.rstrip('\n') for l in open('stm.txt')]; os.environ['PON_IRCHECK']='tmp/bad'
def gen(kind,skip): open('tmp/g.rs','w').write(subprocess.run(['python3','gencross.py',kind,*map(str,skip)],capture_output=True,text=True).stdout)
def lines(err,pat): return {int(m)-4 for m in re.findall(pat,err)}
skip=set()
for tool,cmd in (('rustc',['rustc','--edition','2024','-Awarnings','--error-format=short','tmp/g.rs','-o','tmp/g']),('pon',['./ponck','build','--no-daemon','tmp/g.rs','-o','tmp/gp'])):
    for _ in range(14):
        gen('print',skip); ls=open('tmp/g.rs').read().split('\n')
        if os.path.exists('tmp/bad'): os.remove('tmp/bad')
        r=subprocess.run(cmd,capture_output=True,text=True); err=r.stdout+r.stderr
        if r.returncode==0: break
        at={int(x) for x in re.findall(r'g\.rs:(\d+)',err)}; new=set()
        if tool=='pon' and _==0: print(err[:400])
        for a in at:
            m=re.match(r'fn g(\d+)\(',ls[a-1]) or re.match(r' g(\d+)\(',ls[a-1]); new|={int(m[1])} if m else set()
        if not new-skip: print(tool,err[:600]); break
        print(tool,'refuses',[S[k] for k in sorted(new)]); skip|=new
def used():
    if not os.path.exists('tmp/bad'): return []
    return sorted({int(x) for x in re.findall(r'fn \d+ Some\("(\d+) ',open('tmp/bad').read())})
for kind in ('print','call','bin','lit','loop'):
    gen(kind,skip)
    if os.path.exists('tmp/bad'): os.remove('tmp/bad')
    r=subprocess.run(['./ponck','build','--no-daemon','tmp/g.rs','-o','tmp/gp'],capture_output=True,text=True)
    print(kind,r.returncode,(r.stdout+r.stderr)[:200].strip(),len(S)-len(skip),'forms, crossing:',[S[k] for k in used()], open('tmp/bad').read().count('fn ') if os.path.exists('tmp/bad') else 0)
