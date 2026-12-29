"""same.py PON: the programs in t/ with Pon and with rustc, in several surroundings: output, exit, errors, files left behind."""
import os, re, subprocess, sys, tempfile, shutil, hashlib, stat, resource, signal
PON = os.path.abspath(sys.argv[1]); T = os.path.dirname(os.path.abspath(__file__)) + '/t'; W = tempfile.mkdtemp(prefix='lx')
def norm(b):
    t = b.decode('utf8', 'backslashreplace')
    t = re.sub(r"\n?thread 'main' \(\d+\) panicked at", 'panicked at', t); t = re.sub(r'panicked at [^\n]*:\d+:\d+:', 'panicked at:', t); t = re.sub(r'\nnote: run with[^\n]*', '', t)
    return t.strip('\n')
def tree(d):
    r = []
    for p, ds, fs in os.walk(d):
        for n in ds + fs:
            f = p + '/' + n; s = os.lstat(f)
            h = os.readlink(f) if stat.S_ISLNK(s.st_mode) else hashlib.md5(open(f, 'rb').read()).hexdigest()[:8] if stat.S_ISREG(s.st_mode) and os.access(f, os.R_OK) else ''
            r.append(f'{f[len(d):]!r} {stat.filemode(s.st_mode)} {s.st_size if stat.S_ISREG(s.st_mode) else ""} {h}')
    return sorted(r)
def pre(close, limits, ign):
    def f():
        for x in close: os.close(x)
        for k, v in limits: resource.setrlimit(k, (v, v))
        signal.signal(signal.SIGPIPE, signal.SIG_IGN if ign else signal.SIG_DFL)
        os.umask(0o027 if ign else 0o022)
    return f
def go(cmd, stdin=b'', close=(), out=None, env=None, limits=(), ign=False, shut=False):
    d = tempfile.mkdtemp(dir=W)
    try:
        so = subprocess.PIPE if out is None else open(out, 'wb')
        if shut: r, w = os.pipe(); os.close(r); so = w
        kw = {'input': stdin} if isinstance(stdin, bytes) else {'stdin': os.open(stdin, os.O_RDONLY)}
        p = subprocess.run(cmd, stdout=so, stderr=subprocess.PIPE, cwd=d, preexec_fn=pre(close, limits, ign), env=env, timeout=90, close_fds=True, **kw)
        r = (p.returncode, (p.stdout or b'').decode('utf8', 'backslashreplace'), norm(p.stderr), tree(d))
    except subprocess.TimeoutExpired as e: r = ('NO END', (e.stdout or b'').decode('utf8', 'replace')[-300:], norm(e.stderr or b'')[-300:], [])
    if shut: os.close(so)
    if 'stdin' in kw: os.close(kw['stdin'])
    r = (r[0], re.sub(r'/tmp\w{8}\b', '/DIR', r[1]), re.sub(r'/tmp\w{8}\b', '/DIR', r[2]), r[3])
    subprocess.run(['chmod', '-R', 'u+rwx', d]); shutil.rmtree(d, ignore_errors=True)
    return r
def diff(a, b, name):
    if a == b: return 0
    print('DIFFERENT', name)
    for what, x, y in zip(('exit', 'stdout', 'stderr', 'files'), a, b):
        if x == y: continue
        if what == 'exit': print(f'   exit: rustc {x}, Pon {y}'); continue
        x, y = (x, y) if isinstance(x, list) else (x.split('\n'), y.split('\n')); n = 0
        import difflib
        for l in difflib.unified_diff(x, y, 'rustc', 'pon', n=0, lineterm=''):
            if l[:3] in ('---', '+++', '@@ '): continue
            print('   ', what, l[:260]); n += 1
            if n > 24: print('    ...'); break
    return 1
E0 = {b'PATH': b'/usr/local/bin:/usr/bin:/bin', b'HOME': b'/nowhere'}
ODD = {**E0, b'A': b'x', b'EMPTY': b'', b'BAD': b'\xff\xfe z', 'É'.encode(): 'ü'.encode(), b'K\xff': b'1'}
STACK = [(resource.RLIMIT_STACK, 1 << 20)]
cases = [('fs1', [], {}), ('fs1', [], {'ign': True}), ('fs2', [], {}), ('fs2', [], {'limits': [(resource.RLIMIT_NOFILE, 64)]}), ('errno', [], {}), ('proc1', [], {}), ('proc1', [], {'ign': True}), ('print1', [], {}), ('time1', ['/tmp/lx-seeds'], {}),
    ('env1', [b'a', b'', b'\xff\xfe', 'é'.encode(), b' s p '], {'env': ODD}), ('env1', [], {'env': {}}), ('env1', [], {'env': {**E0, b'TMPDIR': b''}}), ('env1', [], {'env': {**E0, b'TMPDIR': b'/x/'}}), ('env2', [b'\xff'], {'env': E0}), ('env2', [], {'env': ODD}), ('env2', [b'x' * 100000] * 10, {'env': E0})]
