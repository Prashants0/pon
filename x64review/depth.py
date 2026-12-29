import subprocess, sys
subprocess.run(['rustc', '--edition', '2024', '-Awarnings', 'g/depth.rs', '-o', 'g/r'], check=True); subprocess.run(['bin/pon', 'build', '--no-daemon', 'g/depth.rs', '-o', 'g/p'], check=True)
for kind in ('plain', 'text', 'tree', 'list'):
    found = []
    for who in 'rp':
        lo, hi = 1, 4000000
        while hi - lo > lo // 50 + 1:
            m = (lo + hi) // 2
            if subprocess.run([f'g/{who}', kind, str(m)], capture_output=True).returncode == 0: lo = m
            else: hi = m
        found.append(lo)
    print(kind, 'deepest: rustc debug', found[0], 'pon debug', found[1])
