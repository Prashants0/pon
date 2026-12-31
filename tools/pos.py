import subprocess, time, os, sys
names = ['base', 'asis', 'flags', 'ones', 'straight', 'sum', 'all', 'every']
if sys.argv[1] == 'build':
    os.makedirs('pos')
    for w in ('base', 'new'): subprocess.run([f'./{w}.exe', 'build', '--no-daemon', '--release', 'tools/sim/fill_small.rs', '-o', f'pos/{w}'], check=True)
    subprocess.run([sys.executable, 'tools/variants.py', 'pos/new', 'pos/'], check=True)
    sys.exit()
t, want = {n: [] for n in names}, subprocess.check_output(['pos/base'])
for n in names: assert subprocess.check_output(['pos/' + n]) == want, n
for _ in range(150):
    for n in names: b = time.perf_counter(); subprocess.run(['pos/' + n], stdout=subprocess.DEVNULL); t[n].append(time.perf_counter() - b)
m = {n: sorted(t[n])[len(t[n]) // 4] * 1e3 for n in names}
for n in names: print(f'POS {n:9} {m[n]:.2f} {m[n] / m["base"]:.3f}')
for n in names: print('STAT', n, ' '.join(l.strip() for l in subprocess.run(['perf', 'stat', '-e', 'cycles:u,instructions:u,branch-misses:u', 'pos/' + n], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True).stderr.splitlines() if ':u' in l))
