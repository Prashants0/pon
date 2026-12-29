"""suites.py [PART/OF] [WORKERS] [-p CRATE ..]: builds the tests and runs one part of them, long ones first.

The parts together are all tests. What is known of their times is in suites.txt; it only decides who runs what."""
import json, os, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
args = sys.argv[1:]
crates = args[args.index('-p'):] if '-p' in args else []
args = args[:len(args) - len(crates)]
part, of = map(int, args[0].split('/')) if args else (1, 1)
workers = int(args[1]) if len(args) > 1 else max(2, (os.cpu_count() or 2) // 2)
known = {n: int(s) for n, s in (l.split() for l in open(ROOT + '/tools/suites.txt'))}
USUAL = 20

build = subprocess.run(['cargo', 'test', '--no-run', '--message-format=json-render-diagnostics', *(crates or ['--workspace'])], cwd=ROOT, stdout=subprocess.PIPE, text=True)
if build.returncode: sys.exit('the tests do not build')
jobs = []
for line in build.stdout.splitlines():
    m = json.loads(line)
    if m.get('reason') != 'compiler-artifact' or not m.get('executable') or not m['profile']['test']: continue
    home = os.path.dirname(m['manifest_path'])
    name = os.path.basename(home) + '/' + m['target']['name']
    # A program with a long test is run test by test, so that parts can share it.
    if any(k.startswith(name + ':') for k in known):
        tests = subprocess.run([m['executable'], '--list'], cwd=home, capture_output=True, text=True).stdout
        jobs += [(f'{name}:{t}', home, [m['executable'], '--exact', t]) for t in re.findall(r'(?m)^(\S+): test$', tests)]
    else: jobs.append((name, home, [m['executable']]))
# Every part comes to the same list and takes its own: the longest first, each to whom has least to do.
load, mine = [0] * of, []
for job in sorted(jobs, key=lambda j: (-known.get(j[0], USUAL), j[0])):
    to = load.index(min(load))
    load[to] += known.get(job[0], USUAL)
    if to == part - 1: mine.append(job)

def run(job):
    name, home, command = job
    began = time.time()
    env = dict(os.environ, RUST_TEST_THREADS=os.environ.get('RUST_TEST_THREADS', '2'))
    try:
        r = subprocess.run(command, cwd=home, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=2400)
        out, bad = r.stdout.decode('utf8', 'replace'), r.returncode != 0
    except subprocess.TimeoutExpired as e: out, bad = (e.stdout or b'').decode('utf8', 'replace') + '\nno end after 2400 s', True
    print(('FAIL ' if bad else 'ok   ') + f'{name} {time.time() - began:.0f}', flush=True)
    if bad: print(out[-12000:], flush=True)
    return bad

with ThreadPoolExecutor(workers) as pool: bad = sum(pool.map(run, mine))
print(f'part {part} of {of}: {len(mine)} of {len(jobs)} jobs, {bad} failed')
sys.exit(bad > 0)
