#!/bin/bash
# lysh.sh PON: starting programs, each case on one line, rustc beside Pon.
PON=$(realpath $1); W=$(mktemp -d /tmp/lys.XXXX); chmod 755 $W; cp lx/t2/launch.rs $W; cd $W; mkdir d d/sub d/dir d/a
printf 'echo "sh $# [$0] [$1] [$2] [$3]"; exit 5\n' > d/plain; cp d/plain d/sub/plain; : > d/empty; printf '\n\n' > d/blank; printf '\1\2\3\4garbage\n' > d/garbage; printf 'echo a\0b\n' > d/nul; cp d/plain d/noexec; printf '#!/no/such\n' > d/nointerp; printf '#!/bin/sh\r\necho hi\r\n' > d/crlf; printf '#!/bin/sh\necho "bang $# [$0] [$1]"\n' > d/bang; head -c 100 /bin/true > d/elfcut; ln -s nothing d/dangling
chmod 755 d/[a-c]* d/dir d/[e-m]* d/n[iu]* d/plain d/sub/plain; chmod 644 d/noexec; cp d/noexec d/a/plain; export PATH=$PATH:$W/d
rustc -Awarnings --edition 2024 launch.rs -o r; $PON build --no-daemon launch.rs -o p; ./r $W/d > r.txt 2>&1; ./p $W/d > p.txt 2>&1
python3 - r.txt p.txt $W <<'P'
import re,sys
def read(f):
    d={}; key=None
    for l in open(f,errors='backslashreplace').read().replace(sys.argv[3],'/W').split('\n'):
        m=re.match(r'^((?:\S+|"\w*") (?:abs|rel|bare|clear|empty PATH|bad cwd)[A-Za-z ]*): (.*)',l)
        if m: key=m[1]; d[key]=[m[2]]
        elif key: d[key].append(l)
    return d
a,b=read(sys.argv[1]),read(sys.argv[2]); same=0; from collections import defaultdict; g=defaultdict(list)
for k in a:
    if a[k]==b.get(k): same+=1
    else: g[(a[k][0][:90],b.get(k,['-'])[0][:90])].append(k)
print(same,'same of',len(a))
for (x,y),ks in g.items(): print('RUSTC',x,'\nPON  ',y,'\n     ',', '.join(ks))
P
