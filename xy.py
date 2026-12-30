import subprocess as sp, os, sys, pathlib
tests={
'args':r'''fn main(){ for a in std::env::args(){ println!("{:?}",a); } }''',
'env':r'''fn main(){ println!("{:?} {:?} {:?}",std::env::var("xy"),std::env::var("EMPTY"),std::env::var("Ü")); }''',
'path':r'''fn main(){ let p=std::path::Path::new(r"C:\foo\bar"); println!("{} {:?}",p.is_absolute(),p.file_name()); }''',
'stack':r'''fn main(){let mut a=[0u8;131072]; let n=std::env::args().count(); a[n]=17; println!("{}",a[0]+a[n]);}''',
'stdin':r'''fn main(){let mut s=String::new();println!("{:?}",std::io::stdin().read_line(&mut s));println!("{:?}",s);}''',
'cwd':r'''fn main(){println!("{:?}",std::env::current_dir().unwrap().parent());}''',
'panic':r'''fn main(){panic!("test");}''',
'abort':r'''fn main(){std::process::abort();}''',
'paths':r'''use std::path::Path;
fn main(){for s in std::env::args().skip(1){let p=Path::new(&s);
println!("{:?} {} {} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",s,p.is_absolute(),p.has_root(),p.parent(),p.file_name(),p.file_stem(),p.extension(),p.join("../x"),p.join(r"\z"),p.strip_prefix("C:"));
for c in p.components(){print!("{:?}|",c);} println!();
for c in p.components().rev(){print!("{:?}|",c);} println!();}}''',
'files':r'''use std::fs::{self,OpenOptions};use std::io::{Write,Seek,SeekFrom};
fn main(){fs::create_dir_all("a/b").unwrap();fs::write("a/b/é","abcdef").unwrap();
let mut f=OpenOptions::new().append(true).read(true).open("a/b/é").unwrap();
f.seek(SeekFrom::Start(0)).unwrap();f.write_all(b"X").unwrap();
println!("{:?} {}",fs::read_to_string("a/b/é"),f.metadata().unwrap().len());
println!("{:?}",OpenOptions::new().write(true).create_new(true).open("a/b/é").unwrap_err().kind());
fs::write("a/b/to","old").unwrap();println!("{:?}",fs::rename("a/b/é","a/b/to"));
println!("{:?}",fs::read_to_string("a/b/to"));drop(f);
let mut p=fs::metadata("a/b/to").unwrap().permissions();p.set_readonly(true);fs::set_permissions("a/b/to",p).unwrap();
println!("{:?} {:?}",fs::metadata("a/b/to").unwrap().permissions().readonly(),fs::remove_dir_all("a"));}''',
'entry':r'''use std::fs;fn main(){fs::create_dir("d").unwrap();fs::write("d/f","abc").unwrap();let e=fs::read_dir("d").unwrap().next().unwrap().unwrap();fs::write("d/f","z").unwrap();println!("{:?}",e.metadata().map(|m|m.len()));fs::remove_file("d/f").unwrap();println!("{:?}",e.metadata().map(|m|m.len()));}''',
'link':r'''use std::fs; fn main(){for x in ["link","junc","dangling"]{println!("{} {:?} {:?} {:?}",x,fs::read_link(x),fs::symlink_metadata(x).map(|m|m.is_symlink()),fs::metadata(x).map(|m|m.is_dir()));}println!("{:?} {}",fs::remove_dir_all("junc"),std::path::Path::new("real/test").exists());}''',
'options':r'''use std::fs::{self,OpenOptions};fn main(){for i in 0..64{fs::write("f","abc").unwrap();let r=OpenOptions::new().read(i&1!=0).write(i&2!=0).append(i&4!=0).truncate(i&8!=0).create(i&16!=0).create_new(i&32!=0).open("f");println!("{} {:?}",i,r.map(|f|f.metadata().unwrap().len()).map_err(|e|(e.kind(),e.raw_os_error())));}}''',
'frame':r'''fn f(n:usize)->u8{let mut a=[0u8;4080];a[n]=17;a[0]}fn main(){println!("{}",f(1));}''',

'err':r'''fn main(){println!("{:?}",std::io::Error::from_raw_os_error(5).kind());}''',
'pipe':r'''use std::io::Write;fn main(){ let e=std::io::stdout().write_all(b"x\n").unwrap_err(); eprintln!("{:?} {:?}",e.kind(),e.raw_os_error());}''',
'sleep':r'''use std::time::{Duration,Instant};fn main(){let d=Duration::from_millis(2);for _ in 0..100{let t=Instant::now();std::thread::sleep(d);if t.elapsed()<d{println!("early");return;}}println!("ok");}''',
'badenv':r'''fn main(){println!("{:?}",std::env::var("BAD"));}''',
'console':r'''fn main(){print!("é");}''',
'dir':r'''fn main(){println!("{:?}",std::env::set_current_dir("no-such-directory-xy").unwrap_err().raw_os_error());}''',
'time':r'''use std::time::{Duration,UNIX_EPOCH};fn main(){println!("{:?}",(UNIX_EPOCH+Duration::from_nanos(1)).duration_since(UNIX_EPOCH));}''',
}
os.makedirs('out',exist_ok=True)
tests={
'instant':r'''use std::time::{Duration,Instant};fn main(){let t=Instant::now();println!("{:?}",t.checked_duration_since(t+Duration::from_nanos(1)));}''',
'link':r'''use std::fs;fn main(){let a=fs::symlink_metadata("link").unwrap().file_type();let b=fs::symlink_metadata("junc").unwrap().file_type();println!("{} {:?} {:?}",a==b,a,b);println!("{:?} {}",fs::remove_dir_all("junc"),std::path::Path::new("real/test").exists());}''',
'debug':r'''fn main(){let m=std::fs::metadata(".").unwrap();println!("{:?} {:?}",m.file_type(),m.permissions());}''',
'copy':r'''use std::fs;fn main(){fs::write("a","abcdef").unwrap();fs::write("a:extra","b").unwrap();println!("{:?}",fs::copy("a:extra","b"));println!("{:?}",fs::copy("a","b:other"));println!("{:?}",fs::read("b:other"));}''',
'errors':r'''fn main(){for n in 0..16000{let e=std::io::Error::from_raw_os_error(n);println!("{} {:?}",n,e.kind());}}''',
'consolein':r'''fn main(){let mut s=String::new();println!("{:?}",std::io::stdin().read_line(&mut s)); println!("{} {}",s.contains("😀"),s.contains("�"));}''',
'frame':tests['frame'],'stdin':tests['stdin']
}
tests={k:v for k,v in tests.items() if k in ['instant','link','consolein']}
tests['entry']=open('entry.rs').read()
for f in pathlib.Path('programs/usage').glob('w0[78]*rs'):tests[f.stem]=f.read_text(encoding='utf8')
tests.update({
'proc':r'''use std::process::{Command,Stdio};use std::{env,fs};
fn main(){let a:Vec<_>=env::args().skip(1).collect();if !a.is_empty(){println!("{:?} {:?} {:?}",a,env::var("Key"),env::current_dir().unwrap().file_name());return;}
let me=env::current_exe().unwrap();fs::create_dir("sub").unwrap();fs::copy(&me,"sub/other.exe").unwrap();
for x in ["other","other.exe","./other","sub/other","sub/other.exe","missing."]{
let r=Command::new(x).current_dir("sub").env("Path","sub").env("key","v").env("KEY","w").args(["x y\\","",r#"a\\"q"#,"é"]).output();println!("{} {:?}",x,r.map(|o|o.stdout).map_err(|e|(e.kind(),e.raw_os_error())));}
for key in ["","KEY","k=e"]{println!("{:?}",Command::new(&me).env(key,"v").arg("a").output().map(|o|o.status.code()).map_err(|e|(e.kind(),e.raw_os_error())));}
for n in [259,65536,-1,-2147483648]{let mut p=Command::new("cmd").args(["/d","/c",&format!("exit {n}")]).stdout(Stdio::null()).spawn().unwrap();let s=p.wait().unwrap();println!("{s} {:?} {:?} {:?}",s.code(),p.try_wait(),p.kill());}
}''',
'batch':r'''use std::{process::Command,fs};fn main(){fs::write("a b.cmd","@echo off\r\necho [%1] [%2]\r\n").unwrap();for x in ["","hi","a b\\","a b\\\\","x\\","x\tb","x%PATH%","x\"y","a\r","x\n","a!","🐧"]{let r=Command::new("./a b.cmd").args([x,"end"]).output();println!("{:?}",r.map(|o|o.stdout).map_err(|e|(e.kind(),e.to_string())));}}''',
'pipes':r'''use std::{env,process::{Command,Stdio},io::{Read,Write}};fn main(){if env::args().count()>1{let mut a=Vec::new();std::io::stdin().read_to_end(&mut a).unwrap();for _ in 0..16{std::io::stdout().write_all(&a).unwrap();std::io::stderr().write_all(&a).unwrap();}return;}let mut p=Command::new(env::current_exe().unwrap()).arg("x").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();p.stdin.take().unwrap().write_all(&vec![65;262144]).unwrap();let o=p.wait_with_output().unwrap();println!("{} {} {}",o.status,o.stdout.len(),o.stderr.len());}''',
'sock':r'''use std::net::{UdpSocket,TcpListener,TcpStream,Shutdown};use std::io::{Read,Write};use std::time::Duration;
fn main(){for addr in ["127.0.0.1:0","[::1]:0"]{let u=UdpSocket::bind(addr).unwrap();for n in [0,1,1000001,1999999,2500001]{println!("{:?} {:?}",u.set_read_timeout(Some(Duration::from_nanos(n))),u.read_timeout());}
let mut b=[0;32];u.set_nonblocking(true).unwrap();println!("{:?}",u.recv(&mut b));println!("{:?}",u.send_to(&vec![0;66000],u.local_addr().unwrap()));
let l=TcpListener::bind(addr).unwrap();let mut a=TcpStream::connect(l.local_addr().unwrap()).unwrap();let(mut c,_)=l.accept().unwrap();println!("{:?} {:?}",a.set_ttl(42),a.ttl());println!("{:?}",a.shutdown(Shutdown::Read));println!("{:?} {:?}",a.read(&mut b),a.peek(&mut b));println!("{:?}",a.shutdown(Shutdown::Both));println!("{:?} {:?}",a.write(b"x"),c.read(&mut b));}}''',
'handles':r'''use std::process::Command;fn main(){for _ in 0..80{let _=Command::new("cmd").args(["/d","/c","exit 0"]).output().unwrap();}println!("done");std::thread::sleep(std::time::Duration::from_millis(600));}''',
})

