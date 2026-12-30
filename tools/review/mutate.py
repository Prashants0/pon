"""mutate.py NAME: a deliberately broken compiler, to see whether the generators notice"""
import sys
P = {'split': ('crates/pon_opt/src/sums.rs', '&& e == new { dom.idom[to] = new }', '{ let _ = e; dom.idom[to] = new }'),
     'of': ('crates/pon_opt/src/sums.rs', 'shape.extend([1, of, block,', 'shape.extend([1, block,'),
     'half': ('crates/pon_emit/src/ra.rs', '{ extra_lost |= R::CALLEE[1]; }', '{ }'),
     'before': ('crates/pon_opt/src/sums.rs', 'if ways.len() == all { return x }', 'if ways.len() == all || ways.len() > 1 { return x }')}
f, a, b = P[sys.argv[1]]; t = open(f).read(); assert t.count(a) == 1, (sys.argv[1], t.count(a)); open(f, 'w').write(t.replace(a, b))
