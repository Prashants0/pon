"""prof.py PROGRAM [LEAST] [RUNS]: where a program without symbols spends its time: percent, address, instruction, with what stands around."""
import collections, re, subprocess, sys
p, least, runs = sys.argv[1], float(sys.argv[2]) if len(sys.argv) > 2 else 0.4, int(sys.argv[3]) if len(sys.argv) > 3 else 1
subprocess.run(['perf', 'record', '-q', '-F', '20000', '-e', 'cpu-clock', '-o', 'p.data', 'sh', '-c', f'for i in $(seq {runs}); do {p} >/dev/null 2>&1 </dev/null; done'], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
rep = subprocess.run(['perf', 'report', '-i', 'p.data', '--stdio', '-q', '-F', 'sample,comm,dso,sym'], capture_output=True, text=True).stdout
count, other = collections.Counter(), collections.Counter()
for line in rep.splitlines():
    m = re.match(r'\s*(\d+)\s+(\S+)\s+(.*?)\s+\[(.)\] (.*?)\s*$', line)
    if not m or m[2] == 'sh': continue
    h = re.fullmatch(r'(?:0x)?([0-9a-f]{16})', m[5])
    if h and m[3] in p and m[4] == '.': count[int(h[1], 16)] += int(m[1])
    else: other[('kernel' if m[4] == 'k' else m[3] + ' ' + m[5]) if m[3] not in p else m[5]] += int(m[1])
total = sum(count.values()) or 1
print('samples in the program', total, 'elsewhere', other.most_common(12))
heads = subprocess.run(['readelf', '-lW', p], capture_output=True, text=True).stdout
load = [(int(m[1], 16), int(m[2], 16), int(m[3], 16)) for m in re.finditer(r'LOAD\s+(0x\w+) (0x\w+) 0x\w+ (0x\w+) 0x\w+ R E', heads)]
arch = ['aarch64'] if 'aarch64' in subprocess.run(['uname', '-m'], capture_output=True, text=True).stdout else ['i386:x86-64', '-M', 'intel']
text = subprocess.run(['objdump', '-D', '-b', 'binary', '-m', *arch, '--no-show-raw-insn', p], capture_output=True, text=True).stdout
lines = [(int(m[1], 16), m[2]) for m in re.finditer(r'(?m)^\s*([0-9a-f]+):\t(.*)$', text)]
delta = 0 if not load else load[0][1] - load[0][0]
at = {a: i for i, (a, _) in enumerate(lines)}
show = set()
for shift in (0, delta):
    hit = [at[a - shift] for a in count if a - shift in at and count[a] * 100 / total >= least]
    if sum(count[lines[i][0] + shift] for i in hit) * 2 > total or shift == delta:
        for i in hit: show |= set(range(i - 6, i + 5))
        break
# By function: what begins with `push rbp`
f, by = 0, collections.Counter()
for a, t in lines:
    if re.match(r'push\s+rbp', t): f = a
    if count[a + shift]: by[f] += count[a + shift]
print('by function', ' '.join(f'{a:x}:{n * 100 / total:.1f}' for a, n in by.most_common(30)))
last = -1
for i in sorted(show):
    if not 0 <= i < len(lines): continue
    if i != last + 1: print('   ...')
    last = i
    a, t = lines[i]
    print(f'{count[a + shift] * 100 / total:6.2f} {a:6x}  {t}')
