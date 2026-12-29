#!/bin/bash
# lyfix.sh PON: which systems can start a built file, and is the read-only .dynamic the reason?
PON=$(realpath $1); W=$(mktemp -d /tmp/lyf.XXXX); chmod 755 $W; cd $W
echo 'fn main() { println!("hello"); }' > hello.rs
echo 'fn main() { let x = std::env::args().count() as f64; println!("{} {}", x.exp(), x.hypot(2.0)); println!("{:?}", std::fs::metadata("/etc").map(|m| m.is_dir())); }' > math.rs
echo 'fn main() { let x = std::env::args().count() as f32; println!("{} {}", x.exp(), x.powf(2.5)); }' > m32.rs
echo 'fn main() { println!("{:?}", std::process::Command::new("pwd").current_dir("/etc").output().map(|o| o.stdout.len())); }' > cwd.rs
for p in hello math m32 cwd; do $PON build --no-daemon $p.rs -o $p; python3 - $p <<'P'
import struct,sys
b=bytearray(open(sys.argv[1],'rb').read()); n=0
for i in range(8):
    o=64+56*i; k,f=struct.unpack_from('<II',b,o)
    if k==2: struct.pack_into('<I',b,o+4,6)
    if k==1:
        n+=1
        if n==3: struct.pack_into('<I',b,o+4,6)
open(sys.argv[1]+'.rw','wb').write(b)
P
chmod 755 $p.rw; done
for i in amazonlinux:2 almalinux:8 ubuntu:20.04 debian:11 amazonlinux:2023 almalinux:9 opensuse/leap:15.5 ubuntu:22.04 debian:12 fedora:latest; do echo "--- $i"; timeout 100 docker run --rm -v $W:/box -w /box $i sh -c '(ldd --version 2>&1 | head -1); for p in hello math m32 cwd; do ./$p > /tmp/o 2>&1; echo "$p -> $? $(head -2 /tmp/o | tr "\n" "|")"; ./$p.rw > /tmp/o 2>&1; echo "   with .dynamic writable -> $? $(head -2 /tmp/o | tr "\n" "|")"; done' 2>/dev/null | grep -v '^Status\|^Digest'; done
docker run --rm -v $W:/box -w /box ubuntu:20.04 sh -c 'apt-get update > /dev/null 2>&1; apt-get install -y gdb > /dev/null 2>&1; gdb -batch -ex run -ex bt -ex "x/i \$pc" -ex "info registers x0 x1 x2 x3" ./hello 2>&1 | tail -12'
