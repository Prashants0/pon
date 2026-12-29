"""Linux: odd environments, start-up cost and children, Pon beside rustc. ll.py PON"""
import os, subprocess, sys, time, shutil
PON = os.path.abspath(sys.argv[1]); R = os.path.dirname(os.path.abspath(__file__)); T = '/tmp/ll'; os.makedirs(T, exist_ok=True); bad = 0
def build(n):
    subprocess.run(['rustc', '--edition', '2024', '-Awarnings', '-O', f'{R}/{n}.rs', '-o', f'{T}/{n}.rs'], check=True)
    for m, f in (('d', []), ('r', ['--release'])):
        p = subprocess.run([PON, 'build', '--no-daemon', *f, f'{R}/{n}.rs', '-o', f'{T}/{n}.{m}'], capture_output=True, text=True)
        if p.returncode: print('NO BUILD', n, m, p.stdout + p.stderr); return False
    return True
O = '/tmp/odd'; shutil.rmtree(O, ignore_errors=True); os.makedirs(O + '/sub'); os.makedirs(O + '/locked')
def put(p, t, m): open(p, 'w').write(t); os.chmod(p, m)
put(O + '/here', '#!/bin/sh\necho here $PWD\n', 0o755); put(O + '/sub/there', '#!/bin/sh\necho there\n', 0o755); put(O + '/sub/here', '#!/bin/sh\necho subhere\n', 0o755)
put(O + '/noexec', '#!/bin/sh\necho no\n', 0o644); put(O + '/script', '#!/bin/sh\necho script "$0"\n', 0o755); put(O + '/noshebang', 'echo noshebang\n', 0o755)
put(O + '/nothing', 'x', 0o644); os.chmod(O + '/locked', 0)
base = dict(os.environ)
def without(*k): return {a: b for a, b in base.items() if a not in k}
envs = {'usual': base, 'none': {}, 'no PATH': without('PATH'), 'PATH empty': {**base, 'PATH': ''}, 'PATH odd': {**base, 'PATH': '/nonexistent:/etc/passwd:sub:/tmp/odd/locked:/bin'},
        'bind now': {**base, 'LD_BIND_NOW': '1'}, 'long': {**base, 'LONG': 'x' * 120000}, 'library path': {**base, 'LD_LIBRARY_PATH': '/nonexistent:'}, 'locale': {**base, 'LC_ALL': 'tr_TR.UTF-8'}, 'debug': {**base, 'LD_BIND_NOT': '1'}}
def run(cmd, env, cwd=O, **k):
    p = subprocess.run(cmd, env=env, cwd=cwd, capture_output=True, timeout=120, **k); return p.returncode, p.stdout
def compare(what, a, b):
    global bad
    if a == b: print('same', what, len(a[1])); return
    bad += 1; print('DIFFERENT', what, 'codes', a[0], b[0]); x, y = a[1].decode('utf8', 'replace').split('\n'), b[1].decode('utf8', 'replace').split('\n'); n = 0
    for i in range(max(len(x), len(y))):
        l, r = (x[i] if i < len(x) else '-'), (y[i] if i < len(y) else '-')
        if l != r:
            n += 1
            if n <= 12: print('   rustc', l[:200]); print('   Pon  ', r[:200])
    print('   lines different:', n)
for n in ('odd', 'lz03', 'lz05', 'xl01'):
    if not build(n): bad += 1; continue
    for name, env in (envs.items() if n == 'odd' else [('usual', base)]):
        want = run([f'{T}/{n}.rs'], env)
        for m in 'dr': compare(f'{n} {name} {m}', want, run([f'{T}/{n}.{m}'], env))
    for how in ('<&-', '>&- 2>&-', '<&- 2>&-', '2>&-'):
        if n != 'odd': break
        w = [subprocess.run(['sh', '-c', f'{T}/odd.{m} {how} | md5sum; {T}/odd.{m} {how} | tail -14'], cwd=O, capture_output=True, timeout=200) for m in ('rs', 'd', 'r')]
        for m, x in zip('dr', w[1:]): compare(f'odd {how} {m}', (0, w[0].stdout), (0, x.stdout))
gone = '/tmp/gone'
for m in 'dr':
    out = []
    for k in ('rs', m):
        p = subprocess.run(['sh', '-c', f'mkdir -p {gone}; cd {gone}; rmdir {gone}; {T}/odd.{k} | md5sum'], capture_output=True, timeout=200); out.append((0, p.stdout))
    compare(f'odd deleted directory {m}', *out)
for n in ('empty', 'math', 'spawn'): build(n)
def start(p, k=400):
    best = []
    for _ in range(5):
        t = time.perf_counter()
        for _ in range(k // 5): os.waitpid(os.posix_spawn(p, [p], {}), 0)
        best.append((time.perf_counter() - t) / (k // 5) * 1e6)
    return min(best)
for _ in range(2):
    for n in ('empty', 'math', 'spawn'): print('start', n, ' '.join(f'{m} {start(f"{T}/{n}.{m}"):.0f} us' for m in ('rs', 'd', 'r')))
for n in ('lz01', 'lz02'):
    if build(n):
        for m in ('rs', 'r', 'rs', 'r'): print(n, m); print(subprocess.run([f'{T}/{n}.{m}'], capture_output=True, text=True).stdout)
print('different:', bad); sys.exit(bad > 0)
