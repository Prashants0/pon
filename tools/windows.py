"""windows.py build PON FOLDER [PART/OF]    ordinary programs and bench as .exe for Windows, on any computer
windows.py run FOLDER                  on Windows: each of them against rustc there, output and exit code
windows.py native PON FOLDER           on Windows: Pon there writes the same programs, byte for byte, and `pon run` does the same
windows.py edges FOLDER                on Windows: arguments, variables, console, closed pipes; the first part of `build` has them

usage/, trial/, large/, ordinary/ of programs/ and the programs of crates/pon_fuzz/bench, in both modes.
Pon may refuse a program that needs a part of the library which does not exist for Windows yet, nothing else."""
import collections, glob, json, os, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

sys.stdout.reconfigure(encoding='utf8', errors='replace')
MODES = [('debug', [], []), ('release', ['--release'], ['-O'])]
MISSING = 'does not exist for Windows yet'
# What is known to be different, with the reason.
KNOWN = {}

def build(pon, folder, part='1/1'):
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    inputs = json.load(open(root + '/programs/usage/inputs.json'))
    files = [f for k in ('usage', 'trial', 'large', 'ordinary') for f in sorted(glob.glob(f'{root}/programs/{k}/*.rs'))]
    # What Pon refuses on every computer is known already.
    refused = {l.split()[0] for l in open(root + '/programs/known.txt') if l.split()[1:2] == ['refused:']}
    files = [f for f in files if '/'.join(f.split('/')[-2:]).removesuffix('.rs') not in refused]
    files += sorted(glob.glob(root + '/crates/pon_fuzz/bench/*.pon'))
    part, of = map(int, part.split('/'))
    os.makedirs(folder, exist_ok=True)
    if part == 1:
        for name, text in EDGES.items():
            at = f'{folder}/edge_{name}'
            open(at + '.rs', 'w', encoding='utf8').write(text)
            for mode, ours, _ in MODES: subprocess.run([os.path.abspath(pon), 'build', '--no-daemon', *ours, '--target', 'x86_64-pc-windows-msvc', at + '.rs', '-o', f'{at}.{mode}.exe'])
    def one(f):
        kind, name = f.split('/')[-2:]
        i, name = inputs.get(name, {}) if kind == 'usage' else {}, f'{kind}_{name.rsplit(".", 1)[0]}'
        i = i if isinstance(i, dict) else {'stdin': i}
        at = f'{folder}/{name}'
        open(at + '.rs', 'w', encoding='utf8').write(open(f, encoding='utf8').read())
        json.dump([i.get('args', []), i.get('stdin') or ''], open(at + '.json', 'w'))
        for mode, ours, _ in MODES:
            p = subprocess.run([os.path.abspath(pon), 'build', '--no-daemon', *ours, '--target', 'x86_64-pc-windows-msvc', at + '.rs', '-o', f'{at}.{mode}.exe'], capture_output=True, text=True)
            says = p.stdout + p.stderr
            if p.returncode and MISSING in says: return name, 'refused', ''
            if p.returncode: return name, 'WRONG', next((l for l in says.split('\n') if l), '')[:200]
        return name, 'built', ''
    return one, files[part - 1::of]

def go(*command, stdin='', seconds=60):
    try: p = subprocess.run(command, input=stdin.encode(), capture_output=True, timeout=seconds)
    except subprocess.TimeoutExpired: return 'no end', b'', ''
    return p.returncode & 0xffffffff, p.stdout, p.stderr.decode('utf8', 'replace')

def native(pon, folder):
    pon = os.path.abspath(pon)
    def one(name):
        args, stdin = json.load(open(f'{folder}/{name}.json'))
        for mode, ours, _ in MODES:
            there, here = f'{folder}/{name}.{mode}.exe', f'{folder}/{name}.{mode}.n.exe'
            if not os.path.exists(there): return name, 'refused', ''
            p = go(pon, 'build', *ours, f'{folder}/{name}.rs', '-o', here)
            if p[0]: return name, 'WRONG', f'{mode}: {p[2][:300]}'
            if open(there, 'rb').read() != open(here, 'rb').read(): return name, 'WRONG', f'{mode}: another program than the one from Linux'
            want, got = go(os.path.abspath(there), *args, stdin=stdin), go(pon, 'run', *ours, f'{folder}/{name}.rs', '--', *args, stdin=stdin)
            # The number of the main thread is another one each time.
            same = lambda r: (*r[:2], re.sub(r"(?m)^(thread '.*?') \(\d+\)", r'\1', r[2]))
            if same(want) != same(got): return name, 'WRONG', f'{mode}: alone {want[0]} {want[1][-100:]} {want[2][-200:]!r}, `pon run` {got[0]} {got[1][-100:]} {got[2][-200:]!r}'
        return name, 'same', ''
    return one, sorted(os.path.basename(f)[:-5] for f in glob.glob(folder + '/*.json'))

