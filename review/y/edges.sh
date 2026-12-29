P=$1
for n in deep huge align; do
  rustc -O --edition 2024 -Awarnings review/y/$n.rs -o /tmp/$n.rustc
  for m in d r; do [ $m = r ] && x=--release || x=; $P build --no-daemon $x review/y/$n.rs -o /tmp/$n.$m; done
  for a in "" 1 "1 2" "1 2 3"; do for m in rustc r d; do b=/tmp/$n.$m
    timeout 60 $b $a >/tmp/o 2>/tmp/e; echo "$n [$a] $m code $? $(md5sum </tmp/o) $(tail -c 100 /tmp/o | tr '\n' ' ') $(head -c 150 /tmp/e | tr '\n' ' ')"; done; [ $n = deep ] || break; done
done
