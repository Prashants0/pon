"""prof.py PON FILE [debug]: where the time goes. Samples per instruction next to the machine code; blocks with many samples only."""
import subprocess, sys, re, collections
pon, f = sys.argv[1:3]; rel = [] if 'debug' in sys.argv else ['--release']
subprocess.run(['cp', f, '/tmp/pp.rs']); subprocess.run([pon, 'build', '--no-daemon', *rel, '/tmp/pp.rs', '-o', '/tmp/pp'], check=True)
subprocess.run('sudo perf record -q -e cpu-clock -F 8000 -o /tmp/perf.data /tmp/pp > /dev/null; sudo chmod 644 /tmp/perf.data', shell=True)
ips = subprocess.run('sudo perf script -i /tmp/perf.data -F ip,sym,dso 2>/dev/null', shell=True, capture_output=True, text=True).stdout.split('\n')
c = collections.Counter(); other = collections.Counter()
for l in ips:
    w = l.split()
    if len(w) < 2: continue
    if '/tmp/pp' in l: c[int(w[0], 16)] += 1
    else: other[' '.join(w[1:])] += 1
tot = sum(c.values()) + sum(other.values()); print('== ', f, 'samples', tot, 'elsewhere', other.most_common(8))
maps = subprocess.run('readelf -lW /tmp/pp', shell=True, capture_output=True, text=True).stdout
segs = [(int(m[1], 16), int(m[2], 16), int(m[3], 16)) for m in re.finditer(r'LOAD\s+0x(\w+) 0x(\w+) 0x\w+ 0x(\w+) \w+\s+R E', maps)]
off, va, n = segs[0]
d = subprocess.run(f'objdump -D -b binary -mi386:x86-64 --no-show-raw-insn --adjust-vma={va - off} --start-address={va} --stop-address={va + n} /tmp/pp', shell=True, capture_output=True, text=True).stdout.split('\n')
page = {}
if c and va == 0 or min(c) > 0x500000000000:
    base = min(c) & ~0xfff
    # position independent: find the load base from the lowest page seen
    m = subprocess.run('sudo perf script -i /tmp/perf.data --show-mmap-events 2>/dev/null | grep r-xp | grep /tmp/pp | head -1', shell=True, capture_output=True, text=True).stdout
    g = re.search(r'\[0x(\w+)\(0x\w+\) @ (\w+)', m); start, po = int(g[1], 16), int(g[2], 0)
    c = collections.Counter({a - start + po - off + va: k for a, k in c.items()})
rows = []
for l in d:
    m = re.match(r'\s*([0-9a-f]+):\t(.*)', l)
    if m: rows.append((int(m[1], 16), m[2]))
hot = [i for i, (a, _) in enumerate(rows) if c[a] > tot * 0.003]
show = set(); [show.update(range(max(0, i - 9), i + 4)) for i in hot]
last = -2
for i in sorted(show):
    if i != last + 1: print('   ...')
    last = i; a, t = rows[i]; print(f'{c[a] / tot * 100:6.2f} {a:6x} {t}'[:110])