def run(folder):
    def panic(err):
        m = re.search(r'panicked at ([^\n]*?):(\d+:\d+):\r?\n(.*)', err, re.S)
        # Where in its library a program stops is not the same line in rustc's and in Pon's.
        # After a panic that is caught others may follow; the number of a thread is another one each time.
        rest = re.sub(r"(?m)^(thread '.*?') \(\d+\)", r'\1', re.sub(r'(?m)^note: .*\n?', '', m[3])) if m else ''
        rest = re.sub(r'panicked at (?:[^\n]*[/\\])?library[/\\][^\n]*:\d+:\d+:', 'panicked at library:', rest)
        return m and ('library' if re.search(r'(^|[/\\])library[/\\]', m[1]) else m[2], rest.strip())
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

# What needs a certain way to be started: (source, how). Both programs must do the same.
SHOW = 'use std::io::Write; fn main() { for a in std::env::args_os() { eprintln!("{:?}", a) } for a in std::env::args() { println!("{:?}", a) } %s }'
VARS = 'fn main() { for v in ["Ü", "ü", "BAD", "EMPTY", "NONE", "=x", ""] { println!("{:?} {:?}", std::env::var(v), std::env::var_os(v)) } let mut all: Vec<_> = std::env::vars_os().collect(); all.sort(); println!("{:?}", all) }'
READ = 'use std::io::BufRead; fn main() { let mut s = String::new(); let mut i = std::io::stdin().lock(); loop { s.clear(); let n = i.read_line(&mut s); println!("{:?} {:?}", n, s); if n.map_or(true, |n| n == 0) { break } } println!("{:?}", i.read_line(&mut s)) }'
TEXT = '''use std::io::{IsTerminal, Write};
fn main() {
    println!("é漢😀 {} {}", "ä".repeat(600), "漢".repeat(400)); print!("ohne Ende ü"); eprintln!("Fehler ß"); println!("{}", std::io::stdout().is_terminal());
    let mut o = std::io::stdout();
    for b in "é漢😀.".bytes() { let r = o.write_all(&[b]); o.flush().unwrap(); if r.is_err() { println!("{:?}", r) } }
    let mut all = String::new();
    for b in "ß漢😀.".bytes() { all += &format!("{:?} ", std::io::stderr().write(&[b]).map_err(|e| e.kind())) }
    for b in [&b"a\\xffb\\n"[..], b"\\xc3x\\n", b"\\xf0\\x9f", b"\\n", b"\\n"] { all += &format!("{:?} ", std::io::stderr().write_all(b)) }
    println!("{all}");
}'''
LOST = 'use std::io::Write; fn main() { let e = std::io::stdout().write_all(b"x\\n").unwrap_err(); eprintln!("{:?} {:?} {}", e.kind(), e.raw_os_error(), e); println!("y") }'
ENDS = 'fn deep(n: u64) -> u64 { let a = [n; 64]; if n == 0 { 0 } else { deep(n - 1) + a[(n %% 64) as usize] } } fn main() { println!("begin"); %s }'
LINES = ['', '"', '""', '" "', 'a b', 'a  b\t c ', '"a b" c', 'a"b c"d', 'a""b', '"a""b"', '"a"" b', r'\a \\b c\\', r'\"a', r'\\"a b"', r'\\\"a b', r'"a\\" b', r'"a\" b', r'"\\server\s\"', 'a "', 'a ""', "'a b' c", 'ä 漢 😀', 'a\ud800 b', '\udc00']
EDGES = {'args': SHOW % '', 'vars': VARS, 'read': READ, 'text': TEXT, 'lost': LOST, 'deep': ENDS % 'println!("{}", deep(50_000_000))', 'abort': ENDS % 'std::process::abort()'}

