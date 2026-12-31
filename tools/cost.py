import subprocess, sys, re, os, concurrent.futures as cf
names = sys.argv[1].split(','); n = int(sys.argv[2])
def run(j):
    name, k = j
    src = next(p for p in (f'programs/large/{name}.rs', f'crates/pon_fuzz/bench/{name}.pon') if os.path.exists(p))
    out = f'cg.{name}.{k}'
    r = subprocess.run(['valgrind', '--tool=callgrind', f'--callgrind-out-file={out}', f'./v{k}.exe', 'build', '--no-daemon', '--release', src, '-o', f'o.{name}.{k}'], capture_output=True, text=True)
    t = subprocess.run(['callgrind_annotate', '--threshold=99.9', out], capture_output=True, text=True).stdout
    f = {}
    for l in t.splitlines():
        m = re.match(r'\s*([\d,]+) \(\s*[\d.]+%\)\s+(.*)', l)
        if m:
            key = re.sub(r'^\S*?:', '', m[2]); key = re.sub(r" \[.*", '', key); key = re.sub(r'::h[0-9a-f]{16}', '', key)
            f[key] = f.get(key, 0) + int(m[1].replace(',', ''))
    return name, k, f, r.stderr[-300:]
with cf.ThreadPoolExecutor(4) as e: res = {(a, b): (f, err) for a, b, f, err in e.map(run, [(a, b) for a in names for b in range(1, n + 1)])}
for a in names:
    tot = [next((v for k, v in res[a, b][0].items() if 'PROGRAM' in k), 0) for b in range(1, n + 1)]
    print(f'== {a}', *(f'{t/1e6:.1f}M' for t in tot), *(f'{tot[i]/max(tot[i-1],1):.4f}' for i in range(1, n)))
    if not all(tot): print(res[a, 1][1])
    for i in range(2, n + 1):
        x, y = res[a, i - 1][0], res[a, i][0]
        d = sorted(((y.get(k, 0) - x.get(k, 0), k) for k in set(x) | set(y) if 'PROGRAM' not in k), key=lambda t: -abs(t[0]))[:14]
        for v, k in d: print(f'  {i-1}->{i} {v/1e3:+9.0f}k {k[:130]}')
