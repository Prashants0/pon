"""ratio.py PON OUT [NAME ..]: how fast programs of Pon are against rustc -O here, the best of many runs, one after the other by turns.
BASE=OTHER_PON: also those of another Pon, and how long both take to build."""
import glob, math, os, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
pon, out, names = os.path.abspath(sys.argv[1]), sys.argv[2], sys.argv[3:]
os.makedirs(out, exist_ok=True)
files = {os.path.basename(f).rsplit('.', 1)[0]: f for f in sorted(glob.glob('crates/pon_fuzz/bench/*.pon') + glob.glob('programs/large/*.rs') + glob.glob('tools/sim/*.rs'))}
files = {n: f for n, f in files.items() if not names or n in names}
pons = {'pon': pon} | ({'base': os.path.abspath(os.environ['BASE'])} if os.environ.get('BASE') else {})
def build(n):
    for w, p in pons.items():
        a = subprocess.run([p, 'build', '--no-daemon', '--release', files[n], '-o', f'{out}/{n}.{w}'], capture_output=True, text=True)
        if a.returncode: break
    b = subprocess.run(['rustc', '--edition', '2024', '-Awarnings', '-O', '-g', '--crate-name', 'x', files[n], '-o', f'{out}/{n}.rust'], capture_output=True, text=True)
    return n, a.stderr[:300] if a.returncode else '', b.stderr[:300] if b.returncode else ''
with ThreadPoolExecutor(4) as pool: built = list(pool.map(build, files))
def once(p):
    t = time.perf_counter()
    r = subprocess.run([p], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    return time.perf_counter() - t, r.stdout
def once2(c):
    t = time.perf_counter()
    subprocess.run(c, check=True, stdout=subprocess.DEVNULL)
    return time.perf_counter() - t
rows, kinds = [], [*pons, 'rust']
for n, a, b in built:
    if a or b: print('not built', n, a, b); continue
    best, end, k = [9e9] * len(kinds), time.time() + 0.8 * len(kinds), 0
    while time.time() < end or k < 5:
        k += 1
        # Each comes after each of the others as often: what ran before leaves its marks in the caches.
        order = kinds[k % len(kinds):] + kinds[:k % len(kinds)]
        if k // len(kinds) % 2: order.reverse()
        did = {w: once(f'{out}/{n}.{w}') for w in order}
        got = [did[w] for w in kinds]
        if any(g[1] != got[-1][1] for g in got): print('DIFFERENT', n); break
        best = [min(x, g[0]) for x, g in zip(best, got)]
    rows.append((best[0] / best[-1], n, best, k))
for r, n, best, k in sorted(rows, reverse=True):
    old = f'  base {best[1]*1e3:8.2f}  now/base {best[0]/best[1]:.3f}' if len(pons) > 1 else ''
    print(f'{r:5.2f}  {n:12} pon {best[0]*1e3:8.2f} ms  rustc {best[-1]*1e3:8.2f} ms{old}  ({k} runs)')
mean = lambda l: math.exp(sum(map(math.log, l)) / len(l))
print(f'all: {mean([r[0] for r in rows]):.3f}', f'now/base {mean([r[2][0] / r[2][1] for r in rows]):.4f}' if len(pons) > 1 else '')
if len(pons) > 1:
    for n in ['chess', 'lang', 'sql', 'sheet', 'convert', 'regex', 'scanner', 'nbody']:
        if n not in files: continue
        best = {w: 9e9 for w in pons}
        for _ in range(40):
            for w, p in pons.items(): best[w] = min(best[w], once2([p, 'build', '--no-daemon', '--release', files[n], '-o', f'{out}/t']))
        print(f'build {n:12} base {best["base"]*1e3:7.2f} ms  now {best["pon"]*1e3:7.2f} ms  {best["pon"]/best["base"]:.3f}   bytes {os.path.getsize(f"{out}/{n}.base")} {os.path.getsize(f"{out}/{n}.pon")}')
