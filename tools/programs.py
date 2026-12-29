"""programs.py PON [PART/OF] [WORKERS]: every program in programs/ with Pon and with rustc, in both modes.

found/  small programs that showed a fault of Pon once; it may refuse them, but not treat them differently
rules/  small programs about one rule each (rules.txt)
usage/, trial/, large/, ordinary/  ordinary programs, which must work
What is known to be wrong is in programs/known.txt with the reason. Anything else that is wrong fails.
With PON_RUSTC_ANSWERS=FOLDER what rustc said, and what its programs printed, is kept there for the next time."""
import glob, hashlib, json, os, signal, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__))) + '/programs'
PON = os.path.abspath(sys.argv[1])
part, of = map(int, sys.argv[2].split('/')) if len(sys.argv) > 2 else (1, 1)
workers = int(sys.argv[3]) if len(sys.argv) > 3 else max(2, (os.cpu_count() or 2) - 1)
MODES = [('debug', [], []), ('release', ['--release'], ['-O'])]
if os.environ.get('PON_MODES'):
    wanted = set(os.environ['PON_MODES'].split(','))
    MODES = [m for m in MODES if m[0] in wanted]

def run(seconds, *command, stdin=b''):
    p = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
    try: out, err = p.communicate(stdin, seconds)
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL); p.communicate(); return 'no end', '', ''
    return p.returncode, out.decode('utf8', 'replace'), err.decode('utf8', 'replace')

def first(text): return next((l for l in text.split('\n') if l), '')[:150]

KEPT = os.environ.get('PON_RUSTC_ANSWERS')
VERSION = subprocess.run(['rustc', '-vV'], capture_output=True, text=True).stdout
if KEPT: os.makedirs(KEPT, exist_ok=True)

def rust(d, src, text, flags, args, stdin):
    """What rustc says about a program, and what the program does: (code, message, result)."""
    key = hashlib.sha256(json.dumps([VERSION, text, flags, args, stdin.decode('latin1')]).encode()).hexdigest()
    at = KEPT and f'{KEPT}/{key}'
    if at and os.path.exists(at): return json.load(open(at))
    code, _, err = run(180, 'rustc', '--edition', '2024', '-Awarnings', *flags, src, '-o', d + '/r')
    says = [code, err, [] if code else list(run(30, d + '/r', *args, stdin=stdin)[:2])]
    # Neither a problem of this computer nor a time limit is an answer.
    if at and code in (0, 1) and (code == 0 or 'error' in err and 'linking with' not in err) and says[2][:1] != ['no end']:
        with open(f'{at}.{os.getpid()}', 'w') as f: json.dump(says, f)
        os.replace(f'{at}.{os.getpid()}', at)
    return says

def look(job):
    name, text, args, stdin = job
    with tempfile.TemporaryDirectory() as d:
        src = d + '/program.rs'; open(src, 'w').write(text)
        code, out, err = run(20, PON, 'check', '--no-daemon', src)
        if code not in (0, 1) or 'internal-error' in err + out: return name, 'CRASH', f'{code} {first(err + out)}'
        if code == 1:
            valid = rust(d, src, text, [], args, stdin)[0] == 0
            return name, 'refused' if valid else 'both refuse', first(err + out)
        for mode, ours, theirs in MODES:
            code, err, want = rust(d, src, text, theirs, args, stdin)
            if code:
                if 'linking with' in err or 'error' not in err: return name, 'RUSTC FAILS', first(err)
                return name, 'WRONG ACCEPT', first(err)
            code, out, err = run(60, PON, 'build', '--no-daemon', *ours, src, '-o', d + '/p')
            if code: return name, 'NO BUILD', f'{code} {first(err + out)}'
            got = run(30, d + '/p', *args, stdin=stdin)
            if want != list(got[:2]): return name, 'DIFFERENT', f'{mode}: {got[0]} {got[1][-60:]!r}, rustc {want[0]} {want[1][-60:]!r}'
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
    wrong = what not in ('same', 'both refuse', 'refused') or what == 'refused' and name.split('/')[0] in ('usage', 'trial', 'large', 'ordinary')
    if wrong and name in known: print('known   ', name, what, '|', known[name])
    elif wrong: bad += 1; print('WRONG   ', name, what, '|', why)
    elif what == 'refused' and name in known and known[name].startswith('refused:'): print('known   ', name, what, '|', known[name])
    elif name in known: print('repaired', name, '- take it out of known.txt')
print(f'part {part} of {of}: {count}, {bad} new faults, {time.time() - began:.0f} s')
sys.exit(bad > 0)
