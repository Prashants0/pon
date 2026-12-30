import subprocess as sp, os, sys, pathlib
tests={
'args':r'''fn main(){ for a in std::env::args(){ println!("{:?}",a); } }''',
'env':r'''fn main(){ println!("{:?} {:?} {:?}",std::env::var("xy"),std::env::var("EMPTY"),std::env::var("Ü")); }''',
'path':r'''fn main(){ let p=std::path::Path::new(r"C:\foo\bar"); println!("{} {:?}",p.is_absolute(),p.file_name()); }''',
'pipe':r'''fn main(){println!("hello");}''',
'stack':r'''fn main(){let mut a=[0u8;131072]; let n=std::env::args().count(); a[n]=17; println!("{}",a[0]+a[n]);}''',
'stdin':r'''fn main(){let mut s=String::new();println!("{:?}",std::io::stdin().read_line(&mut s));println!("{:?}",s);}''',
'cwd':r'''fn main(){println!("{:?}",std::env::current_dir().unwrap().parent());}''',
'panic':r'''fn main(){panic!("test");}''',
'abort':r'''fn main(){std::process::abort();}''',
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
   if name=='pipe':
    rd,wr=os.pipe();os.close(rd);opts['stdout']=wr
   p=sp.Popen('prog '+args,executable=os.path.abspath(x),env=dict(os.environ,XY='é🤖',EMPTY='',ü='漢'),**opts)
   if name=='pipe':os.close(wr)
   out,err=p.communicate(b'a\x1ab\r\n',timeout=5)
   return p.returncode,out,err[:100] if name=='pipe' else b''
  for args in (['"" a "b c" d\\\\ "😀"', 'a\ud800', 'a"""b"c', 'a\tb', 'a\rb','"a""b"'] if name=='args' else ['']):
   a,b=run('out/r.exe',args),run(exe,args)
   print('==',name,mode,ascii(args),'rustc',a,'Pon',b, 'DIFF' if a!=b else '')
