#!/bin/bash
# cross.sh PON: checksums of files built for both systems; the same list must come out on both. Run it at the root of the sources.
PON=$1; D=$(mktemp -d); H=$(command -v sha256sum || echo "shasum -a 256"); set -- programs/ordinary/*.rs programs/usage/*.rs programs/large/*.rs; n=0
for f in "$@"; do n=$((n + 1)); [ $((n % ${EVERY:-6})) = 0 ] || continue
for t in aarch64-unknown-linux-gnu aarch64-apple-darwin; do for r in "" --release; do rm -f $D/x; $PON build --no-daemon $r --target $t $f -o $D/x > $D/o 2>&1; c=$?; echo "sum $t $r $f $c $([ -f $D/x ] && $H < $D/x | cut -c1-16 || head -1 $D/o | cut -c1-100)"; done; done; done
