"""programs.py PON [PART/OF] [WORKERS]: every program in programs/ with Pon and with rustc, in both modes.

found/  small programs that showed a fault of Pon once; it may refuse them, but not treat them differently
rules/  small programs about one rule each (rules.txt)
usage/, trial/, large/  ordinary programs, which must work
What is known to be wrong is in programs/known.txt with the reason. Anything else that is wrong fails."""
import glob, json, os, signal, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__))) + '/programs'
PON = os.path.abspath(sys.argv[1])
part, of = map(int, sys.argv[2].split('/')) if len(sys.argv) > 2 else (1, 1)
workers = int(sys.argv[3]) if len(sys.argv) > 3 else max(2, (os.cpu_count() or 2) - 1)
MODES = [('debug', [], []), ('release', ['--release'], ['-O'])]

def run(seconds, *command, stdin=b''):
    p = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
    try: out, err = p.communicate(stdin, seconds)
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL); p.communicate(); return 'no end', '', ''
    return p.returncode, out.decode('utf8', 'replace'), err.decode('utf8', 'replace')

def first(text): return next((l for l in text.split('\n') if l), '')[:150]

def look(job):
    name, text, args, stdin = job
    with tempfile.TemporaryDirectory() as d:
        src = d + '/program.rs'; open(src, 'w').write(text)
        code, out, err = run(20, PON, 'check', '--no-daemon', src)
        if code not in (0, 1): return name, 'CRASH', f'{code} {first(err + out)}'
        if code == 1:
            valid = run(120, 'rustc', '--edition', '2024', '-Awarnings', '--emit=metadata', '--out-dir', d, src)[0] == 0
            return name, 'refused' if valid else 'both refuse', first(err + out)
        for mode, ours, theirs in MODES:
            code, _, err = run(180, 'rustc', '--edition', '2024', '-Awarnings', *theirs, src, '-o', d + '/r')
            if code:
                if 'linking with' in err or 'error' not in err: return name, 'RUSTC FAILS', first(err)
                return name, 'WRONG ACCEPT', first(err)
            code, out, err = run(60, PON, 'build', '--no-daemon', *ours, src, '-o', d + '/p')
            if code: return name, 'NO BUILD', f'{code} {first(err + out)}'
            want, got = run(30, d + '/r', *args, stdin=stdin), run(30, d + '/p', *args, stdin=stdin)
            if want[:2] != got[:2]: return name, 'DIFFERENT', f'{mode}: {got[0]} {got[1][-60:]!r}, rustc {want[0]} {want[1][-60:]!r}'
    return name, 'same', ''

inputs = json.load(open(ROOT + '/usage/inputs.json'))
jobs = []
for f in sorted(glob.glob(ROOT + '/*/*.rs')):
    i = inputs.get(os.path.basename(f), {}) if '/usage/' in f else {}
    if not isinstance(i, dict): i = {'stdin': i}
    jobs.append((f[len(ROOT) + 1:-3], open(f).read(), i.get('args', []), (i.get('stdin') or '').encode()))
for n, line in enumerate(open(ROOT + '/rules.txt')):
    tag, text = json.loads(line)
    jobs.append((f'rules/{n}-{tag}', text, [], b''))
known = dict(l.rstrip('\n').split(' ', 1) for l in open(ROOT + '/known.txt') if l.strip())
began = time.time()
with ThreadPoolExecutor(workers) as pool: results = list(pool.map(look, jobs[part - 1::of]))
count, bad = {}, 0
for name, what, why in results:
    count[what] = count.get(what, 0) + 1
    wrong = what not in ('same', 'both refuse', 'refused') or what == 'refused' and name.split('/')[0] in ('usage', 'trial', 'large')
    if wrong and name in known: print('known   ', name, what, '|', known[name])
    elif wrong: bad += 1; print('WRONG   ', name, what, '|', why)
    elif name in known: print('repaired', name, '- take it out of known.txt')
print(f'part {part} of {of}: {count}, {bad} new faults, {time.time() - began:.0f} s')
sys.exit(bad > 0)
