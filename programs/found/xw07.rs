// WRONG RESULT (weight: low). Commit f06cc44c6.
// A buffer of more than i32::MAX bytes: Rust 1.100.1 gives the length to recv/recvfrom as it is, and Darwin answers EINVAL.
// Tovi cuts it to i32::MAX and reads.
// rustc, both modes: Err(Os { code: 22, kind: InvalidInput, message: "Invalid argument" }) twice
// Tovi, both modes:   Ok(3), Ok(3)
// PLACE: crates/tovi_front/src/sys_darwin_net.tovi, `sys_net_recv` and `sys_net_recv_from`: `.min(i32::MAX as usize)`.
// REPAIR: `buf.len()`. (`sys_net_send` is right to cut for TcpStream; Rust gives EMSGSIZE for UdpSocket, and so does the kernel here.)
use std::io::{Read, Write};
use std::net::*;
fn main() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let mut s = l.accept().unwrap().0;
    c.write_all(b"abc").unwrap();
    let mut b = vec![0u8; 2_200_000_000];
    println!("{:?}", s.peek(&mut b));
    println!("{:?}", s.read(&mut b));
}
