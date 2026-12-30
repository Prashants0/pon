import os,tempfile,subprocess as sp,pathlib,concurrent.futures as cf,time
P=pathlib.Path
win=os.name=='nt'
pon=P('target/debug/pon.exe' if win else 'target/debug/pon').resolve()
root=P(tempfile.mkdtemp())
os.chdir(root)
tmp=root/'tmp'
tmp.mkdir()
os.environ.update(PON_SOCKET_DIR=str(root),TMP=str(tmp),PON_IDLE_MS='60000')
def go(*a,data=b'',**kw):
 r=sp.run([pon,*a],input=data,capture_output=True,timeout=45,**kw)
 return r.returncode,r.stdout,r.stderr
def compare(cmd,*a,**kw):
 r=go(cmd,*a,**kw)
 q=go(cmd,'--no-daemon',*a,**kw)
 if r!=q:print('DIFF',a,[(x,len(y),y[:150],z[:150]) for x,y,z in (r,q)],flush=True)
 return r
def put(f,s):P(f).write_text(s,encoding='utf8')
import json,collections
try:
 put('a.rs','fn main(){}')
 r=go('check','a.rs','--time')
 print('warm',r)
 assert b'(background process)' in r[2]
 for delay,limit in [(3,.001),(7,.002),(13,.010),(25,.020),(50,.025)]:
  s='#[test] fn t() { let start = std::time::Instant::now(); while start.elapsed().as_millis() < %d {} }'%delay
  put('t.rs',s)
  for flags in [[],['--no-daemon']]:
   rows=[]
   for _ in range(25):
    r=go('test','t.rs','--timeout',str(limit),'--json','--time',*flags)
    if not flags:assert b'(background process)' in r[2],r
    row=json.loads(r[1].splitlines()[0])
    assert 'status' in row,r
    rows.append((row['status'],row['ms'],r[0]))
   print('short',delay,limit,flags,collections.Counter(x[0] for x in rows),[x for x in rows if x[0]=='passed'][:5],flush=True)
   assert all(status=="timed-out" and code==1 for status,ms,code in rows),rows
finally:print(go('stop'))
