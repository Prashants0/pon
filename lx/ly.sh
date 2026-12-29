#!/bin/bash
# ly.sh PON: starting programs, cbrt of constants, names of signals, beside rustc.
PON=$(realpath $1); W=$(mktemp -d /tmp/lyb.XXXX); chmod 755 $W; cp lx/t2/*.rs $W; cd $W; unset XDG_RUNTIME_DIR; mkdir d d/sub d/dir
printf 'echo "sh $# [$0] [$1] [$2] [$3]"; exit 5\n' > d/plain; cp d/plain d/sub/plain; : > d/empty; printf '\n\n' > d/blank; head -c 300 /dev/urandom | tr -d '\n' > d/garbage; printf 'echo a\0b\n' > d/nul; cp d/plain d/noexec; printf '#!/no/such\n' > d/nointerp; printf '#!/bin/sh\r\necho hi\r\n' > d/crlf; printf '#!/bin/sh\necho "bang $# [$0] [$1]"\n' > d/bang; head -c 100 /bin/true > d/elfcut; ln -s nothing d/dangling
chmod 755 d/*; chmod 644 d/noexec; cp /bin/true d/a 2>/dev/null; rm -f d/a; mkdir d/a; cp d/noexec d/a/plain
export PATH=$PATH:$W/d
for f in launch consts names tmp; do rustc -Awarnings --edition 2024 $f.rs -o $f.r || continue; rustc -O -Awarnings --edition 2024 $f.rs -o $f.ro
  $PON build --no-daemon $f.rs -o $f.p; $PON build --no-daemon --release $f.rs -o $f.po
  ./$f.r $W/d > $f.1 2>&1; ./$f.ro $W/d > $f.2 2>&1; ./$f.p $W/d > $f.3 2>&1; ./$f.po $W/d > $f.4 2>&1; $PON run $f.rs -- $W/d > $f.5 2>&1; $PON run --no-daemon $f.rs -- $W/d > $f.6 2>&1
  for i in 2 3 4 5 6; do cmp -s $f.1 $f.$i && echo "== $f way $i the same ($(wc -l < $f.1) lines)" || { echo "== $f way $i DIFFERENT, $(diff $f.1 $f.$i | grep -c '^<') lines"; }; done; diff $f.1 $f.3 | head -150; done
grep -a plain launch.1 | head -20
for v in unset empty dir; do for p in ./tmp.r ./tmp.p ./tmp.po "$PON run tmp.rs"; do echo "TMPDIR $v: $(case $v in unset) env -u TMPDIR $p;; empty) TMPDIR= $p;; dir) TMPDIR=/x/ $p;; esac)"; done; done
$PON stop
