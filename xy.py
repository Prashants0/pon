import subprocess as sp, os, sys, pathlib
tests={

'err':r'''fn main(){println!("{:?}",std::io::Error::from_raw_os_error(5).kind());}''',
'pipe':r'''use std::io::Write;fn main(){ let e=std::io::stdout().write_all(b"x\n").unwrap_err(); eprintln!("{:?} {:?}",e.kind(),e.raw_os_error());}''',
'sleep':r'''use std::time::{Duration,Instant};fn main(){let d=Duration::from_millis(2);for _ in 0..100{let t=Instant::now();std::thread::sleep(d);if t.elapsed()<d{println!("early");return;}}println!("ok");}''',
'badenv':r'''fn main(){println!("{:?}",std::env::var("BAD"));}''',
'console':r'''fn main(){print!("é");}''',
'dir':r'''fn main(){println!("{:?}",std::env::set_current_dir("no-such-directory-xy").unwrap_err().raw_os_error());}''',
'time':r'''use std::time::{Duration,UNIX_EPOCH};fn main(){println!("{:?}",(UNIX_EPOCH+Duration::from_nanos(1)).duration_since(UNIX_EPOCH));}''',
}
os.makedirs('out',exist_ok=True)
for name,src in tests.items():
 f='out/'+name+'.rs'
 for mode in ['debug','release']:
  exe='out/'+name+mode+'.exe'
  if os.name!='nt':
   open(f,'w').write(src)
   r=sp.run(['target/debug/pon','build','--no-daemon','--target','x86_64-pc-windows-msvc',f,'-o',exe]+(['--release'] if mode=='release' else []))
   print(name,mode,r.returncode)
   continue
  if not os.path.isfile(exe):print('refused',name,mode);continue
  sp.run(['rustc','--edition=2024',f,'-o','out/r.exe']+(['-O'] if mode=='release' else []),check=True)
  def run(x,args):
   opts=dict(stdin=sp.PIPE,stdout=sp.PIPE,stderr=sp.PIPE)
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
   p=sp.Popen('prog '+args,executable=os.path.abspath(x),env=dict(os.environ,BAD='a\ud800',XY='é🤖',EMPTY='',ü='漢'),**opts)
   if name=='pipe':os.close(wr)
   out,err=p.communicate(b'a\x1ab\r\n',timeout=5)
   if name=='console':
    buf=ctypes.create_unicode_buffer(3)
    n=ctypes.c_ulong()
    if k.ReadConsoleOutputCharacterW(h,buf,2,0,ctypes.byref(n)):out=ascii(buf.value)
   return p.returncode,out,err[:100] if name=='pipe' else b''
  for args in (['"" a "b c" d\\\\ "😀"', 'a\ud800', 'a"""b"c', 'a\tb', 'a\rb','"a""b"'] if name=='args' else ['']):
   a,b=run('out/r.exe',args),run(exe,args)
   print('==',name,mode,ascii(args),'rustc',a,'Pon',b, 'DIFF' if a!=b else '')
