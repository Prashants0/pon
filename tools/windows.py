"""windows.py build PON FOLDER [PART/OF]    ordinary programs and bench as .exe for Windows, on any computer
windows.py run FOLDER                  on Windows: each of them against rustc there, output and exit code

usage/, trial/, large/, ordinary/ of programs/ and the programs of crates/pon_fuzz/bench, in both modes.
Pon may refuse a program that needs a part of the library which does not exist for Windows yet, nothing else."""
import collections, glob, json, os, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

MODES = [('debug', [], []), ('release', ['--release'], ['-O'])]
MISSING = 'does not exist for Windows yet'
# What is known to be different, with the reason.
KNOWN = {'ordinary_template_cow': 'Path still has the rules of Unix'}

def build(pon, folder, part='1/1'):
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    inputs = json.load(open(root + '/programs/usage/inputs.json'))
    files = [f for k in ('usage', 'trial', 'large', 'ordinary') for f in sorted(glob.glob(f'{root}/programs/{k}/*.rs'))]
    files += sorted(glob.glob(root + '/crates/pon_fuzz/bench/*.pon'))
    part, of = map(int, part.split('/'))
    os.makedirs(folder, exist_ok=True)
    def one(f):
        kind, name = f.split('/')[-2:]
        i, name = inputs.get(name, {}) if kind == 'usage' else {}, f'{kind}_{name.rsplit(".", 1)[0]}'
        i = i if isinstance(i, dict) else {'stdin': i}
        at = f'{folder}/{name}'
        open(at + '.rs', 'w').write(open(f).read())
        json.dump([i.get('args', []), i.get('stdin') or ''], open(at + '.json', 'w'))
        for mode, ours, _ in MODES:
            p = subprocess.run([os.path.abspath(pon), 'build', '--no-daemon', *ours, '--target', 'x86_64-pc-windows-msvc', at + '.rs', '-o', f'{at}.{mode}.exe'], capture_output=True, text=True)
            says = p.stdout + p.stderr
            if p.returncode and MISSING in says: return name, 'refused', ''
            if p.returncode: return name, 'WRONG', next((l for l in says.split('\n') if l), '')[:200]
        return name, 'built', ''
    return one, files[part - 1::of]

def run(folder):
    def go(*command, stdin='', seconds=60):
        try: p = subprocess.run(command, input=stdin.encode(), capture_output=True, timeout=seconds)
        except subprocess.TimeoutExpired: return 'no end', b'', ''
        return p.returncode & 0xffffffff, p.stdout, p.stderr.decode('utf8', 'replace')
    def panic(err):
        m = re.search(r'panicked at [^\n]*?:(\d+:\d+):\r?\n(.*)', err, re.S)
        return m and (m[1], re.sub(r'(?m)^note: .*$', '', m[2]).strip())
    def one(name):
        args, stdin = json.load(open(f'{folder}/{name}.json'))
        for mode, _, theirs in MODES:
            ours = f'{folder}/{name}.{mode}.exe'
            if not os.path.exists(ours): return name, 'refused', ''
            # The stack as large as that of Pon's programs: some of rustc's need more than the usual 1 MiB without -O.
            code, _, err = go('rustc', '--edition', '2024', '-Awarnings', *theirs, '-Clink-arg=/STACK:8388608', f'{folder}/{name}.rs', '-o', f'{folder}/{name}.r.exe', seconds=300)
            if code: return name, 'WRONG', 'rustc: ' + err[:200]
            want, got = go(f'{folder}/{name}.r.exe', *args, stdin=stdin), go(ours, *args, stdin=stdin)
            if want[:2] != got[:2] or panic(want[2]) != panic(got[2]):
                a, b = want[1].split(b'\n'), got[1].split(b'\n')
                line = next(((x[:80], y[:80]) for x, y in zip(a, b) if x != y), (len(a), len(b)))
                return name, 'WRONG', f'{mode}: rustc {want[0]}, Pon {got[0]}, {line} {want[2][-150:]!r} {got[2][-150:]!r}'
        return name, 'same', ''
    return one, sorted(os.path.basename(f)[:-5] for f in glob.glob(folder + '/*.json'))

one, jobs = {'build': build, 'run': run}[sys.argv[1]](*sys.argv[2:])
with ThreadPoolExecutor(os.cpu_count()) as pool: results = list(pool.map(one, jobs))
count, bad = collections.Counter(), 0
for name, what, why in results:
    count[what] += 1
    if what == 'WRONG' and name in KNOWN: print('known   ', name, '|', KNOWN[name])
    elif what == 'WRONG': bad += 1; print('WRONG   ', name, '|', why)
    elif what == 'same' and name in KNOWN: print('repaired', name, '- take it out of KNOWN')
print(f'{dict(count)}, {bad} new faults')
sys.exit(bad > 0 or not results)
