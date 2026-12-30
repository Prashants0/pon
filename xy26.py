import os, pathlib, subprocess, tempfile,sys
P=pathlib.Path
win=os.name=='nt'
pon=P('target/debug/pon.exe' if win else 'target/debug/pon').resolve()
odd='\ud800' if win else '\udcff'
bad='x'+odd+'.rs'
good='x\ufffd.rs'
out='out'+odd+'.exe'
other='out\ufffd.exe'
def test(*args):
 p=subprocess.run([pon,*args],capture_output=True,timeout=30)
 print(ascii(args),p.returncode,p.stdout[:120],p.stderr[:150],flush=True)
 return p
os.chdir(tempfile.mkdtemp())
if sys.platform!='darwin':P(bad).write_text('fn main(){println!("first");}')
P(good).write_text('fn main(){println!("second {:?}",std::env::args_os().nth(1));}')
P(other).write_text('keep')
for mode in [[],['--release']]:
 for args in [['-o','--',bad],['-o','a','-o','--',bad],[bad,'--'],['--target',bad,good]]:
  p=test('build',*mode,*args)
  assert p.returncode==2 and b'not valid Unicode' in p.stderr
  assert not P('--').exists() and not P('a').exists()
 p=test('run',*mode,good,'--',bad)
 assert p.returncode==0 and p.stdout.startswith(b'second Some(')
 p=test('build',*mode,good,'-o','--','-o',out)
 assert P(other).read_text()=='keep' and not P('--').exists()
 if sys.platform!='darwin':
  assert p.returncode==0 and subprocess.check_output([P(out).resolve()])==b'second None\n'
  P(out).unlink()
 else:assert p.returncode==2
test('build','-o','--','--json',bad)
test('build','-o','--help',good)
print('help output exists',P('--help').is_file())