tests={k:v for k,v in tests.items() if k in ['proc','batch']}
tests.update({
'envcase':r'''use std::{process::Command,env};fn main(){if env::args().count()>1{for (k,v) in env::vars(){if k.eq_ignore_ascii_case("xykey"){println!("{k}={v}");}}return;}let o=Command::new(env::current_exe().unwrap()).env("XyKey","first").env("XYKEY","second").arg("x").output().unwrap();println!("{:?}",String::from_utf8(o.stdout));}''',
'leak':r'''use std::process::{Command,Stdio};fn main(){for n in 0..6{for _ in 0..20{let mut c=Command::new("cmd");c.args(["/d","/c","exit 0"]);match n{0=>{c.status().unwrap();},1=>{c.stdin(Stdio::piped()).status().unwrap();},2=>{c.stdout(Stdio::piped()).status().unwrap();},3=>{c.stdout(Stdio::piped()).spawn().unwrap().wait_with_output().unwrap();},4=>{c.output().unwrap();},_=>{c.stdin(Stdio::null()).status().unwrap();}}}println!("phase {n}");std::thread::sleep(std::time::Duration::from_millis(200));}}''',
'wsaleak':r'''use std::net::UdpSocket;fn main(){for n in 0..4{for _ in 0..1000{let _u=UdpSocket::bind("127.0.0.1:0").unwrap();}println!("phase {n}");std::thread::sleep(std::time::Duration::from_millis(200));}}''',
'readpipe':r'''use std::{io::{Read,Write},process::{Command,Stdio},env,time::Duration};fn main(){if env::args().count()>1{std::thread::sleep(Duration::from_millis(100));let mut b=vec![];std::io::stdin().read_to_end(&mut b).unwrap();std::io::stdout().write_all(&b).unwrap();return;}let mut c=Command::new(env::current_exe().unwrap()).arg("a").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();println!("{:?}",c.stdin.take().unwrap().write_all(&vec![42;1000000]));let mut b=vec![];println!("{:?}",c.stdout.take().unwrap().read_to_end(&mut b));println!("{:?}",c.wait());}''',
})

