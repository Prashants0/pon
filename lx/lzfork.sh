#!/bin/bash
# lzfork.sh PON: Command::current_dir without posix_spawn: descriptors, errors, children left behind, races, large memory; rustc beside Pon.
PON=$(realpath $1); W=$(mktemp -d /tmp/lzf.XXXX); chmod 755 $W; cp lx/t3/{fork,heap}.rs $W; cd $W; unset XDG_RUNTIME_DIR; mkdir w w/shut w/sub; cp /bin/true w/busy; ln -s loop w/loop; cp /bin/true w/shut/x; chmod 000 w/shut
for f in fork heap; do rustc -O -Awarnings --edition 2024 $f.rs -o $f.r; $PON build --no-daemon $f.rs -o $f.d; $PON build --no-daemon --release $f.rs -o $f.p; done
norm() { sed -E "s/pipe:\[[0-9]+\]/pipe/g; s#$W#/W#g" $1; }
go() { n=$1; p=$2; shift 2; case $n in 0) $p w $W/log ;; 1) $p w $W/log <&- ;; 2) $p w $W/log >&- ;; 3) $p w $W/log 2>&- ;; 4) $p w $W/log <&- >&- ;; 5) $p w $W/log <&- >&- 2>&- ;; 6) $p w $W/log >&- 2>&- ;; esac; }
for n in 0 1 2 3 4 5 6; do for e in "./fork.r" "./fork.d" "./fork.p" "$PON run fork.rs --" "$PON run --no-daemon fork.rs --"; do
  rm -f log; go $n "timeout 100 $e" > term 2>&1 < <(printf 'typed\n%.0s' $(seq 300)); c=$?; norm log > now 2>/dev/null; sort term | uniq -c > tnow
  if [ "$e" = ./fork.r ]; then cp now first; cp tnow tfirst; cf=$c; echo "== closed $n: rustc -> $c, $(wc -l < now) lines, $(tail -1 now)"; [ $n = 0 ] && tail -76 now; else
  if [ $c = $cf ] && cmp -s now first; then echo "   same as rustc: $e"; else echo "   DIFFERENT -> $c: $e: $(diff first now | grep -c '^<') lines"; diff first now | head -${LINES_SHOWN:-14} | cut -c1-420; fi; cmp -s tnow tfirst || { echo "   terminal differs"; diff tfirst tnow | head -6 | cut -c1-200; }; fi
done; done
free -m | head -2; for mb in 16 1024 6000; do for e in r p; do echo "--- $e"; timeout 120 ./heap.$e $mb | head -2; done; done
$PON stop
