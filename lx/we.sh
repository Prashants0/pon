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
 hand) for f in lx/u/*.rs lx/o/*.rs; do n=$(basename $f .rs); rustc -Awarnings --edition 2024 $f -o $W/r 2> $W/re; a=$?; [ $a = 0 ] && r="$(timeout 10 $W/r 2>&1)" || r="REFUSED $(grep -m1 ^error $W/re)"
   for m in "" --release; do timeout 60 $N build --no-daemon $m $f -o $W/p > $W/pe 2>&1; if [ $? = 0 ]; then q="$(timeout 10 $W/p 2>&1)"; else q="REFUSED $(grep -m1 ^error $W/pe)"; fi; case "$r$q" in REFUSED*REFUSED*) echo "both refuse $n | $r | $q" ;; *) if [ "$r" = "$q" ]; then echo "same $n $m"; else echo "DIFFERENT $n $m"; echo "   rustc $r"; echo "   pon   $q"; fi ;; esac; done; done ;;
 cost) python3 lx/cost.py $N $B ;;
esac
