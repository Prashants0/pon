# rustc dressed up as tovi, to test the testers. V picks a deliberate fault.
cmd=$1; [ $# -gt 0 ] && shift
[ "$cmd" = stop ] && exit 0
out=; file=; json=; daemon=1
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out=$2; shift;;
    --json) json=--error-format=json;;
    --no-daemon) daemon=;;
    --*) ;;
    *) file=$1;;
  esac
  shift
done
d=$(mktemp -d "$W/fake.XXXXXX"); trap 'rm -rf "$d"' EXIT
src=$file; flags=
case $V in
  wrap) sed 's/wrapping_sub/wrapping_add/' "$file" > $d/s.rs; src=$d/s.rs;;
  # Changes through a reference are lost, a rounding method is mixed up, the last element is missed.
  byref) sed '/fn /!s/&mut \([a-zA-Z0-9_]*\)\([,)]\)/\&mut { \1 }\2/g' "$file" > $d/s.rs; try=1;;
  floor) sed 's/\.floor()/.trunc()/g' "$file" > $d/s.rs; src=$d/s.rs;;
  last) sed 's/\(for .*\)\.\.=/\1../' "$file" > $d/s.rs; src=$d/s.rs;;
  # Moves are not checked.
  nomove) sed 's/^struct Mv/#[derive(Clone, Copy)] struct Mv/' "$file" > $d/s.rs; src=$d/s.rs;;
  # Memory: a block nobody frees, one with two owners, text that is freed too early, one byte
  # written behind the end, one read of a freed block that changes nothing in a normal run.
  leak) sed 's/String::from(/leaky(/g' "$file" > $d/s.rs; echo 'fn leaky(s: &str) -> String { std::mem::forget(vec![1u8]); s.into() }' >> $d/s.rs; try=1;;
  twice) sed 's/\([a-z_][A-Za-z0-9_.]*\)\.clone()/unsafe { std::ptr::read(\&\1) }/g' "$file" > $d/s.rs; try=1;;
  stale) sed 's/\.to_owned()/.stale()/g' "$file" > $d/s.rs; try=1
    echo 'trait Stale { fn stale(&self) -> String; } impl Stale for str { fn stale(&self) -> String { let t = String::from(self); unsafe { std::ptr::read(&t) } } }' >> $d/s.rs;;
  beyond) sed 's/String::from(/beyond(/g' "$file" > $d/s.rs; try=1
    echo 'fn beyond(s: &str) -> String { let mut t = Vec::with_capacity(s.len()); t.extend_from_slice(s.as_bytes()); if t.len() == 5 { unsafe { *t.as_mut_ptr().add(5) = 0 } } String::from_utf8(t).unwrap() }' >> $d/s.rs;;
  reuse) sed 's/String::from(/reuse(/g' "$file" > $d/s.rs; try=1
    echo 'fn reuse(s: &str) -> String { let t = vec![7u8; 4096]; let p = t.as_ptr(); drop(t); if unsafe { p.add(4000).read_volatile() } == 0xDD { println!("reused") } s.into() }' >> $d/s.rs;;
  # Positive numbers lose their sign, positions in text count characters.
  format) sed 's/{\([a-z0-9_]*\):+/{\1:/g' "$file" > $d/s.rs; src=$d/s.rs;;
  indices) sed 's/\.char_indices()/.chars().enumerate()/' "$file" > $d/s.rs; src=$d/s.rs;;
  # The guard of an arm is forgotten, a range in a pattern loses its last value.
  guard) sed 's/ if .* => / => /' "$file" > $d/s.rs; try=1;;
  bound) sed '/=>/s/\.\.=/../' "$file" > $d/s.rs; try=1;;
  edge) sed 's/>= /> /' "$file" > $d/s.rs; src=$d/s.rs;;
  nocheck) flags=-Coverflow-checks=off;;
  buildonly) [ $cmd = build ] && flags=-Coverflow-checks=off;;
  refuse) grep -q 0b "$file" && { echo "error: number" >&2; exit 1; };;
  crash) grep -q 'loop {' "$file" && kill -SEGV $$;;
  internal) grep -q 'loop {' "$file" && exit 2;;
  acceptall) [ $cmd = check ] && exit 0;;
  lenient) [ $cmd = check ] && sed 's/let \([a-z_]\)/let mut \1/; s/mut mut/mut/; s/mut ref/ref/' "$file" > $d/s.rs && src=$d/s.rs;;
  # A cache that only looks at the path and the size of the file.
  size) key=$cmd$json$(echo "$file" $(wc -c < "$file") | cksum | cut -d' ' -f1);;
  # A change to a struct is not noticed.
  decl) key=$cmd$json$(basename "$file")$(sed '/^\(pub \)*struct/,/}/d' "$file" | cksum | cut -d' ' -f1);;
  # Nor one to an enum.
  forms) key=$cmd$json$(basename "$file")$(sed '/^\(pub \)*enum.*}$/d;/^\(pub \)*enum/,/^}/d' "$file" | cksum | cut -d' ' -f1);;
  # Nor one to the lifetimes of a signature.
  lives) key=$cmd$json$(basename "$file")$(sed "s/<'[^>]*>//;s/'[ab] //g" "$file" | cksum | cut -d' ' -f1);;
  position) key=$cmd$json$(basename "$file")$(tr -d '\n' < "$file" | cksum | cut -d' ' -f1);;
esac
if [ -n "$key" ] && [ -n "$daemon" ]; then
  if [ -f "$W/$key.c" ]; then cat "$W/$key.o"; cat "$W/$key.e" >&2; exit $(cat "$W/$key.c"); fi
  "$0" $cmd "$file" ${json:+--json} --no-daemon > "$W/$key.o" 2> "$W/$key.e"; c=$?
  echo $c > "$W/$key.c"; cat "$W/$key.o"; cat "$W/$key.e" >&2; exit $c
fi
# Some of these faults do not fit everywhere.
if [ -n "$try" ] && "$R" --edition=2024 --crate-name p -Awarnings --emit=metadata -o $d/m $d/s.rs 2> /dev/null; then src=$d/s.rs; fi
rust() { "$R" --edition=2024 --crate-name p -Awarnings -Aarithmetic_overflow -Aunconditional_panic -Cdebuginfo=0 $flags $json "$@"; }
case $cmd in
  check) rust --emit=metadata -o $d/m "$src" || exit 1;;
  build) rust -o "$out" "$src" || exit 1;;
  # A panic names its thread with a number that is never the same twice.
  run) rust -o $d/b "$src" || exit 1; $d/b 2> $d/e; c=$?; [ $V = message ] && sed -i '' 's/attempt to/tried to/' $d/e
    sed "s/^thread 'main' ([0-9]*)/thread 'main'/" $d/e >&2; exit $c;;
  test) rust --test -o $d/b "$src" || exit 1; $d/b > /dev/null || exit 1;;
  *) exit 2;;
esac
