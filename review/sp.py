"""sp.py OUT PON.. : run time of the speed programs, median ms, each Pon --release (and debug of the last) next to rustc -O (and debug)."""
import subprocess, sys, os, glob, time, statistics, math, tempfile
PONS = [(os.path.abspath(p.split('@')[0]), dict(x.split('=') for x in p.split('@')[1].split(',')) if '@' in p else {}) for p in sys.argv[1:]]; ONLY = os.environ.get('ONLY', '').split()
DBG = os.environ.get('DBG') == '1'; N = int(os.environ.get('N', '9'))
fs = sorted(glob.glob('crates/pon_fuzz/bench/*.pon')) + sorted(glob.glob('programs/large/*.rs'))
fs = [f for f in fs if not ONLY or os.path.basename(f).split('.')[0] in ONLY]
def run(c, inp=None):
    t = time.perf_counter(); p = subprocess.run(c, capture_output=True, stdin=subprocess.DEVNULL); return (time.perf_counter() - t) * 1000, p.returncode, p.stdout
d = tempfile.mkdtemp(); logs = []
print(f'{"":12}' + ''.join(f'{"pon" + str(i):>9}' for i in range(len(PONS))) + f'{"rustc":>9}' + ''.join(f'{"x" + str(i):>7}' for i in range(len(PONS))))
for f in fs:
    n = os.path.basename(f).split('.')[0]; ex = []
    src = d + '/' + n + '.rs'; open(src, 'w').write(open(f).read())
    for i, (p, env) in enumerate(PONS):
        r = subprocess.run([p, 'build', '--no-daemon', *([] if DBG else ['--release']), src, '-o', f'{d}/{n}{i}'], capture_output=True, text=True, env=dict(os.environ, **env))
        if r.returncode: print(n, 'pon', i, (r.stdout + r.stderr)[:200]); break
        ex.append(f'{d}/{n}{i}')
    if len(ex) < len(PONS): continue
    r = subprocess.run(['rustc', '--edition', '2024', '-Awarnings', *([] if DBG else ['-O']), src, '-o', f'{d}/{n}r'], capture_output=True, text=True)
    if r.returncode: print(n, 'rustc', r.stderr[:200]); continue
    ex.append(f'{d}/{n}r'); ts = [[] for _ in ex]; outs = [None] * len(ex)
    for k in range(N):
        for j, e in enumerate(ex): t, c, o = run([e]); ts[j].append(t); outs[j] = (c, o)
        if k >= 2 and sum(map(sum, ts)) > 20000: break
    m = [statistics.median(t) for t in ts]
    logs.append([x / m[-1] for x in m[:-1]])
    print(f'{n:12}' + ''.join(f'{x:9.1f}' for x in m) + ''.join(f'{x / m[-1]:7.2f}' for x in m[:-1]) + ('' if all(o == outs[-1] for o in outs) else '  DIFFERENT OUTPUT'), flush=True)
print('geo mean', *[f'{math.exp(sum(math.log(r[i]) for r in logs) / len(logs)):.3f}' for i in range(len(PONS))])
