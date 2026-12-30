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
 print('startup',go('check','nonexistent'),flush=True)
 slow='''#[test] fn slow() { std::fs::write("started", "1").unwrap(); std::thread::sleep(std::time::Duration::from_millis(1700)); }'''
 old='''#[test]
#[should_panic(expected="red")]
fn a() { panic!("red"); }
'''
 new=old.replace('expected="red"','expected="bad"')
 put('t.rs',old+slow)
 c=sp.Popen([pon,'test','t.rs','--time'],stdout=sp.PIPE,stderr=sp.PIPE)
 for i in range(500):
  if P('started').exists() or c.poll()!=None:break
  time.sleep(.01)
 put('t.rs',new)
 print('edited',go('test','t.rs','--time'),'running',c.poll(),flush=True)
 print('old',c.communicate(timeout=10),flush=True)
 print('after',compare('test','t.rs'),flush=True)
 put('name.rs','fn main() {println!("{}",file!());}')
 for name in ('name.rs','./name.rs',str(root/'name.rs')):
  print('name',compare('run',name),flush=True)
 if win:
  for d in ['AAA','BBB']:
   P(d).mkdir()
   put(d+'/m.rs','#[test] fn a() { assert!(std::env::current_exe().unwrap().starts_with(std::env::var("TMP").unwrap())); }')
   print('temp',compare('test',d+'/m.rs',env=dict(os.environ,TMP=str(root/d))),flush=True)
  for i in range(4):
   put('a.rs','#[test] fn a() {std::thread::sleep(std::time::Duration::from_millis(70));}')
   put('b.rs',''.join('fn foo%d() -> i32 { %d }\n'%(j,j) for j in range(45000+i)))
   c=sp.Popen([pon,'test','a.rs','--timeout','0.2','--time'],stdout=sp.PIPE,stderr=sp.PIPE)
   time.sleep(.03)
   print('blocking',go('check','b.rs','--time'),c.communicate(),flush=True)
finally:print('stop',go('stop'))
