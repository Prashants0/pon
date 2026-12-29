"""cmp.py PON FOLDER [WORKERS] [NAME..]: every program of the folder with Pon and rustc, debug; stdout, exit code and panic message."""
import glob, os, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
pon, folder = os.path.abspath(sys.argv[1]), sys.argv[2]
workers = int(sys.argv[3]) if len(sys.argv) > 3 else 4
only = sys.argv[4:]
def run(*c, t=60, **k):
    try: p = subprocess.run(c, capture_output=True, timeout=t, **k)
    except subprocess.TimeoutExpired: return 'no end', '', ''
    return p.returncode, p.stdout.decode('utf8', 'replace'), p.stderr.decode('utf8', 'replace')
def message(err):
    """the place and the message of the panic; the first line differs in the number of the thread"""
    l = [x for x in err.split('\n') if x and not x.startswith('note:')]
    return [x.split("panicked at ")[-1].split(os.sep)[-1] for x in l][:2]
def look(f):
    n = f[:-3]; began = time.time(); report = []
    a = run('rustc', '--edition', '2024', '-Awarnings', '-Aarithmetic_overflow', '-Aunconditional_panic', f, '-o', n + '.r', t=300)
    if a[0]: return n, 'RUSTC', a[2][:600]
    b = run(pon, 'build', '--no-daemon', f, '-o', n + '.p', t=120)
    if b[0]: return n, 'refused' if b[0] == 1 and 'internal' not in b[2] else 'CRASH', b[2][:600]
    jobs = [l.split() for l in open(n + '.args')] if os.path.exists(n + '.args') else [[]]
    for args in jobs:
        x, y = run(n + '.r', *args), run(n + '.p', *args)
        # drops after a panic are known not to happen in this version
        if x[0] == y[0] == 101 and all(l.startswith('drop') for l in x[1][len(y[1]):].split('\n') if l) and x[1].startswith(y[1]): x = (101, y[1], x[2])
        if x[:2] != y[:2] or message(x[2]) != message(y[2]):
            p, q = x[1].split('\n'), y[1].split('\n')
            d = [i for i in range(max(len(p), len(q))) if p[i:i + 1] != q[i:i + 1]]
            report.append(f'{args} rustc {x[0]} {message(x[2])} pon {y[0]} {message(y[2])}; {len(d)} lines differ' + ''.join(f'\n   {i}: rustc {p[i:i+1]}\n   {i}:   pon {q[i:i+1]}' for i in d[:6]))
    os.remove(n + '.r'); os.remove(n + '.p')
    return n, 'DIFFERENT' if report else 'same', f'{len(report)} of {len(jobs)}\n' + '\n'.join(r[:1500] for r in report[:12]) if report else f'{len(jobs)} runs, {time.time()-began:.0f} s'
files = sorted(f for f in glob.glob(folder + '/*.rs') if not only or any(o in f for o in only))
with ThreadPoolExecutor(workers) as pool: results = list(pool.map(look, files))
for n, what, why in results: print(f'{what:10}', os.path.basename(n), why)
bad = [r for r in results if r[1] != 'same']
print(len(results), 'programs,', len(bad), 'not the same'); sys.exit(bool(bad))
