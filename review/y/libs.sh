PON=$1; python3 review/ll.py $PON
mkdir -p /tmp/b; for n in odd math spawn lz03 ll01; do $PON build --no-daemon review/$n.rs -o /tmp/b/$n; done
for img in centos:7 debian:10 amazonlinux:2 almalinux:8 debian:11 ubuntu:22.04 fedora:latest debian:testing gcr.io/distroless/base; do
  echo "== $img"
  for n in "math 1 2 3 4 5" "spawn 1 2 3 4 5" lz03 ll01; do set -- $n; b=$1; shift; timeout 100 docker run --rm -v /tmp/b:/b --entrypoint /b/$b $img $* >/tmp/o 2>&1; echo "$b code $? $(md5sum </tmp/o) $(tail -n 2 /tmp/o | tr '\n' ' ' | cut -c1-200)"; done
done
