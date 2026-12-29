# The five programs that went wrong with force 1, without making them smaller; then what differs.
P=$1; export PON_RACHECK=1
target/release/pon_fuzz fuzz --release --pon $P --seed 8100380 --cases 60 --jobs 4 --shrink 0 --verbose --work /tmp/w | tail -40
ls -la /tmp/w/failures
for f in $(ls /tmp/w/failures/* | head -3); do
  echo "== $f"; wc -l $f; cp $f /tmp/s.rs
  rustc -O --edition 2024 -Awarnings /tmp/s.rs -o /tmp/r 2>/tmp/e && for k in 0 1 2; do PON_RACHECK=$k $P build --no-daemon --release /tmp/s.rs -o /tmp/p$k; for a in 0 1 2 3 4 5 6 7; do /tmp/r $a >/tmp/or 2>/tmp/er; x=$?; /tmp/p$k $a >/tmp/op 2>/tmp/ep; y=$?; cmp -s /tmp/or /tmp/op && [ $x = $y ] || { echo "force $k arg $a codes $x $y"; diff /tmp/or /tmp/op | head -6; }; done; done
done
