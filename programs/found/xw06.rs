// WRONG TEXT (weight: low). Commit f06cc44c6.
// The error for an address of another kind is "invalid argument" in Rust (`socket_addr_from_c`). It is reachable:
// `recv_from` into an empty buffer comes back at once on Darwin, without an address, when nothing is there.
// rustc, both modes: Error { kind: InvalidInput, message: "invalid argument" }
// Tovi, both modes:   Error { kind: InvalidInput, message: "invalid socket address" }
// (Rust reads storage there that was never written, so its result is not promised; the text is the same in all my runs.)
// PLACE: crates/tovi_front/src/sys_darwin_net.tovi, `sys_unpack_addr`, first and last line. REPAIR: "invalid argument".
use std::net::UdpSocket;
fn main() {
    let u = UdpSocket::bind("127.0.0.1:0").unwrap();
    println!("{:?}", u.recv_from(&mut []).map(|x| x.0));
}
