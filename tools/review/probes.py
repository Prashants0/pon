"""probes.py PON FILES..: each program with rustc (debug, -O) and Pon (debug, --release); prints what differs."""
import subprocess as sp, sys, os, tempfile
from concurrent.futures import ThreadPoolExecutor
pon = os.path.abspath(sys.argv[1]); D = tempfile.mkdtemp(); bad = 0
def run(cmd, s):
    try: p = sp.run(cmd, capture_output=True, timeout=s); return p.returncode, p.stdout.decode('utf8', 'replace'), p.stderr.decode('utf8', 'replace')
    except sp.TimeoutExpired: return 'no end', '', ''
def look(f):
    out = []; n = os.path.basename(f)[:-3]; b = f'{D}/{n}'
    for mode, theirs, ours in (('debug', [], []), ('release', ['-O'], ['--release'])):
        r = run(['rustc', '--edition', '2024', '-Awarnings', '-Cdebuginfo=0', *theirs, f, '-o', b + mode], 200)
        if r[0]: out.append(f'{n} {mode}: RUSTC {r[2][:300]}'); continue
        want = run([b + mode], 30); r = run([pon, 'build', '--no-daemon', *ours, f, '-o', b + mode + 'p'], 60)
        if r[0]: out.append(f'{n} {mode}: PON SAYS {r[0]} {(r[1] + r[2])[:700]}'); continue
        got = run([b + mode + 'p'], 30)
        if got[:2] == want[:2]: out.append(f'{n} {mode}: same'); continue
        x, y = want[1].split('\n'), got[1].split('\n')
        i = next((i for i, (p, q) in enumerate(zip(x, y)) if p != q), min(len(x), len(y)))
        out.append(f'{n} {mode}: DIFFERENT exit {want[0]} {got[0]} line {i}\n   rustc {x[i:i+2]}\n   pon   {y[i:i+2]} {got[2][:300]}'[:3000])
    return out
with ThreadPoolExecutor(3) as pool:
    for o in pool.map(look, sys.argv[2:]):
        for l in o: print(l, flush=True); bad += ': same' not in l
sys.exit(bad > 0)
