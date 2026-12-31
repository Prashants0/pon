import sys, os, random, subprocess as sp, tempfile, collections, time
from concurrent.futures import ThreadPoolExecutor
def limit(): import resource; resource.setrlimit(resource.RLIMIT_CPU, (20, 20)); resource.setrlimit(resource.RLIMIT_FSIZE, (1 << 28, 1 << 28))
def run(c, t=60):
    try: p = sp.run(c, capture_output=True, timeout=t, preexec_fn=limit if c[0][0] == '/' and len(c) == 1 else None); return p.returncode, p.stdout, p.stderr
    except sp.TimeoutExpired: return 'no end', b'', b''
MODES = {'arm': ['--release'], 'x64': ['--release', '--target', 'x86_64-apple-darwin'], 'debug': []}
def main(text):
    """GEN.py PON SEED COUNT [JOBS] [MODES,..] [SECONDS]"""
    P = os.path.abspath(sys.argv[1]); seed, count = int(sys.argv[2]), int(sys.argv[3]); jobs = int((sys.argv[4:5] or [2])[0]); modes = (sys.argv[5:6] or ['arm,x64'])[0].split(','); end = time.time() + float((sys.argv[6:7] or [55])[0])
    D = tempfile.mkdtemp(prefix='gen'); tally = collections.Counter()
    def one(i):
        if time.time() > end: return []
        f = f'{D}/{seed + i}'; open(f + '.rs', 'w').write(text(random.Random(seed + i))); out = []
        a = run(['rustc', '--edition', '2024', '-Awarnings', '-Copt-level=1', f + '.rs', '-o', f + '.r'], 120)
        if a[0]: tally['rustc refuses'] += 1; return [f'RUSTC {f}.rs {a[2][:900].decode()}'] if tally['rustc refuses'] < 3 else []
        want = run([f + '.r']); tally['programs'] += 1
        if want[0] in ('no end', -9): tally['endless'] += 1; return []
        bad = False
        for m in modes:
            b = run([P, 'build', '--no-daemon', *MODES[m], f + '.rs', '-o', f'{f}.{m}'], 25)
            if b[0]:
                k = 'refused' if b[0] == 1 else 'CRASH'; tally[k] += 1; bad |= k == 'CRASH'
                if tally[k] < 3 or k == 'CRASH': out.append(f'{k} {f}.rs {m} {b[2][:300].decode()}')
                continue
            tally['with a vector on the stack ' + m] += b'REVIEW wide' in b[2]
            g = run([f'{f}.{m}']); same = g[:2] == want[:2]; tally[('same ' if same else 'DIFFERENT ') + m] += 1
            if not same:
                old = ''
                if os.environ.get('OLD'):
                    b = run([os.environ['OLD'], 'build', '--no-daemon', *MODES[m], f + '.rs', '-o', f'{f}.old']); old = 'OLD ' + ('refuses' if b[0] else 'RIGHT' if run([f'{f}.old'])[:2] == want[:2] else 'WRONG TOO'); tally[old] += 1
                bad = True; w, h = want[1].decode().split('\n'), g[1].decode(errors='replace').split('\n'); n = next((n for n, (x, y) in enumerate(zip(w, h)) if x != y), -1)
                out.append(f'DIFFERENT {old} {f}.rs {m} exit {want[0]}/{g[0]} line {n}: {w[n][:160]} | {h[n][:160]} {g[2][:120]}')
            try: os.remove(f'{f}.{m}')
            except OSError: pass
        os.remove(f + '.r')
        if not bad and not out: os.remove(f + '.rs')
        return out
    with ThreadPoolExecutor(jobs) as x:
        for o in x.map(one, range(count)):
            for l in o: print(l, flush=True)
    print(dict(tally), D)
