struct No;
fn main(){
let _=cfg!(debug_assertions,);
}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Needless refusal. Rust accepts the trailing comma. Tovi reports unsupported.
// Also occurs with an intervening comment. In parse.rs macro_of, recognize
// debug_assertions as a token with an optional trailing comma, not by raw text.
