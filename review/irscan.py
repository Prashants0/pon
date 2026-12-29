"""Which programs give values that leave their block? irscan.py PON"""
import glob, json, os, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
PON = os.path.abspath(sys.argv[1]); d = tempfile.mkdtemp(); jobs = sorted(glob.glob('programs/*/*.rs'))
for n, line in enumerate(open('programs/rules.txt')):
    p = f'{d}/rule{n}.rs'; open(p, 'w').write(json.loads(line)[1]); jobs.append(p)
for s in range(300):
    p = f'{d}/gen{s}.rs'; open(p, 'w').write(subprocess.run(['target/release/pon_fuzz', 'gen', '--seed', str(990000 + s)], capture_output=True, text=True).stdout); jobs.append(p)
def one(f):
    b = f'{d}/{abs(hash(f))}.bad'
    p = subprocess.run([PON, 'build', '--no-daemon', f, '-o', b + '.o'], capture_output=True, text=True, env={**os.environ, 'PON_IRCHECK': b})
    if os.path.exists(b + '.o'): os.remove(b + '.o')
    return f, p.returncode, open(b).read() if os.path.exists(b) else ''
with ThreadPoolExecutor(4) as e: res = list(e.map(one, jobs))
hit = [r for r in res if r[2]]
print(len(res), 'programs,', sum(r[1] == 0 for r in res), 'built,', len(hit), 'with a value that leaves its block')
for r in hit[:20]: print(r[0], r[2][:300])
sys.exit(bool(hit))