tests['resolvefirst']=r'''use std::net::{ToSocketAddrs,UdpSocket};fn main(){for _ in 0..4{println!("{:?}",("localhost",1234).to_socket_addrs().map(|mut a|a.any(|x|x.ip().is_loopback())));println!("{}",UdpSocket::bind("127.0.0.1:0").is_ok());}}'''
tests['mixed']=r'''use std::process::{Command,Stdio};use std::io::{Read,Write};use std::env;
fn main(){if env::args().count()>1{let mut s=vec![];std::io::stdin().read_to_end(&mut s).unwrap();std::io::stderr().write_all(&s).unwrap();return;}
let mut c=Command::new(env::current_exe().unwrap()).arg("child").stdin(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();c.stdin.take().unwrap().write_all(&vec![7;200000]).unwrap();let mut b=[0;31];c.stderr.as_mut().unwrap().read_exact(&mut b).unwrap();let o=c.wait_with_output().unwrap();println!("{} {} {}",o.status,o.stderr.len(),o.stderr.iter().all(|&n|n==7));}'''
for f in pathlib.Path('programs/usage').glob('w0[78]*rs'):tests[f.stem]=f.read_text(encoding='utf8')

for name,src in tests.items():
 f='out/'+name+'.rs'
 for mode in ['debug','release']:
  exe='out/'+name+mode+'.exe'
  if True:
   open(f,'w').write(src)
   r=sp.run(['target/debug/pon.exe','build','--no-daemon','--target','x86_64-pc-windows-msvc',f,'-o',exe]+(['--release'] if mode=='release' else []))
   print(name,mode,r.returncode)
  if not os.path.isfile(exe):print('refused',name,mode);continue
  sp.run(['rustc','--edition=2024',f,'-o','out/r.exe']+(['-O'] if mode=='release' else []),check=True)
  def run(x,args):
   opts=dict(stdin=sp.PIPE,stdout=sp.PIPE,stderr=sp.PIPE)
   if name=='consolein':
    import ctypes as c,msvcrt,struct
    k=c.windll.kernel32
    k.AllocConsole()
    fi=open('CONIN$','rb')
    h=c.c_void_p(msvcrt.get_osfhandle(fi.fileno()))
    k.FlushConsoleInputBuffer(h)
    events=b''.join(struct.pack('<HxxIHHHHI',1,1,1,13 if u==13 else 0,0,u,0) for u in [97]*1023+[0xd83d,0xde00,13])
    n=c.c_ulong()
    print('events',k.WriteConsoleInputW(h,events,len(events)//20,c.byref(n)),n.value)
    opts['stdin']=fi
   import tempfile
   tmp=tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
   opts['cwd']=tmp.name
   if name=='link':
    root=pathlib.Path(tmp.name)
    (root/'real').mkdir();(root/'real/test').write_text('x')
    sp.run(['cmd','/c','mklink','/J','junc','real'],cwd=tmp.name,stdout=sp.PIPE)
    try:os.symlink('real/test',root/'link');os.symlink('absent',root/'dangling')
    except OSError:print('no symlink support')
   if name=='paths':
    args=sp.list2cmdline([p+s for p in ['', 'C:', 'c:\\', '\\\\server\\share','\\\\?\\C:', '\\\\?\\UNC\\srv\\shr','\\\\.\\pipe','//server/share','\\\\?\\C:/dir','\\\\?\\UNC/a/b','\\\\?\\foo','\\\\?\\','\\\\server'] for s in ['', '.', '.\\bar','..','a.b.c','/foo','\\foo\\..\\z','\\a/./b','\\','/','\\.','\\..','\\foo.','\\..foo','\\a\\.\\b\\']])
   if name=='console':
    import ctypes
    k=ctypes.windll.kernel32
    k.AllocConsole()
    k.SetConsoleOutputCP(437)
    con=open('CONOUT$','wb')
    import msvcrt
    h=ctypes.c_void_p(msvcrt.get_osfhandle(con.fileno()))
    k.SetConsoleCursorPosition(h,0)
    opts['stdout']=con
   if name=='pipe':
    rd,wr=os.pipe();os.close(rd);opts['stdout']=wr
   p=sp.Popen('prog '+args,executable=os.path.abspath(x),env=dict(os.environ,XY='é🤖',EMPTY='',ü='漢'),**opts)
   if name in ('leak','wsaleak'):
    import ctypes as ct,time
    counts=[]
    for line in p.stdout:
     n=ct.c_ulong()
     ct.windll.kernel32.GetProcessHandleCount(ct.c_void_p(int(p._handle)),ct.byref(n))
     counts.append(n.value)
    print('handles',x,max(counts or [0]),counts)
   if name=='pipe':os.close(wr)
   try:out,err=p.communicate(None if name=="consolein" else b"a\x1ab\r\n",timeout=30)
   except sp.TimeoutExpired:p.kill();return -1,b"timeout",b""
   if name=='console':
    buf=ctypes.create_unicode_buffer(3)
    n=ctypes.c_ulong()
    if k.ReadConsoleOutputCharacterW(h,buf,2,0,ctypes.byref(n)):out=ascii(buf.value)
   return p.returncode,out,err[:100] if name=='pipe' else b''
  for args in (['"" a "b c" d\\\\ "😀"', 'a\ud800', 'a"""b"c', 'a\tb', 'a\rb','"a""b"'] if name=='args' else ['']):
   a,b=run('out/r.exe',args),run(exe,args)
   print("==",name,mode,ascii(args),a[0],b[0],"DIFF" if a!=b else "OK",flush=True)
   if a!=b or a[0]!=0:
    import itertools
    rows=[(i,x,y) for i,(x,y) in enumerate(itertools.zip_longest((a[1] or a[2]).splitlines(),(b[1] or b[2]).splitlines())) if x!=y]
    for row in rows[:24]:print("mismatch",row)
