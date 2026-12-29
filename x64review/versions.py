"""Every libc function Pon may import on Linux must exist in the version that elf.rs asks for."""
import re, subprocess, sys
ir = open('crates/pon_ir/src/lib.rs').read()
part = ir[ir.index('Os::Linux => match self {'):]; part = part[:part.index('Os::Windows => match self {')]
names = sorted({m for m in re.findall(r'=> "(\w+)"', part)} | {'__libc_start_main', '__cxa_atexit'})
elf = ''.join(open(f'crates/pon_link/src/{f}').read() for f in ('elf.rs', 'image_linux.rs') if __import__('os').path.exists(f'crates/pon_link/src/{f}'))
print('version lines:', *[l.strip() for l in elf.split('\n') if 'GLIBC_' in l], sep='\n  ')
have = {}
for lib in sys.argv[1:]:
    for l in subprocess.run(['readelf', '--dyn-syms', '-W', lib], capture_output=True, text=True).stdout.split('\n'):
        m = re.search(r' (\w+)@+(GLIBC_[\w.]+)', l)
        if m and ' UND ' not in l: have.setdefault(m[1], set()).add(m[2])
for n in names: print(n, sorted(have.get(n, ['MISSING'])))
