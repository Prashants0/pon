"""stable.py BASE NEW: reading a file that somebody writes. Each writer is a process of its own."""
import collections, multiprocessing as mp, os, random, re, subprocess, sys, tempfile, time, statistics
pons = {'base': os.path.abspath(sys.argv[1]), 'new': os.path.abspath(sys.argv[2])}; only = sys.argv[3:]
D = os.path.realpath(tempfile.mkdtemp(prefix='stable')) if __name__ == '__main__' else '.'; os.chdir(D)
E = {**os.environ, 'PON_IDLE_MS': '4000'}
PAD = '// ' + 'x' * 96 + '\n'
def text(n, pad=3000, more=''): return (f'const A: u32 = {n};\n' + PAD * pad + f'const B: u32 = {n};\nfn main() {{ println!("{{A}} {{B}}"); }}\n#[test] fn t() {{ assert_eq!(A, B); }}\n' + more).encode()
def go(pon, *a, t=20, **k):
    b = time.time()
    try: p = subprocess.run([pon, *a], capture_output=True, text=True, timeout=t, env=E, **k)
    except subprocess.TimeoutExpired: return 'no end', time.time() - b
    o = (p.stdout + p.stderr).strip()
    m = re.fullmatch(r'(\d+) (\d+)', o)
    if m: return ('whole' if m[1] == m[2] else 'MIX'), time.time() - b
    if p.returncode == 0: return 'ok', time.time() - b
    e = re.search(r'error\[([\w-]+)\]:? ?(.*)', o); r = f'{e[1]}: {e[2]}' if e else f'exit {p.returncode} {o[:60]}'
    return re.sub(r'\d+', '#', r.replace(D, ''))[:90], time.time() - b
def put(h, b, at): os.lseek(h, at, 0); os.write(h, b)
def sure(what, *a):
    # On Windows it may be refused while a reader has the file open.
    for _ in range(2000):
        try: return what(*a)
        except PermissionError: time.sleep(.0005)
    raise SystemExit('the writer cannot write')
def nap(s):
    e = time.perf_counter() + s
    if s > .002: time.sleep(s)
    while time.perf_counter() < e: pass
def in_place(f, gap):          # same size, over the old text, in one piece
    h = os.open(f, os.O_WRONLY | getattr(os, 'O_BINARY', 0)); k = 0
    while 1: k += 1; put(h, text(1111 if k % 2 else 2222), 0); nap(gap)
def in_halves(f, gap):         # same size, two pieces right after each other
    h = os.open(f, os.O_WRONLY | getattr(os, 'O_BINARY', 0)); k = 0
    while 1:
        k += 1; t = text(1111 if k % 2 else 2222); m = len(t) // 2; put(h, t[:m], 0); put(h, t[m:], m); nap(gap)
def trunc(f, gap):             # as most programs save
    k = 0
    while 1: k += 1; open(f, 'wb').write(text(1111 if k % 2 else 2222)); nap(gap)
def pieces(f, gap):            # truncated, then in four pieces with 1 ms between them
    k = 0
    while 1:
        k += 1; t = text(1111 if k % 2 else 2222); h = open(f, 'wb', buffering=0); m = len(t) // 4 + 1
        for i in range(4): h.write(t[i * m:(i + 1) * m]); nap(.001)
        h.close(); nap(gap)
def rename(f, gap):
    k = 0
    while 1: k += 1; open(f + '.n', 'wb').write(text(1111 if k % 2 else 2222, 3000 + k % 2)); sure(os.replace, f + '.n', f); nap(gap)
def aside(f, gap):             # the old one is renamed to a backup first, then a new one written (vim with backupcopy=no)
    k = 0
    while 1: k += 1; sure(os.replace, f, f + '~'); nap(.001); open(f, 'wb').write(text(1111 if k % 2 else 2222)); nap(gap)
def save(writer, gap, count, *mode):
    for name, pon in pons.items():
        f = f'{D}/{name}_{writer.__name__}.rs'; open(f, 'wb').write(text(1111)); go(pon, 'run', f, *mode)
        w = mp.Process(target=writer, args=(f, gap), daemon=True); w.start(); time.sleep(.1); c = collections.Counter(); ts = []; r = random.Random(1)
        for _ in range(count): a, s = go(pon, 'run', f, *mode); c[a if w.is_alive() else 'NO WRITER'] += 1; ts.append(s); time.sleep(r.random() * .004)
        w.kill(); w.join()
        print(f'{writer.__name__} every {gap * 1e3:g} ms {" ".join(mode)} {name}: {dict(c.most_common())} median {statistics.median(ts) * 1e3:.1f} ms, longest {max(ts) * 1e3:.0f}', flush=True)
