import sys, glob, os, subprocess
P = os.path.abspath(sys.argv[1])
def go(*c):
    try: p = subprocess.run(c, capture_output=True, timeout=120)
    except subprocess.TimeoutExpired: return 'no end', b'', b''
    return p.returncode & 0xffffffff, p.stdout.replace(b'\r\n', b'\n'), p.stderr[-200:]
for f in sorted(glob.glob('tools/review/dw*.rs')):
    r = os.path.abspath(f[:-3] + '.r.exe'); q = go('rustc', '--edition', '2024', '-Awarnings', '-O', '-Clink-arg=/STACK:8388608', f, '-o', r); assert q[0] == 0, q
    want = go(r)
    for m in ([], ['--release']):
        o = os.path.abspath(f[:-3] + '.p.exe'); q = go(P, 'build', '--no-daemon', *m, f, '-o', o)
        if q[0]: print('NOT BUILT', f, m, q); continue
        for i in range(3):
            g = go(o)
            if i == 0 or g[:2] != want[:2]: print('same' if g[:2] == want[:2] else 'WRONG', f, m, hex(want[0]) if type(want[0]) is int else want[0], hex(g[0]) if type(g[0]) is int else g[0], g[2] if g[:2] != want[:2] else '')
            if g[:2] != want[:2]:
                a, b = want[1].split(b'\n'), g[1].split(b'\n'); print([(x[:90], y[:90]) for x, y in zip(a, b) if x != y][:3], len(a), len(b)); break
