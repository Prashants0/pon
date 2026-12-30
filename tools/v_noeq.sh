sed -i 's/|| to(a) == to(b) \&\& does(a).eq(does(b))/|| to(a) == to(b) \&\& does(a).len() + does(b).len() == 0/' crates/pon_emit/src/table.rs
