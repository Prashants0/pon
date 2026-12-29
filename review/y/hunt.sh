P=$1; s=$2
for f in none 0 1 2; do
  echo "== force $f"; if [ $f = none ]; then unset PON_RACHECK; else export PON_RACHECK=$f; fi
  target/release/pon_fuzz fuzz --release --pon $P --seed $s --cases 1 --jobs 1 --verbose --shrink 200 --work /tmp/w$f
done
for f in /tmp/w*/failures/*small*; do echo "== $f"; cat $f; done
f=$(ls /tmp/w2/failures/*small.pon | head -1); [ -n "$f" ] || exit 0
cp $f /tmp/s.rs; rustc -O --edition 2024 -Awarnings /tmp/s.rs -o /tmp/r; rustc --edition 2024 -Awarnings /tmp/s.rs -o /tmp/rd; echo rustc; /tmp/r | tail -5; /tmp/rd | tail -5
for f in 0 1 2; do PON_RACHECK=$f $P build --no-daemon --release /tmp/s.rs -o /tmp/p$f; echo "force $f"; /tmp/p$f | tail -5; objdump -d /tmp/p$f >/tmp/d$f; wc -l /tmp/d$f; done
wc -l /tmp/s.rs; [ $(wc -l </tmp/d2) -lt 2500 ] && cat /tmp/d2
