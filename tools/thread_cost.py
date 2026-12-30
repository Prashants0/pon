#!/usr/bin/env python3
"""Compare release thread primitives with rustc -O, checking every result.

Run as python3 tools/thread_cost.py path/to/pon [rounds]. Times include
process startup. Alternate the run order to reduce drift on shared hosts.
"""
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile
import time

CASES = {
    'mutex': """
use std::sync::Mutex;
fn main() {
    let m = Mutex::new(0usize);
    for _ in 0..5000000 { *m.lock().unwrap() += 1; }
    println!("{}", m.into_inner().unwrap());
}
""",
    'channel': """
use std::sync::mpsc::channel;
fn main() {
    let (tx, rx) = channel();
    let mut sum = 0usize;
    for n in 0usize..2000000 {
        tx.send(n).unwrap();
        sum += rx.recv().unwrap();
    }
    println!("{}", sum);
}
""",
    'atomic': """
use std::sync::atomic::{AtomicUsize, Ordering};
fn main() {
    let m = AtomicUsize::new(0);
    for _ in 0..12000000 { m.fetch_add(1, Ordering::Relaxed); }
    println!("{}", m.load(Ordering::Relaxed));
}
""",
    'spawn': """
use std::thread;
fn main() {
    let mut sum = 0usize;
    for n in 0usize..1000 { sum += thread::spawn(move || n).join().unwrap(); }
    println!("{}", sum);
}
""",
}


def compare(pon, folder, name, rounds):
    src = folder / (name + '.rs')
    src.write_text(CASES[name])
    ext = '.exe' if os.name == 'nt' else ''
    rust, actual = (folder / (stem + ext) for stem in ['reference', 'actual'])
    subprocess.run(['rustc', '--edition', '2024', '-O', src, '-o', rust], check=True)
    subprocess.run([pon, 'build', '--release', '--no-daemon', src, '-o', actual], check=True)
    times = {rust: [], actual: []}
    expected = subprocess.check_output([rust], timeout=60)
    for run in range(rounds):
        for exe in ((rust, actual) if run % 2 == 0 else (actual, rust)):
            start = time.perf_counter()
            result = subprocess.check_output([exe], timeout=60)
            times[exe].append(time.perf_counter() - start)
            if result != expected:
                raise RuntimeError(f'{name} {exe} gave {result!r}, expected {expected!r}')
    a, b = median(times[rust]), median(times[actual])
    print(f'{name:8} rustc {a*1000:8.2f} ms   pon {b*1000:8.2f} ms   ratio {b/a:.3f}', flush=True)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp:
        for case in CASES:
            compare(sys.argv[1], Path(tmp), case, int(sys.argv[2]) if len(sys.argv) > 2 else 10)
