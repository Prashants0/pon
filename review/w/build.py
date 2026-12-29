"""build.py PON OUT KINDS..: programs as .exe for Windows, next to their sources. KIND: a folder of programs/, `bench`, or `gen:NAME:FROM:TO`."""
import subprocess, sys, os, glob, json, collections, re
from concurrent.futures import ThreadPoolExecutor
PON, OUT, KINDS = os.path.abspath(sys.argv[1]), sys.argv[2], sys.argv[3:]; HERE = os.path.dirname(os.path.abspath(__file__)); os.makedirs(OUT, exist_ok=True)
jobs = []
for k in KINDS:
    if k.startswith('gen:'):
        _, name, a, z = k.split(':')
        for s in range(int(a), int(z)): jobs.append((f'{name}{s}', subprocess.run(['python3', f'{HERE}/../x/genx.py', name, str(s)], capture_output=True, text=True).stdout, [], ''))
    elif k == 'bench': jobs += [(os.path.basename(f)[:-4], open(f).read(), [], '') for f in sorted(glob.glob('crates/pon_fuzz/bench/*.pon'))]
    else:
        inputs = json.load(open(f'programs/{k}/inputs.json')) if os.path.exists(f'programs/{k}/inputs.json') else {}
        for f in sorted(glob.glob(f'programs/{k}/*.rs')):
            i = inputs.get(os.path.basename(f), inputs.get(os.path.basename(f)[:-3], {})); i = i if isinstance(i, dict) else {'stdin': i}
            jobs.append((f'{k}_{os.path.basename(f)[:-3]}', open(f).read(), i.get('args', []), i.get('stdin') or ''))
def one(j):
    name, text, args, stdin = j; open(f'{OUT}/{name}.rs', 'w').write(text); json.dump([args, stdin], open(f'{OUT}/{name}.json', 'w')); r = []
    for m, flags in (('debug', []), ('release', ['--release'])):
        p = subprocess.run([PON, 'build', '--no-daemon', *flags, '--target', 'x86_64-pc-windows-msvc', f'{OUT}/{name}.rs', '-o', f'{OUT}/{name}.{m}.exe'], capture_output=True, text=True)
        if p.returncode: e = (p.stderr + p.stdout).strip().split('\n')[0]; r.append(('CRASH' if 'internal' in e else 'refused', re.sub(r'`.*?`', '``', e)))
        else: r.append(('built', ''))
    return r
n = collections.Counter(); why = collections.Counter()
with ThreadPoolExecutor(4) as ex:
    for j, r in zip(jobs, ex.map(one, jobs)):
        for k, e in r:
            n[k] += 1
            if e: why[e] += 1
            if k == 'CRASH': print(j[0], e)
print(dict(n)); [print(f'{c:5} {e}') for e, c in why.most_common(40)]
