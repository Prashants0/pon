use std::io::{Read, Write};
use std::net::{Ipv6Addr, Shutdown, TcpListener, TcpStream, UdpSocket};
use std::time::Duration;

fn main() {
    let listener = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    assert!(addr.is_ipv6() && addr.ip().is_loopback() && addr.port() != 0);
    let mut client = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).unwrap();
    let (mut server, peer) = listener.accept().unwrap();
    assert_eq!(peer, client.local_addr().unwrap());
    assert_eq!(client.peer_addr().unwrap(), addr);
    client.write_all(b"tcp6").unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    let mut text = String::new();
    server.read_to_string(&mut text).unwrap();
    println!("{text}");

    let a = UdpSocket::bind("[::1]:0").unwrap();
    let b = UdpSocket::bind("[::1]:0").unwrap();
    b.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    a.send_to(b"udp6", b.local_addr().unwrap()).unwrap();
    let mut buf = [0; 4];
    let (n, from) = b.recv_from(&mut buf).unwrap();
    assert_eq!(from, a.local_addr().unwrap());
    println!("{}", std::str::from_utf8(&buf[..n]).unwrap());
    b.connect(from).unwrap();
    b.send(b"pong").unwrap();
    a.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let n = a.recv(&mut buf).unwrap();
    println!("{}", std::str::from_utf8(&buf[..n]).unwrap());
}
