"""streams.py PON: callers with missing, closed and equal streams. The program must run each time: it writes a file and ends with 7."""
import time, subprocess as sp, sys, os, tempfile, msvcrt, itertools
pon = os.path.abspath(sys.argv[1]); d = tempfile.mkdtemp(); f = d + '\\p.rs'; bad = 0
open(f, 'w').write('use std::io::Read; fn main() { println!("out"); eprintln!("err"); let mut s = String::new(); let n = std::io::stdin().read_to_string(&mut s).unwrap_or(99); std::fs::write(std::env::args().nth(1).unwrap(), format!("ran {n}")).unwrap(); std::process::exit(7) }')
open(d + '\\in.txt', 'w').write('abc')
want = {}
sp.run([pon, 'build', '--no-daemon', f, '-o', d + '\\p.exe'], check=True, capture_output=True)
def start(cmd, have, same, detached):
    si = sp.STARTUPINFO(); si.dwFlags = sp.STARTF_USESTDHANDLES; files = []; h = []
    for i, name in enumerate(('in.txt', 'out.txt', 'err.txt')):
        if not have[i]: h.append(None); continue
        if i == 2 and same and have[1]: h.append(h[1]); continue
        x = open(d + '\\' + name, 'r' if i == 0 else 'w'); files.append(x); k = msvcrt.get_osfhandle(x.fileno()); os.set_handle_inheritable(k, True); h.append(k)
    si.hStdInput, si.hStdOutput, si.hStdError = [x or 0 for x in h]
    p = sp.Popen(cmd, startupinfo=si, close_fds=False, creationflags=detached); 
    try: code = p.wait(12)
    except sp.TimeoutExpired: sp.run(['taskkill', '/F', '/T', '/PID', str(p.pid)], capture_output=True); p.wait(20); time.sleep(1); code = 'NO END'
    for x in files: x.close()
    r = d + '\\r.txt'; ran = open(r).read() if os.path.exists(r) else 'did not run'
    if os.path.exists(r): os.remove(r)
    txt = [open(d + '\\' + n).read().replace('\r', '') if have[i] and not (i == 2 and same and have[1]) else None for i, n in ((1, 'out.txt'), (2, 'err.txt'))]
    return code, ran, txt
KINDS = [int(x) for x in sys.argv[2].split(',')]
for have in itertools.product((True, False), repeat=3):
    for same in (False, True):
        for det in KINDS:
            a = start([d + '\\p.exe', d + '\\r.txt'], have, same, det)
            if a[0] == 'NO END': print('ITSELF NO END', have, same, det, flush=True)
            for m in (['--no-daemon'], []):
                b = start([pon, 'run', *m, f, '--', d + '\\r.txt'], have, same, det)
                if a != b: bad += 1; print('DIFFERENT' if b[0] != 'NO END' else 'NO END', 'in/out/err', have, 'out = err' if same else '', {0: '', 8: 'no console', 16: 'new console', 0x8000000: 'hidden console'}[det], m, 'program itself', a, 'pon run', b, flush=True)
print('STREAMS', bad, 'different of', 32 * len(KINDS))
