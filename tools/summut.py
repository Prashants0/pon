import sys
def r(p,a,b):
    s=open(p).read(); assert s.count(a)==1,a; open(p,'w').write(s.replace(a,b))
R,U='crates/pon_emit/src/ra.rs','crates/pon_opt/src/sums.rs'
match sys.argv[1]:
    case 'wide': r(R,'let half = !R::IS_X64 && is.vectors;','let half = false;')
    case 'conflicts': r(R,'let mut mask = self.bundles[b as usize].lost;','let mut mask = 0;')
    case 'split': r(U,'&& e == new { dom','&& (e, 1) != (new, 0) { dom')
    case 'front': r(U,'if ways.len() == all { return x }','if ways.len() != 1 || all == 1 { return x }')
    case 'meet': r(U,'all.retain(|_| good.next().unwrap());','let _ = good.next();')