def want(k): return not only or k in only
def main():
    N = int(os.environ.get('N', 150))
    if want('save'):
        for w, g in ((in_place, 0), (in_place, .02), (in_halves, .02), (trunc, .02), (pieces, .02), (rename, .005), (aside, .02)):
            save(w, g, N); save(w, g, N // 2, '--no-daemon')
    if want('odd'):
        f = f'{D}/odd.rs'; open(f, 'wb').write(text(7, 3)); os.symlink('odd.rs', 'link.rs'); os.mkdir('sub'); os.symlink('../link.rs', 'sub/l2.rs')
        ro = f'{D}/ro.rs'; open(ro, 'wb').write(text(7, 3)); os.chmod(ro, 0o444)
        fu = f'{D}/future.rs'; open(fu, 'wb').write(text(7, 3)); os.utime(fu, (4e9, 4e9)); pa = f'{D}/past.rs'; open(pa, 'wb').write(text(7, 3)); os.utime(pa, (0, 0))
        os.mkfifo('pipe')
        sh = lambda pon, c: ['/bin/bash', '-c', c.replace('PON', pon)]
        for name, pon in pons.items():
            for a in ('odd.rs', f, 'link.rs', 'sub/l2.rs', './sub/../odd.rs', 'ro.rs', 'future.rs', 'past.rs'):
                r = [go(pon, 'run', a, '--time') for _ in range(2)]
                p = subprocess.run([pon, 'check', a, '--time'], capture_output=True, text=True, env=E).stderr.strip().split('\n')[-1]
                print(name, a, go(pon, 'run', a)[0], p)
            for c in ('PON run /dev/stdin --time < odd.rs', 'PON run /dev/fd/3 --time 3< odd.rs', 'cat odd.rs | PON run /dev/stdin --time', 'PON run <(cat odd.rs) --time', '(cat odd.rs > pipe &) ; PON run pipe --time',
                      '(head -c 20 odd.rs; sleep .3; tail -c +21 odd.rs) | PON run /dev/stdin --time', '(read x; PON run /dev/stdin --time) < odd.rs', 'cp odd.rs gone.rs; exec 3< gone.rs; rm gone.rs; PON run /dev/fd/3 --time',
                      'mkdir -p d; cp odd.rs d; cd d; rm -r ../d; PON run ../odd.rs --time', 'mkdir -p e; cp odd.rs e/a.rs; cd e; mv ../e ../e2; PON run a.rs --time; mv ../e2 ../e', 'PON test odd.rs --time', 'PON build odd.rs -o o.x --time && ./o.x', 'PON run /proc/version --time', 'ln -sf /dev/stdin in.rs; PON run in.rs --time < odd.rs', 'PON run /proc/$$/fd/3 --time 3< odd.rs', 'cd /dev; PON run stdin --time < $OLDPWD/odd.rs', 'cd /dev/fd; PON run 3 --time 3< $OLDPWD/odd.rs', 'PON run --no-daemon /dev/stdin --time < odd.rs', 'PON run --no-daemon /dev/fd/3 --time 3< odd.rs', 'PON check /dev/stdin <<< "fn main() { let x: i32 = false; }"', 'PON run /dev/stdin <<< "fn main() { println!(\"here\"); }"', ': > empty.rs; PON check empty.rs'):
                p = subprocess.run(sh(pon, c), capture_output=True, text=True, env=E); o = (p.stdout + p.stderr).strip().split('\n')
                print(name, '|', c, '|', p.returncode, '|', o[0][:90], '|', o[-1][:110], flush=True)
    if want('gone'):
        # The file is removed, or its rights are taken, some time after the start. A complete text was read, if the file was opened.
        for how in ('remove', 'folder in its place', *(['no rights', 'file for its folder'] if os.name != 'nt' else [])):
            for name, pon in pons.items():
                c = collections.Counter(); r = random.Random(2)
                for i in range(N * 2):
                    f = f'{D}/{how[:2]}{name}{i}/g.rs'; os.mkdir(os.path.dirname(f)); open(f, 'wb').write(text(5, 300))
                    p = subprocess.Popen([pon, 'run', f, *(['--no-daemon'] if i % 2 else [])], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=E); nap(r.random() * .008)
                    if how == 'no rights': os.chmod(f, 0)
                    else:
                        sure(os.remove, f)
                        if how[:2] == 'fo': os.mkdir(f)
                    if how[:2] == 'fi': os.rmdir(os.path.dirname(f)); open(os.path.dirname(f), 'w').close()
                    o = p.communicate(); e = re.search(r'error\[?.*', o[1]); c[o[0].strip() if o[0].strip() == '5 5' else re.sub(r'\S*[/\\]g\.rs', 'FILE', e[0] if e else o[1])[:80] or f'exit {p.returncode}'] += 1
                print(how, name, dict(c.most_common()), flush=True)
    if want('ever'):
        for name, pon in pons.items():
            for what, c in (('slow append', 'while :; do echo "// more"; done >> F'), ('fast append', "yes '// more more more more more more more more more more more more' >> F")):
                f = f'{D}/ever.rs'; open(f, 'wb').write(text(5, 3)); w = subprocess.Popen(['/bin/bash', '-c', 'ulimit -f 6000000; ' + c.replace('F', f)], start_new_session=True); time.sleep(.05)
                for m in ([], ['--no-daemon']): print(what, name, *m, '%s after %.2f s, file %d MB' % (*go(pon, 'run', f, *m, t=8), os.path.getsize(f) >> 20), flush=True)
                os.killpg(w.pid, 9); w.wait(); os.remove(f)
    if want('time'):
        f = f'{D}/hello.rs'; open(f, 'w').write('fn main() { println!("Hello"); }\n'); big = f'{D}/big.rs'; open(big, 'wb').write(text(5, 20000))
        for g, n in ((f, 500), (big, 60)):
            ts = {k: [] for k in pons}
            for p in pons.values(): go(p, 'check', g)
            for i in range(n):
                for k in (list(pons) if i % 2 else list(pons)[::-1]):
                    b = time.perf_counter(); subprocess.run([pons[k], 'check', g], env=E, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL); ts[k].append((time.perf_counter() - b) * 1e3)
            print(os.path.basename(g), {k: 'median %.3f tenth %.3f least %.3f ms' % (statistics.median(v), sorted(v)[len(v) // 10], min(v)) for k, v in ts.items()}, flush=True)
if __name__ == '__main__': main()
