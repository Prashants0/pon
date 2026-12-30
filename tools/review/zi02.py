"""zi02.py PON. pon-stable-read 31a91207e, seen on Linux x64, Linux ARM64, macOS and Windows. A program that grows by whole lines `// more` all the
time is right at every moment. Expected: "5" 60 times (ea3ae9f42 does that). Got: some runs say
error[expected-item]: .. found `/`.
Cause: crates/pon/src/files.rs `read_bytes` takes size + 1 bytes to notice growth. After the last retry `retry` returns them all: the file as it was,
and the first byte of the next line. `bytes.truncate(before.size)` for a longer text would give what the file really was (not when `before.size` is 0: files of /proc say 0)."""
import collections, os, subprocess, sys, tempfile
pon = os.path.abspath(sys.argv[1]); f = tempfile.mkdtemp() + '/grow.rs'; c = collections.Counter()
open(f, 'w').write('fn main() { println!("5"); }\n')
w = subprocess.Popen([sys.executable, '-c', f'import os\nh = os.open({f!r}, os.O_WRONLY | os.O_APPEND)\nfor _ in range(3000000): os.write(h, b"// more\\n")'])
for i in range(60):
    p = subprocess.run([pon, 'run', f, *(['--no-daemon'] if i % 2 else [])], capture_output=True, text=True); c[(p.stdout.strip() or p.stderr.strip().split('\n')[0])[:90]] += 1
w.kill(); print(dict(c)); sys.exit(len(c) != 1)
