import subprocess as sp,os,tempfile,pathlib,concurrent.futures,shutil
P=pathlib.Path
pon=P('target/debug/pon.exe').resolve()
base=P(tempfile.mkdtemp())/'a b 漢'
base.mkdir()
tmp=base/'tmp';tmp.mkdir()
os.chdir(base)
def go(*args):
 p=sp.run(args,capture_output=True,env=dict(os.environ,TMP=str(tmp)),timeout=35)
 return p.returncode,p.stdout[:300],p.stderr[:450]
def run(*args):return go(pon,*args)
src='fn main(){\r\n let s = "aa\r\nbb";\r\n let r = r#"x\r\ny"#;\r\n println!("{:?} {:?}",s,r);\r\n}\r\n'
f=base/'a é.rs'; f.write_bytes(src.encode())
print('ref',go('rustc','--edition=2024','--crate-name','base',f,'-o','ref.exe'),go(base/'ref.exe'))
long=base/('big'*51)/('deep'*40)/'a.rs'
long.parent.mkdir(parents=True);shutil.copy(f,long)
unc='\\\\localhost\\'+str(base.drive)[0]+'$'+str(f)[2:]
for q in [f,long,unc]:
 print('path',str(q)[:65],os.path.isfile(q))
 if not os.path.isfile(q):continue
 for mode in [[],['--release']]:
  print('run',run('run',*mode,q))
  print('build',run('build',*mode,q,'-o','out.exe'))
  if P('out.exe').exists():print('exe',go(base/'out.exe'));P('out.exe').unlink()
print('check',run('check',f))
for code in [259,300,-1,-1073741819]:
 P('exit.rs').write_text('fn main(){std::process::exit('+str(code)+');}')
 print('exit',code,run('run','exit.rs'))
P('bad.rs').write_bytes('fn main(){\r\n let x:i32="abc";\r\n}\r\n'.encode())
print('diag',run('check','--json','bad.rs'),go('rustc','--edition=2024','bad.rs'))
P('t.rs').write_bytes(b'#[test]\r\nfn good(){assert_eq!(1,1);}\r\n')
print('test',run('test','t.rs'))
with concurrent.futures.ThreadPoolExecutor(2) as pool:
 print('parallel',list(pool.map(lambda i:run('run',f),range(2))))
print('tmp',list(tmp.iterdir()))
ro=base/'ro';ro.mkdir();shutil.copy(f,ro/'a.rs')
who=sp.check_output('whoami',text=True).strip()
print('acl',go('icacls',ro,'/deny',who+':(W)'))
print('readonly',run('check',ro/'a.rs'),run('run',ro/'a.rs'),run('build',ro/'a.rs'))
print('tmp',list(tmp.iterdir()))
print('readonly explicit',run('build',ro/'a.rs','-o',ro/'blocked.exe'))
P('arg.rs').write_text('fn main(){println!("{:?}",std::env::args_os().nth(1));}')
print('unpaired',run('run','arg.rs','--','a\ud800'))
for f in ['x\ud800.rs','x\ufffd.rs']:
 P(f).write_text('fn main(){println!("'+('first' if '\ud800' in f else 'second')+'");}')
print('different paths',run('run','x\ud800.rs'),run('run','x\ufffd.rs'))
print('dashname',run('build','-o','--','x\ud800.rs'))
if P('--').exists():
 P('--').rename('dash.exe')
 print('dashresult',go(base/'dash.exe'))
print('outputcheck',run('build','arg.rs','-o','--','-o','out\ud800.exe'),P('out\ufffd.exe').exists())
