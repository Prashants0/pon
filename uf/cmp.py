#!/usr/bin/env python3
"""cmp.py FILE.rs [N cases, default from '// cases: N' line] : rustc against Pon, both modes, with and without all cleanup, guarded."""
import os,re,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S=os.environ.get('SS'); W=S+'/uf'; PON=os.environ.get('PON',os.getcwd()+'/target/release/pon')
def run(cmd,env=None,t=20):
    e=dict(os.environ); e.update(env or {})
    try: r=subprocess.run(cmd,capture_output=True,env=e,timeout=t,stdin=subprocess.DEVNULL); return r.returncode,r.stdout,r.stderr
    except subprocess.TimeoutExpired: return 'timeout',b'',b''
def norm(b):
    t=b.decode('utf8','replace')
    t=re.sub(r"thread '(\w+)' \(\d+\) ","",t)
    t=re.sub(r"note: .*(BACKTRACE|backtrace).*\n?","",t)
    t=re.sub(r"\S*?(\w+)\.(rs|pon):(\d+):(\d+)",r"F:\3:\4",t)
    t=re.sub(r"stack backtrace:\n(\s+\d+: .*\n(\s+at .*\n)?)*","",t)
    t=re.sub(r"panicked at F:\d+:\d+:\npanic in a destr","panic in a destr",t)
    return re.sub(r"\n+","\n",t).strip()
def main(path):
    src=open(path).read(); m=re.search(r'// cases: (\d+)',src); n=int(m[1]) if m else 1
    base=os.path.splitext(os.path.basename(path))[0]; d=f'{W}/out/{base}'; os.makedirs(d,exist_ok=True)
    jobs={}
    for rel in (0,1):
        jobs[f'r{rel}']=(['rustc','--edition=2024','-Awarnings','-Cdebuginfo=0',path,'-o',f'{d}/r{rel}']+(['-O'] if rel else ['-Cincremental='+d+'/inc'] if 0 else []),{})
        fl=['--release'] if rel else []
        jobs[f'p{rel}']=([PON,'build',*fl,'--no-daemon',path,'-o',f'{d}/p{rel}'],{})
        jobs[f'a{rel}']=([PON,'build',*fl,'--no-daemon',path,'-o',f'{d}/a{rel}'],{'PON_TEST_UNWIND':'1'})
    with ThreadPoolExecutor(4) as ex:
        got=dict(zip(jobs,ex.map(lambda j:run(j[0],j[1],50),jobs.values())))
    bad=0
    for k,(c,o,e) in got.items():
        if c!=0: print(f'{base}: BUILD {k} {c}:', (o+e).decode('utf8','replace')[:1800] if not bad else ''); bad+=1
    if bad: return 1
    def case(x):
        i,rel=x; out=[]
        c,o,e=run([f'{d}/r{rel}',str(i)])
        for k in ('p','a'):
            c2,o2,e2=run([f'{d}/{k}{rel}',str(i)])
            if (c,o)!=(c2,o2): out.append(f'{base} case {i} {k}{rel}: exit {c} / pon {c2}\n  rust: {o.decode()!r}\n  pon : {o2.decode()!r}\n  stderr rust {norm(e)!r}\n  stderr pon  {norm(e2)!r}')
            elif norm(e)!=norm(e2): out.append(f'{base} case {i} {k}{rel}: STDERR\n  rust {norm(e)!r}\n  pon  {norm(e2)!r}')
            note=f'{d}/note{k}{rel}_{i}'
            if os.path.exists(note): os.remove(note)
            c3,o3,e3=run([f'{d}/{k}{rel}',str(i)],{'PON_SYSTEM_MALLOC':'1','DYLD_INSERT_LIBRARIES':W+'/guard.dylib','PON_GUARD':note})
            if (c2,o2)!=(c3,o3) or b'guard:' in e3: out.append(f'{base} case {i} {k}{rel}: GUARD exit {c3} {e3.decode()[-300:]!r}')
            elif k=='a' and os.path.exists(note):
                t=open(note).read()
                if not t.startswith('0 0'): out.append(f'{base} case {i} {k}{rel}: LEAK {t.strip()}')
            if os.path.exists(note): os.remove(note)
        return out
    with ThreadPoolExecutor(4) as ex: res=[y for x in ex.map(case,[(i,r) for i in range(n) for r in (0,1)]) for y in x]
    print(f'{base}: {n} cases, {len(res)} differences'); print('\n'.join(res[:int(os.environ.get("MAX","12"))]))
    return bool(res)
if __name__=='__main__': sys.exit(any([main(p) for p in sys.argv[1:]]))
