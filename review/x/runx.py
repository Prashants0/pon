"""runx.py PON KIND FROM TO [WORKERS]: genx programs, Pon and rustc, debug and release."""
import subprocess, sys, os, re, tempfile, collections
from concurrent.futures import ThreadPoolExecutor
PON, KIND, A, Z = os.path.abspath(sys.argv[1]), sys.argv[2], int(sys.argv[3]), int(sys.argv[4]); W = int(sys.argv[5]) if len(sys.argv) > 5 else 4
HERE = os.path.dirname(os.path.abspath(__file__)); KEEP = os.environ.get('KEEP', '/tmp/bad'); os.makedirs(KEEP, exist_ok=True)
def sh(*c, t=120):
    try: p = subprocess.run(c, capture_output=True, timeout=t); return p.returncode, p.stdout.decode('utf8','replace'), p.stderr.decode('utf8','replace')
    except subprocess.TimeoutExpired: return 'no end', '', ''
def place(e): return re.sub(r"(?m)^note: .*$", "", e[max(e.find('panicked at'), 0):]).strip()
def one(seed):
    src = sh('python3', f'{HERE}/genx.py', KIND, str(seed)); r = []
    if src[0]: return [('GEN', src[2][-300:])]
    with tempfile.TemporaryDirectory() as d:
        f = d + '/x.rs'; open(f, 'w').write(src[1]); 
        for m, rf, pf in (('debug', [], []), ('release', ['-O'], ['--release'])):
            if m not in os.environ.get('PON_MODES', 'debug,release'): continue
            a = sh('rustc', '--edition', '2024', '-Awarnings', *rf, f, '-o', d + '/r')
            if a[0]: r.append(('RUSTC REFUSES', a[2][:300])); break
            b = sh(PON, 'build', '--no-daemon', *pf, f, '-o', d + '/p')
            if b[0]: r.append(('PON REFUSES' if b[0] == 1 else 'PON CRASH', (b[1] + b[2])[:300])); break
            if m == 'release' and FORCE:
                for q in '012':
                    c = sh('env', 'PON_RACHECK=' + q, PON, 'build', '--no-daemon', *pf, f, '-o', d + '/p' + q)
                    if c[0]: r.append(('WRONG registers ' + q, (c[1] + c[2])[:600])); open(f'{KEEP}/{KIND}{seed}.rs', 'w').write(src[1]); continue
                    x, y = sh(d + '/p', t=60), sh(d + '/p' + q, t=60)
                    r.append((f'same force {q}', '') if x == y else (f'WRONG force {q}', f'{x[0]} {y[0]}'))
                    if x != y: open(f'{KEEP}/{KIND}{seed}.rs', 'w').write(src[1])
            if KIND == 'heap' and m == 'release':
                x, y = sh(d + '/r', t=60), sh('env', 'PON_SYSTEM_MALLOC=1', d + '/p', t=60); r.append(('same system malloc', '') if x[:2] == y[:2] and place(x[2]).split('\n')[1:] == place(y[2]).split('\n')[1:] else ('WRONG system malloc', f'{x[0]} {y[0]} {y[2][:200]}'))
                y = sh('sh', '-c', 'ulimit -v 100000; ' + d + '/p', t=60); r.append(('same little memory', '') if x[:2] == y[:2] and place(x[2]).split('\n')[1:] == place(y[2]).split('\n')[1:] else ('WRONG little memory', f'{x[0]} {y[0]} {y[2][:200]}'))
            if KIND == 'slots' and m == 'release':
                for q in '01234567': y = sh(d + '/p', q, t=60); r.append(('overflow of the stack', '') if y[0] == -11 else ('WRONG overflow of the stack', f'{y[0]} {y[2][:200]}'))
            for args in ([[]] if KIND != 'panics' else [[str(k), z] for k in range(16) for z in '03']):
                x, y = sh(d + '/r', *args, t=60), sh(d + '/p', *args, t=60)
                if m == 'debug': PLAIN[seed, str(args)] = x[:2]
                elif x[:2] != y[:2] and plain0(seed, args) == y[:2]: r.append(('as rustc without -O', '')); continue
                if x[:2] != y[:2] or KIND == 'panics' and place(x[2]) != place(y[2]):
                    df = [(p, q) for p, q in zip(x[1].split('\n'), y[1].split('\n')) if p != q][:4]
                    r.append((f'WRONG {m}', f'{args} codes {x[0]} {y[0]} {df} {x[2][:200]!r} {y[2][:200]!r}')); open(f'{KEEP}/{KIND}{seed}.rs', 'w').write(src[1]); break
                else: r.append((f'same {m}', ''))
    return r
FORCE = 'PON_FORCES' in os.environ
PLAIN = {}
def plain0(seed, args): return PLAIN.get((seed, str(args)))
n = collections.Counter(); shown = collections.Counter()
with ThreadPoolExecutor(W) as ex:
    for s, r in zip(range(A, Z), ex.map(one, range(A, Z))):
        for k, t in r:
            n[k] += 1
            if t and shown[k, t[:60]] < 2 and sum(shown.values()) < 40: shown[k, t[:60]] += 1; print(KIND, s, k, t, flush=True)
print(KIND, dict(n)); sys.exit(any(k.startswith(('WRONG', 'PON CRASH', 'GEN')) for k in n))
