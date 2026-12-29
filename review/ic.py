"""ic.py PON_OLD PON_NEW [names]: instructions of the speed programs, --release, counted by valgrind (exact), with variants of the new one by PON_RA/PON_HO."""
import subprocess, sys, os, glob, re, math, tempfile
from concurrent.futures import ThreadPoolExecutor
OLD, NEW = map(os.path.abspath, sys.argv[1:3]); ONLY = sys.argv[3:]
VAR = [('old', OLD, {})] + [(n, NEW, e) for n, e in ([('new', {}), ('d83', {'PON_RA': '2', 'PON_HO': '1'}), ('count', {'PON_RA': '3'}), ('border', {'PON_RA': '4'}), ('nodisc', {'PON_RA': '1', 'PON_HO': '1'})] if os.environ.get('VARS') else [('new', {})])]
fs = sorted(glob.glob('crates/pon_fuzz/bench/*.pon')) + sorted(glob.glob('programs/large/*.rs')) + sorted(glob.glob('review/k/*.rs'))
d = tempfile.mkdtemp()
def one(f):
    n = os.path.basename(f).split('.')[0]; r = []; seen = {}
    if ONLY and n not in ONLY: return
    src = f'{d}/{n}.rs'; open(src, 'w').write(open(f).read())
    for i, (_, p, e) in enumerate(VAR):
        o = f'{d}/{n}{i}'; q = subprocess.run([p, 'build', '--no-daemon', '--release', src, '-o', o], capture_output=True, text=True, env=dict(os.environ, **e))
        if q.returncode: return n, None, q.stderr[:200]
        b = open(o, 'rb').read()
        if b not in seen:
            t = subprocess.run(['valgrind', '--tool=cachegrind', '--cache-sim=no', '--cachegrind-out-file=/dev/null', o], capture_output=True, stdin=subprocess.DEVNULL)
            m = re.search(r'I\s+refs:\s+([\d,]+)', t.stderr.decode(errors='replace')); 
            if not m: return n, None, t.stderr.decode(errors='replace')[-300:]
            seen[b] = int(m[1].replace(',', ''))
        r.append(seen[b])
    return n, r, ''
print(f'{"":12}{"old, millions":>14}' + ''.join(f'{v[0]:>9}' for v in VAR[1:])); logs = []
with ThreadPoolExecutor(4) as ex:
    for x in ex.map(one, fs):
        if not x: continue
        n, r, e = x
        if not r: print(n, 'NOTHING', e); continue
        logs.append(r); print(f'{n:12}{r[0]/1e6:14.1f}' + ''.join(f'{y/r[0]:9.3f}' for y in r[1:]), flush=True)
print('geo mean', *[f'{math.exp(sum(math.log(r[i]/r[0]) for r in logs)/len(logs)):.4f}' for i in range(1, len(VAR))])
