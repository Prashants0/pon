"""files.py PON FILE...: each program built by rustc -O, by Pon --release and by Pon without it"""
import sys, os, tempfile
from runner import run
P = os.path.abspath(sys.argv[1]); D = tempfile.mkdtemp(); bad = 0
for f in sys.argv[2:]:
    n = os.path.basename(f)[:-3]; a = run(['rustc', '--edition', '2024', '-Awarnings', '-O', f, '-o', f'{D}/{n}.r'], 120)
    if a[0]: print('RUSTC', f, a[2].decode()[:300]); continue
    w = run([f'{D}/{n}.r'])
    for m in (['--release'], []):
        b = run([P, 'build', '--no-daemon', *m, f, '-o', f'{D}/{n}.p'])
        if b[0]: print('REFUSED', n, m, b[2][:300]); continue
        g = run([f'{D}/{n}.p']); same = g[:2] == w[:2]; bad += not same; print('same     ' if same else 'DIFFERENT', n, m, w[0], g[0])
        if not same:
            for k in [(x, y) for x, y in zip(w[1].decode().split('\n'), g[1].decode(errors='replace').split('\n')) if x != y][:6]: print('   want', k[0][:220]); print('   got ', k[1][:220])
sys.exit(bad > 0)
