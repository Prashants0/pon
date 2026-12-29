"""ct.py OLD NEW: seconds and bytes for building programs/large and the bench programs with --release and in debug, best of 15."""
import subprocess, sys, glob, os, time
fs = sorted(glob.glob('programs/large/*.rs')); tot = {}
for f in fs:
    row = []
    for m in ([], ['--release']):
        best = [9, 9]; size = [0, 0]
        for _ in range(15):
            for k in (0, 1):
                s = time.perf_counter(); subprocess.run([sys.argv[1 + k], 'build', '--no-daemon', *m, f, '-o', '/tmp/ct'], check=True, capture_output=True); best[k] = min(best[k], time.perf_counter() - s); size[k] = os.path.getsize('/tmp/ct')
        row.append((best, size))
        for k in (0, 1): t = tot.setdefault((bool(m), k), [0, 0]); t[0] += best[k]; t[1] += size[k]
    print(f'{os.path.basename(f):14}', *[f'{b[0]*1e3:6.1f} {b[1]*1e3:6.1f} ms {s[0]:7} {s[1]:7} B |' for b, s in row])
for m in (False, True): print('release' if m else 'debug', f'{tot[m,0][0]*1e3:.1f} -> {tot[m,1][0]*1e3:.1f} ms', f'{tot[m,0][1]} -> {tot[m,1][1]} bytes')
