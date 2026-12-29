#!/bin/bash
# we.sh WHAT: the changed handling of arrays taken apart, beside rustc and beside the version before (lx/boxes.patch taken back).
set -u; W=$(mktemp -d /tmp/we.XXXX); cp target/release/pon $W/new; export S=$PWD/lx LIMIT=$PWD/lx/limit TMPDIR=$W; chmod +x lx/limit; unset XDG_RUNTIME_DIR
git apply -R lx/boxes.patch && cargo build --release -p pon 2>&1 | tail -1; cp target/release/pon $W/base; N=$W/new; B=$W/base
many() { for i in $(seq $2 $3); do echo "$i"; done | xargs -P 4 -I{} timeout 280 python3 lx/$1.py {} $4 $N ${5:-} ; }
case $1 in
 flow) many flow $2 $3 250 $B ;;
 dense) many dense $2 $3 250 $B ;;
 drop) export BASE=$B; many dropgen $2 $3 150 ;;
 none) many none $2 $3 250 ;;
 hand) for f in lx/u/*.rs lx/o/*.rs lx/p/*.rs; do n=$(basename $f .rs); rustc -Awarnings --edition 2024 $f -o $W/r 2> $W/re; a=$?; [ $a = 0 ] && r="$(timeout 10 $W/r 2>&1)" || r="REFUSED $(grep -m1 ^error $W/re)"
   for m in "" --release; do timeout 60 $N build --no-daemon $m $f -o $W/p > $W/pe 2>&1; if [ $? = 0 ]; then q="$(timeout 10 $W/p 2>&1)"; else q="REFUSED $(grep -m1 ^error $W/pe)"; fi; case "$r$q" in REFUSED*REFUSED*) echo "both refuse $n | $r | $q" ;; *) if [ "$r" = "$q" ]; then echo "same $n $m"; else echo "DIFFERENT $n $m"; echo "   rustc $r"; echo "   pon   $q"; fi ;; esac; done; done ;;
 two) for f in lx/o/we0*.rs lx/o/le.rs; do rustc -Awarnings --edition 2024 $f -o $W/r 2> $W/re && $W/r > $W/1 2>/dev/null || grep '^error' $W/re > $W/1; for q in $N $B; do for m in "" --release; do $q build --no-daemon $m $f -o $W/p > $W/pe 2>&1 && $W/p > $W/2 2>/dev/null || grep -m2 '^error' $W/pe > $W/2; echo "== $(basename $f) $(basename $q) $m: $(cmp -s $W/1 $W/2 && echo same || echo different)"; [ -z "$m" ] && diff $W/1 $W/2; done; done; done
   for i in 1 2 3; do for q in $N $B; do echo "$(basename $q) $(perf stat -e instructions:u $q check --no-daemon lx/big/many.pon 2>&1 | grep -E 'instructions|elapsed|user' | tr -s ' ' | tr '\n' ';')"; /usr/bin/time -f '%U s %M KB' $q check --no-daemon lx/big/many.pon; done; done ;;
 cost) python3 lx/cost.py $N $B ;;
 cost2) python3 lx/cost2.py $N $B ;;
 flow2) many flow2 $2 $3 250 $B ;;
 none2) many none2 $2 $3 250 ;;
 x) for f in lx/x/x0*.rs; do rustc -Awarnings --edition 2024 $f -o $W/r && $W/r > $W/1; for q in $N $B; do for m in "" --release; do $q build --no-daemon $m $f -o $W/p > $W/pe 2>&1 && $W/p > $W/2 || head -3 $W/pe > $W/2; echo "== $(basename $f) $(basename $q) $m: $(cmp -s $W/1 $W/2 && echo same || echo different)"; [ -z "$m" ] && diff $W/1 $W/2; done; done; done
   for n in 22 24 26 28 30; do for q in $N $B; do echo "deep $n $(basename $q)"; timeout 300 /usr/bin/time -f '%U s %M KB' $q check --no-daemon lx/x/deep$n.rs 2>&1 | tail -2; done; done ;;
 panic) many panic $2 $3 80 x ;;
esac
