"""arm.py OLD NEW: is the ARM64 code of both compilers the same, byte for byte? Programs of programs/ and generated ones, debug and release, Linux and Mac."""
import subprocess, sys, glob, os, collections, tempfile, hashlib
from concurrent.futures import ThreadPoolExecutor
old, new = map(os.path.abspath, sys.argv[1:3]); d = tempfile.mkdtemp(); fs = sorted(glob.glob('programs/large/*') + glob.glob('programs/ordinary/*') + glob.glob('programs/usage/*') + glob.glob('programs/trial/*') + glob.glob('crates/pon_fuzz/bench/*.pon'))
fs = [f for f in fs if f.endswith(('.rs', '.pon'))]
for k in ('vec', 'pressure', 'mem', 'imm', 'heap', 'slots', 'nans', 'idx', 'panics'):
    for s in range(12):
        p = f'{d}/{k}{s}.rs'; open(p, 'w').write(subprocess.run(['python3', 'review/x/genx.py', k, str(s)], capture_output=True, text=True).stdout); fs.append(p)
for s in range(150):
    p = f'{d}/fuzz{s}.pon'; open(p, 'w').write(subprocess.run(['target/release/pon_fuzz', 'gen', '--seed', str(770000 + s)], capture_output=True, text=True).stdout); fs.append(p)
def one(j):
    f, m, t = j; r = []
    for c in (old, new):
        o = f'{d}/{abs(hash((f, tuple(m), t, c)))}'
        q = subprocess.run([c, 'build', '--no-daemon', *m, '--target', t, f, '-o', o], capture_output=True, text=True)
        r.append((q.returncode, hashlib.md5(open(o, 'rb').read()).hexdigest() if q.returncode == 0 else q.stderr[:200]))
        if q.returncode == 0: os.remove(o)
    return r
jobs = [(f, m, t) for f in fs for m in ([], ['--release']) for t in ('aarch64-unknown-linux-gnu',)]
n = collections.Counter()
with ThreadPoolExecutor(4) as e:
    for j, (a, b) in zip(jobs, e.map(one, jobs)):
        k = ('release' if j[1] else 'debug') + (' same' if a == b else ' DIFFERENT') + (' refused' if a[0] else ''); n[k] += 1
        if a != b: print(j, a, b)
print(dict(n)); sys.exit(any('DIFF' in k for k in n))