def edges(folder):
    import ctypes, msvcrt
    from ctypes import wintypes as w
    k = ctypes.WinDLL('kernel32', use_last_error=True)
    k.CreateFileW.restype = k.GetStdHandle.restype = w.HANDLE
    def said(err): return re.sub(rb'\s*(^thread .*$|^panicked at .*$|^note: .*$|^$)\s*', b'\n', err, flags=re.M).strip()
    def quiet(exe, line='x', **how):
        p = subprocess.run(line, executable=exe, stdout=subprocess.PIPE, stderr=subprocess.PIPE, **how)
        return p.returncode & 0xffffffff, p.stdout, said(p.stderr)
    def args(exe): return [quiet(exe, l) for l in ['x ' + l for l in LINES] + LINES[1:] + ['"x y"z a', 'x\ty', ' x']]
    def variables(exe): return quiet(exe, env={'SYSTEMROOT': os.environ['SYSTEMROOT'], 'ü': '漢', 'BAD': 'a\ud800', 'EMPTY': '', 'z': '1', 'Y': '2'})
    def lost(exe):
        r, s = os.pipe(); os.close(r)
        p = subprocess.run([exe], stdout=s, stderr=subprocess.PIPE); os.close(s)
        return p.returncode, said(p.stderr)
    # A console with an old set of characters, as many have it, and keys that somebody presses.
    class Key(ctypes.Structure): _fields_ = [('type', w.WORD), ('pad', w.WORD), ('down', w.BOOL), ('n', w.WORD), ('key', w.WORD), ('scan', w.WORD), ('char', w.WCHAR), ('state', w.DWORD)]
    k.ReadConsoleOutputCharacterW.argtypes = [w.HANDLE, w.LPWSTR, w.DWORD, w._COORD, ctypes.POINTER(w.DWORD)]
    k.FillConsoleOutputCharacterW.argtypes = [w.HANDLE, w.WCHAR, w.DWORD, w._COORD, ctypes.POINTER(w.DWORD)]
    k.SetConsoleCursorPosition.argtypes = [w.HANDLE, w._COORD]
    k.WriteConsoleInputW.argtypes = [w.HANDLE, ctypes.c_void_p, w.DWORD, ctypes.POINTER(w.DWORD)]
    def console(name, access=0xC0000000):
        h = k.CreateFileW(name, access, 3, None, 3, 0, None)
        return h, msvcrt.open_osfhandle(h, 0)
    def text(exe):
        (h, out), n = console('CONOUT$'), w.DWORD()
        k.FillConsoleOutputCharacterW(h, ' ', 9000, w._COORD(0, 0), n); k.SetConsoleCursorPosition(h, w._COORD(0, 0))
        code = subprocess.run([exe], stdout=out, stderr=out).returncode
        t = ctypes.create_unicode_buffer(9000)
        k.ReadConsoleOutputCharacterW(h, t, 8000, w._COORD(0, 0), n); os.close(out)
        return code == 101, re.sub(r'thread .*?printing to', '', t[:8000]).split('note:')[0].rstrip()
    def read(exe):
        (h, inp), n = console('CONIN$'), w.DWORD()
        typed = 'aé漢\r\rx\x1a\r'
        all = []
        # Characters of two halves, one of them where what is read at once ends, and halves alone
        for typed in [typed, '😀\r\x1a\r', 'a' * 2729 + '😀b\r\x1a\r', 'a' * 1023 + '😀\r\x1a\r', 'x\ud83dy\r\x1a\r', 'x\ude00\r\x1a\r', '\ud83d\x1a\r\x1a\r']:
            b = typed.encode('utf-16-le', 'surrogatepass')
            units = [chr(b[i] | b[i + 1] << 8) for i in range(0, len(b), 2)]
            keys = (Key * (2 * len(units)))(*[Key(1, 0, d, 1, 13 if c == '\r' else 0, 0, c, 0) for c in units for d in (1, 0)])
            for i in range(0, len(keys), 1000): k.WriteConsoleInputW(h, ctypes.byref(keys, i * ctypes.sizeof(Key)), min(1000, len(keys) - i), n)
            try: all.append(subprocess.run([exe], stdin=inp, stdout=subprocess.PIPE, timeout=10).stdout)
            except subprocess.TimeoutExpired: all.append('waits')
            k.FlushConsoleInputBuffer(h)
        os.close(inp)
        return all
    def piped(exe): return [quiet(exe, input=i) for i in (b'', b'a', b'a\r\nb\n\nc', b'a\xff\nb', b'x' * 20000 + b'\n' + b'y' * 9000)]
    def parts(a, b): n = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), 0); return a[max(0, n - 60):][:300], b[max(0, n - 60):][:300]
    how = {'args': [args], 'vars': [variables], 'lost': [lost], 'deep': [quiet], 'abort': [quiet], 'text': [quiet, text], 'read': [piped, read]}
    k.FreeConsole(); k.AllocConsole(); k.SetConsoleOutputCP(437); k.SetConsoleCP(437)
    bad = 0
    for name, ways in how.items():
        at = f'{folder}/edge_{name}'
        subprocess.run(['rustc', '--edition', '2024', '-Awarnings', at + '.rs', '-o', at + '.r.exe'], check=True)
        for mode, _, _ in MODES:
            for way in ways:
                want, got = way(os.path.abspath(at + '.r.exe')), way(os.path.abspath(f'{at}.{mode}.exe'))
                if isinstance(want, list): want, got = next(((a, b) for a, b in zip(want, got) if a != b), (want, want))
                good = want == got
                bad += not good
                if not good: want, got = parts(repr(want), repr(got))
                print('same    ' if good else 'WRONG   ', name, mode, way.__name__, '' if good else f'\n   rustc {want}\n   Pon   {got}')
    return bad

if sys.argv[1] == 'edges': sys.exit(edges(sys.argv[2]) > 0)
one, jobs = {'build': build, 'run': run, 'native': native}[sys.argv[1]](*sys.argv[2:])
with ThreadPoolExecutor(os.cpu_count()) as pool: results = list(pool.map(one, jobs))
count, bad = collections.Counter(), 0
for name, what, why in results:
    count[what] += 1
    if what == 'WRONG' and name in KNOWN: print('known   ', name, '|', KNOWN[name])
    elif what == 'WRONG': bad += 1; print('WRONG   ', name, '|', why)
    elif what == 'same' and name in KNOWN: print('repaired', name, '- take it out of KNOWN')
print(f'{dict(count)}, {bad} new faults')
sys.exit(bad > 0 or not results)
