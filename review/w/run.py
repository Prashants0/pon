"""run.py DIR: on Windows. Each program of build.py against rustc, debug and -O: stdout, exit code, and stderr without the lines that name threads."""
import subprocess, sys, os, glob, json, re, collections, time
from concurrent.futures import ThreadPoolExecutor
D = os.path.abspath(sys.argv[1])
def run(*c, stdin=b'', t=60):
    s = time.time()
    try: p = subprocess.run(c, input=stdin, capture_output=True, timeout=t); return p.returncode & 0xffffffff, p.stdout, p.stderr.decode('utf8', 'replace'), time.time() - s
    except subprocess.TimeoutExpired: return 'no end', b'', '', t
def place(e):
    m = re.search(r'panicked at [^\n]*?:(\d+:\d+):\r?\n(.*)', e, re.S); return (m[1], re.sub(r'(?m)^note: .*$', '', m[2]).strip()) if m else ''
def one(name):
    args, stdin = json.load(open(f'{D}/{name}.json')); stdin = stdin.encode(); r = []
    for m, flags in (('debug', []), ('release', ['-O'])):
        exe = f'{D}/{name}.{m}.exe'
        if not os.path.exists(exe): r.append((f'refused {m}', '', 0, 0)); continue
        o = f'{D}/{name}.rustc.{m}.exe'; c = run('rustc', '--edition', '2024', '-Awarnings', '--crate-name', 'x', '-Clink-arg=/STACK:8388608', *flags, f'{D}/{name}.rs', '-o', o, t=180)
        if c[0]: r.append(('rustc refuses', c[2][:200], 0, 0)); continue
        x, y = run(o, *args, stdin=stdin), run(exe, *args, stdin=stdin)
        same = x[:2] == y[:2]
        if not same:
            a, b = x[1].split(b'\n'), y[1].split(b'\n'); d = [(p, q) for p, q in zip(a, b) if p != q][:2] or (len(a), len(b))
            r.append((f'WRONG {m}', f'codes {x[0]} {y[0]} {d} | {x[2][:150]!r} | {y[2][:200]!r}', 0, 0))
        elif place(x[2]) != place(y[2]): r.append((f'text of panic {m}', f'{x[2][:200]!r} | {y[2][:200]!r}', 0, 0))
        else: r.append((f'same {m}', '', x[3], y[3]))
        os.remove(o)
    return r
names = sorted(os.path.basename(f)[:-5] for f in glob.glob(f'{D}/*.json')); n = collections.Counter(); shown = 0
with ThreadPoolExecutor(int(sys.argv[2]) if len(sys.argv) > 2 else 4) as ex:
    for name, r in zip(names, ex.map(one, names)):
        for k, t, a, b in r:
            n[k] += 1
            if t and shown < 60: shown += 1; print(name, k, t, flush=True)
            if 'times' in sys.argv and k == 'same release': print(f'{name:12} rustc {a*1000:7.0f} ms  pon {b*1000:7.0f} ms  {b/a:.2f}')
print(dict(n)); sys.exit(any(k.startswith('WRONG') for k in n))
