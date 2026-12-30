# patch.py OLD NEW : times two executables and copies of NEW with single instructions replaced
import sys, re, os, subprocess, time
old, new = sys.argv[1:3]
b = open(new, 'rb').read()
def division(b): return b.replace(bytes.fromhex('48c1ea200f85'), bytes.fromhex('48c1ea2090e9'))
def compare(b):
    b = re.sub(rb'\x40\x80\xff(.)', lambda m: b'\x40\x83\xff' + m[1], b, flags=re.S)
    return b.replace(b'\x40\x84\xff', b'\x40\x85\xff')
def folded(b):
    for x, y in (('488b56284c39ca0f86', '0f1f004c3b4e280f83'), ('488b4e284c39c90f86', '0f1f004c3b4e280f83')): b = b.replace(bytes.fromhex(x), bytes.fromhex(y))
    return b
runs = {'old, folded': folded(open(old, 'rb').read()), 'old': open(old, 'rb').read(), 'new': b, 'long division': division(b), 'cmpl': compare(b), 'both': compare(division(b))}
best = {}
for k, v in runs.items():
    p = '/tmp/p_' + k.replace(' ', '_')
    open(p, 'wb').write(v); os.chmod(p, 0o755)
out = None
for _ in range(15):
    for k in runs:
        t = time.perf_counter(); r = subprocess.run(['/tmp/p_' + k.replace(' ', '_')], capture_output=True).stdout
        best[k] = min(best.get(k, 9), time.perf_counter() - t)
        assert out in (None, r); out = r
print('  '.join(f'{k} {v*1000:.0f}' for k, v in best.items()), '  bytes changed', sum(x != y for x, y in zip(b, runs['long division'])), sum(x != y for x, y in zip(b, runs['cmpl'])), sum(x != y for x, y in zip(runs['old'], runs['old, folded'])))
