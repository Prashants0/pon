import subprocess, time, re, os, sys
src = open('tools/sim/fill_small.rs').read()
if sys.argv[1] == 'build':
    os.makedirs('pos')
    for k in range(8):
        more = ''.join(f'    if from.len() == {99 + i} {{ total += std::hint::black_box({i + 1}usize) * {i + 3}; }}\n' for i in range(k))
        at = src.index('    for r in')
        open(f'pos/{k}.rs', 'w').write(src[:at] + more + src[at:])
        for w in ('base', 'new'): subprocess.run([f'./{w}.exe', 'build', '--no-daemon', '--release', f'pos/{k}.rs', '-o', f'pos/{w}{k}'], check=True, stdout=subprocess.DEVNULL)
    sys.exit()
def head(p):
    out = subprocess.run(['objdump', '-d', '--no-show-raw-insn', '-b', 'binary', '-m', 'i386:x86-64', p], capture_output=True, text=True).stdout
    return ' '.join(re.findall(r'cmp +\$0x1e8480,\S+\n.*?\bj\w+ +0x(\w+)', out))
t = {}
for _ in range(60):
    for k in range(8):
        for w in ('base', 'new'):
            b = time.perf_counter(); subprocess.run([f'pos/{w}{k}'], stdout=subprocess.DEVNULL); t.setdefault((w, k), []).append(time.perf_counter() - b)
m = lambda x: sorted(x)[len(x) // 4] * 1e3
for k in range(8): print(f"POS {k} base {m(t['base', k]):.2f} new {m(t['new', k]):.2f} ratio {m(t['new', k]) / m(t['base', k]):.3f}  loops at base {head(f'pos/base{k}')} new {head(f'pos/new{k}')}")
a, b = ([m(t[w, k]) for k in range(8)] for w in ('base', 'new'))
print(f'POS all: base {min(a):.2f}..{max(a):.2f} new {min(b):.2f}..{max(b):.2f} mean ratio {sum(b) / sum(a):.3f}')
