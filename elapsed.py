import os,tempfile,subprocess as sp,pathlib,concurrent.futures as cf,time
P=pathlib.Path
win=os.name=='nt'
pon=P('target/debug/pon.exe' if win else 'target/debug/pon').resolve()
tmpctx=tempfile.TemporaryDirectory(dir="/tmp")
root=P(tmpctx.name)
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
 put('a.rs','#[test] fn t() {std::fs::write("here","1").unwrap(); std::thread::sleep(std::time::Duration::from_millis(150));}')
 r=go('check','a.rs','--time')
 print('warm',r,flush=True)
 assert b'(background process)' in r[2]
 put('b.rs',''.join('fn foo%d() -> i32 { %d }\n'%(j,j) for j in range(110000)))
 for flags in [['--no-daemon'],[]]:
  t=time.monotonic()
  c=sp.Popen([pon,'test','a.rs','--time','--json',*flags],stdout=sp.PIPE,stderr=sp.PIPE)
  for i in range(2000):
   if P('here').exists():break
   time.sleep(.002)
  assert P('here').exists()
  if not flags:
   other=go('check','b.rs','--time')
   print('other',other,flush=True)
   assert other[0]==0 and b'(background process)' in other[2]
  out,err=c.communicate(timeout=10)
  row=json.loads(out.splitlines()[0])
  print('elapsed',flags,row,err,time.monotonic()-t,flush=True)
  assert c.returncode==0 and row['status']=='passed' and 149<=row['ms']<700
  if not flags:assert b'(background process)' in err
  P('here').unlink()
finally:print(go('stop'))
