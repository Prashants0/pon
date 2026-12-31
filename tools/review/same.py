import sys, glob, subprocess, collections, os
from concurrent.futures import ThreadPoolExecutor
new, old = sys.argv[1:3]; tally = collections.Counter()
T = ['aarch64-apple-darwin', 'x86_64-apple-darwin', 'aarch64-unknown-linux-gnu', 'x86_64-unknown-linux-gnu', 'x86_64-pc-windows-msvc']
def one(a):
    n, (f, t, m) = a; r = []
    for k, p in enumerate((new, old)):
        o = f'/tmp/s{n}.{k}/p'; os.makedirs(os.path.dirname(o), exist_ok=True)
        q = subprocess.run([p, 'build', '--no-daemon', *m, '--target', t, f, '-o', o], capture_output=True)
        o = o if os.path.exists(o) else o + '.exe'
        r.append((q.returncode, open(o, 'rb').read() if q.returncode == 0 else q.stderr))
        if q.returncode == 0: os.remove(o)
    how = ('refused ' if r[0][0] else 'built ') + ('same' if r[0] == r[1] else 'DIFFERENT'); tally[t, how] += 1
    if r[0] != r[1] and tally[t, how] < 4: print(f, t, m, r[0][0], r[1][0], len(r[0][1]), len(r[1][1]), flush=True)
L = [(f, t, m) for k in ('large', 'ordinary', 'usage', 'trial') for f in sorted(glob.glob(f'programs/{k}/*.rs')) for t in T for m in ([], ['--release'])]
with ThreadPoolExecutor(4) as x: list(x.map(one, enumerate(L)))
for k, v in sorted(tally.items()): print(v, *k)
