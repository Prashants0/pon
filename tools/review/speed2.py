import subprocess as sp, time, statistics as st, hashlib, os, glob, resource
def run(c):
    a = resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime; p = sp.run(c, capture_output=True); assert p.returncode == 0, (c, p.stderr[:200])
    return resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime - a
for n in ('stack', 'scanner', 'machine', 'formula', 'report', 'text'):
    f = f'crates/pon_fuzz/bench/{n}.pon'
    for t in ('before', 'after'): run([f'./{t}', 'build', '--no-daemon', '--release', f, '-o', f'{n}-{t}'])
    same = open(f'{n}-before', 'rb').read() == open(f'{n}-after', 'rb').read()
    T = {t: [] for t in ('before', 'after')}
    for i in range(13):
        for t in (('before', 'after') if i % 2 else ('after', 'before')): T[t].append(run([f'./{n}-{t}']))
    a, b = st.median(T['before']), st.median(T['after'])
    print(f'RUN {n}: before {a:.3f} after {b:.3f} ratio {b/a:.3f} least {min(T["after"])/min(T["before"]):.3f} {"the same file" if same else "other code"}', flush=True)
for f in sorted(glob.glob('programs/large/*.rs')):
    try:
        T = {t: [] for t in ('before', 'after')}
        for i in range(21):
            for t in (('before', 'after') if i % 2 else ('after', 'before')): T[t].append(run([f'./{t}', 'check', '--no-daemon', f]))
        a, b = st.median(T['before']), st.median(T['after']); print(f'CHECK {os.path.basename(f)}: before {a*1000:.1f} ms after {b*1000:.1f} ms ratio {b/a:.3f}', flush=True)
    except AssertionError as e: print('CHECK', f, str(e)[:100])
