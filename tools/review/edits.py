"""edits.py SEED COUNT PON: programs of traits.py, each edited ten times; the background process and --no-daemon must say the same."""
import sys, os, random, tempfile, collections, subprocess as sp
from concurrent.futures import ThreadPoolExecutor
from traits import program
seed, count, pon = int(sys.argv[1]), int(sys.argv[2]), os.path.abspath(sys.argv[3]); D = tempfile.mkdtemp(prefix='edits'); tally = collections.Counter()
def edit(r, l, gone):
    k = r.random(); i = r.randrange(len(l))
    impls = [j for j, x in enumerate(l) if x.startswith(('impl', '#[cfg(test)] impl')) and ' for ' in x] or [i]
    if k < .35: gone.append(l.pop(r.choice(impls)))
    elif k < .55 and gone: l.insert(r.randrange(len(l)), gone.pop(r.randrange(len(gone))))
    elif k < .7: j = r.choice(impls); l[j] = l[j].replace('T: Clone', 'T: Clone + Tr') if 'T: Clone>' in l[j] else l[j].replace(' + Tr', '')
    elif k < .8:
        for j, x in enumerate(l):
            if x.startswith('#[derive(') and r.random() < .5: l[j] = r.choice([x.replace('Clone, ', ''), x.replace('derive(', 'derive(Default, ', 1), x[x.index(')] ') + 3:]]); break
    elif k < .88: j = r.choice(impls); l[j] = l[j][13:] if l[j].startswith('#[cfg(test)] ') else '#[cfg(test)] ' + l[j]
    elif k < .94: r.shuffle(l)
    else: l.insert(0, '')
def said(*a):
    try: q = sp.run([pon, 'check', *a], capture_output=True, timeout=60); return q.returncode, q.stdout + q.stderr
    except sp.TimeoutExpired: return 'no end', b''
def one(i):
    r = random.Random(seed * 7919 + i); l = program(r)[0].splitlines(); f = f'{D}/e{i}.rs'; gone = []; out = []
    for n in range(11):
        open(f, 'w').write('\n'.join(l) + '\n'); a, b = said(f), said('--no-daemon', f); tally['edits'] += 1
        if a != b: tally['different'] += 1; g = f'{f}.{n}'; open(g, 'w').write('\n'.join(l)); out.append(f'DIFFERENT {g}\n {a}\n {b}'[:1500])
        if a[0] not in (0, 1) or b'internal' in a[1]: tally['crash'] += 1; out.append(f'CRASH {f} {n} {a}'[:900])
        edit(r, l, gone)
        if not l: break
    return out
with ThreadPoolExecutor(4) as pool:
    for o in pool.map(one, range(count)):
        for x in o: print(x, flush=True)
print(dict(tally)); sys.exit(tally['different'] + tally['crash'] > 0)
