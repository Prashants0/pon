"""cost_run.py NAMES N : the programs that v1.exe .. vN.exe make: how many instructions they take, and their times by turns"""
import subprocess, sys, time, re, os, statistics as st
names, n = sys.argv[1].split(','), int(sys.argv[2])
dev = open(os.devnull, 'w')
for a in names:
    p = []
    for k in range(1, n + 1):
        o = os.path.abspath(f'r.{a}.{k}'); p.append(o)
        subprocess.run([f'./v{k}.exe', 'build', '--no-daemon', '--release', f'programs/large/{a}.rs', '-o', o], check=True, capture_output=True)
    count = []
    for o in p:
        r = subprocess.run(['valgrind', '--tool=callgrind', '--callgrind-out-file=/dev/null', o], stdin=subprocess.DEVNULL, capture_output=True, text=True, errors='replace')
        count.append(int(re.search(r'Collected : (\d+)', r.stderr)[1]))
    t = [[] for _ in p]
    end = time.time() + 14
    i = 0
    while time.time() < end:
        for j in range(n):
            k = (i + j) % n
            s = time.perf_counter(); subprocess.run([p[k]], stdin=subprocess.DEVNULL, stdout=dev, stderr=dev); t[k].append(time.perf_counter() - s)
        i += 1
    q = [sorted(x)[len(x) // 4] for x in t]
    same = all(open(p[0], 'rb').read() == open(o, 'rb').read() for o in p[1:])
    print(f'{a:10} instructions', *(f'{c/1e6:.3f}M' for c in count), *(f'{c/count[0]:.4f}' for c in count[1:]), '| quarter time', *(f'{x*1e3:.3f}' for x in q), *(f'{x/q[0]:.4f}' for x in q[1:]), '| middle', *(f'{st.median(x)/st.median(t[0]):.4f}' for x in t[1:]), f'({i} runs)', 'same file' if same else '', flush=True)
