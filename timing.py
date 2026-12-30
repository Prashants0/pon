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
try:
 put('a.rs','#[test] fn slow() { std::fs::write("here", "1").unwrap(); std::thread::sleep(std::time::Duration::from_millis(600)); }')
 put('b.rs',''.join('fn foo%d() -> i32 { %d }\n'%(j,j) for j in range(100000)))
 print('warm',go('check','a.rs','--time'))
 c=sp.Popen([pon,'test','a.rs','--timeout','0.25','--time'],stdout=sp.PIPE,stderr=sp.PIPE)
 for _ in range(500):
  if P('here').exists():break
  time.sleep(.002)
 print('other',go('check','b.rs','--time'))
 print('overlap',c.communicate(timeout=10),c.returncode)
 print('direct',go('test','--no-daemon','a.rs','--timeout','0.25','--time'))
 put('x.rs','#[test] fn a() { let p=std::env::current_exe().unwrap().with_file_name("my_tmp"); assert!(!p.exists()); std::fs::write(p, "1").unwrap(); }')
 for _ in range(2):print('residue',compare('test','x.rs'))
finally:print('stop',go('stop'))