cases += [('crash', [str(i)], {}) for i in range(20)] + [('crash', [str(i)], {'limits': STACK}) for i in (0, 1, 2, 3)] + [('crash_exit', [x], {}) for x in ('1', 'z', '2')]
big = b'some words in a line\n' * 40000
open(W + '/big', 'wb').write(big)
cases += [('cmd', [], {'close': c, **({'stdin': '/dev/null'})}) for c in [(), (0,), (1,), (2,), (0, 1), (0, 1, 2)]] + [('fsize', [], {}), ('fsize', [], {'limits': [(resource.RLIMIT_FSIZE, 5000)]})]
for i in range(20):
    inputs = {0: [b'', b'a', b'a\nb\n', b'\xff\n'], 1: [b'', big], 2: [b'', big, b'\xff', b'\0a'], 8: [big, b'a\r\nb\r\n\n', b'a\n\xff\nb\n', b'x' * 300000], 15: [b'1\n2\n3', big[:4000]], 16: [b'', b'0123456789abcdefg'], 18: [b'one\ntwo\nthree\n', W + '/big']}.get(i, [b''])
    for s in inputs: cases.append(('io1', [str(i)], {'stdin': s}))
    for c in [(0,), (1,), (2,), (0, 1), (0, 1, 2), (1, 2)]: cases.append(('io1', [str(i)], {'close': c, **({'stdin': '/dev/null'})}))
    cases += [('io1', [str(i)], {'out': '/dev/full', 'stdin': '/dev/null'}), ('io1', [str(i)], {'shut': True, 'stdin': '/dev/null'}), ('io1', [str(i)], {'shut': True, 'ign': True, 'stdin': '/dev/null'}), ('io1', [str(i)], {'stdin': '/'}), ('io1', [str(i)], {'stdin': '/dev/null', 'limits': [(resource.RLIMIT_FSIZE, 5000)], 'out': W + '/limited'})]
for n in sorted({c[0] for c in cases} | {'eof', 'math'}):
    for m, a, b in (('debug', [], []), ('release', ['--release'], ['-O'])):
        p = subprocess.run(['rustc', '--edition', '2024', '-Awarnings', *b, f'{T}/{n}.rs', '-o', f'{W}/{n}.{m}.r'], capture_output=True, text=True)
        if p.returncode: print('RUSTC REFUSES', n, p.stderr[:1500])
        p = subprocess.run([PON, 'build', '--no-daemon', *a, f'{T}/{n}.rs', '-o', f'{W}/{n}.{m}.p'], capture_output=True, text=True)
        if p.returncode: print('PON REFUSES', n, p.stdout[:1500], p.stderr[:1500])
bad = total = 0
for m, o in (('debug', []), ('release', [])):
    for e in 'rp':
        with open(f'{W}/grow', 'w') as f: f.write('first\n')
        p = subprocess.run([f'{W}/eof.{m}.{e}', W + '/grow'], stdin=open(W + '/grow'), capture_output=True, text=True); print('growing file', m, e, p.stdout.split('\n'), p.stderr)
        subprocess.run([f'{W}/math.{m}.{e}', '4000'], stdout=open(f'{W}/m{e}', 'w'))
    print('math', m, flush=True); subprocess.run([sys.executable, os.path.dirname(T) + '/m.py', W + '/mr', W + '/mp'])
for n, args, kw in cases:
    for m in ('debug', 'release'):
        name = f'{n} {m} {[a[:30] for a in args]} { {k: v if not isinstance(v, bytes) else v[:20] for k, v in kw.items()} }'
        if not os.path.exists(f'{W}/{n}.{m}.p') or not os.path.exists(f'{W}/{n}.{m}.r'): continue
        r = []
        for e in 'rp':
            shutil.copy(f'{W}/{n}.{m}.{e}', f'{W}/prog'); r.append(go([f'{W}/prog', *args], **kw))
            if n == 'time1': shutil.copy('/tmp/lx-seeds', f'/tmp/lx-seeds-{m}-{e}')
        total += 1; bad += diff(*r, name)
    # through the background process, where the surroundings are handed over
    if n in ('fs1', 'proc1', 'env1', 'env2', 'io1', 'crash', 'crash_exit', 'cmd', 'fsize') and 'limits' not in kw and os.path.exists(f'{W}/{n}.debug.r'):
        env = kw.get('env'); k2 = {**kw}
        if env is not None: k2['env'] = {**env, b'PON_SOCKET_DIR': (W + '/s').encode()}
        else: k2['env'] = {**os.environb, b'PON_SOCKET_DIR': (W + '/s').encode()}
        os.makedirs(W + '/s', 0o700, exist_ok=True)
        x = go([f'{W}/{n}.debug.r', *args], **k2); y = go([PON, 'run', f'{T}/{n}.rs', '--', *args], **k2)
        y = (y[0], y[1], '\n'.join(l for l in y[2].split('\n') if not l.startswith('pon: the program was killed')).strip('\n'), y[3])
        if x[0] != y[0] and isinstance(x[0], int) and x[0] < 0 and y[0] == 128 - x[0]: y = (x[0], *y[1:])
        total += 1; bad += diff(x, y, 'run ' + name)
print(f'{total} compared, {bad} different'); subprocess.run([PON, 'stop'], env={**os.environb, b'PON_SOCKET_DIR': (W + '/s').encode()})
