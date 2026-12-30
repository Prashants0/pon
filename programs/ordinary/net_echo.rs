use std::env;
use std::io::{Read, Write};
use std::net::{
    IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket,
};
use std::process::Command;
use std::time::Duration;

fn run_child_echo(addr_str: &str) {
    let mut stream = TcpStream::connect(addr_str).unwrap();
    stream.set_nodelay(true).unwrap();
    assert!(stream.nodelay().unwrap());
    stream.write_all(b"ping from child").unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    println!("child_got={reply}");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() == 3 && args[1] == "--child-echo" {
        run_child_echo(&args[2]);
        return;
    }

    // 1. Address parsing, formatting, and conversions
    let lo4: Ipv4Addr = "127.0.0.1".parse().unwrap();
    let lo6: Ipv6Addr = "::1".parse().unwrap();
    let sa4: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let sa6: SocketAddr = "[::1]:0".parse().unwrap();
    println!(
        "addrs: {} {} {} {} {} {}",
        lo4,
        lo6,
        sa4,
        sa6,
        IpAddr::V6(lo4.to_ipv6_mapped()),
        "bad".parse::<IpAddr>().unwrap_err()
    );

    // 2. Single-process TCP connect-before-accept over 127.0.0.1:0
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let bound = listener.local_addr().unwrap();
    println!("v4_bound_ok={} port_nonzero={}", bound.ip() == IpAddr::V4(lo4), bound.port() != 0);
    println!("listener_ttl_ok={} take_err={:?}", listener.ttl().unwrap() > 0, listener.take_error().unwrap());

    let mut client = TcpStream::connect_timeout(&bound, Duration::from_secs(2)).unwrap();
    // A zero timeout can still queue a connection. Keep it out of incoming().
    let separate = TcpListener::bind("127.0.0.1:0").unwrap();
    let other = separate.local_addr().unwrap();
    println!(
        "zero_ct_err={:?}",
        TcpStream::connect_timeout(&other, Duration::ZERO).unwrap_err().kind()
    );
    drop(separate);
    let (mut server, peer) = listener.accept().unwrap();
    println!(
        "tcp_addrs_match={} {}",
        client.peer_addr().unwrap() == bound,
        client.local_addr().unwrap() == peer
    );

    // Timeouts & nodelay & Read/Write via &TcpStream and try_clone
    println!(
        "init_opts: nodelay={} rto={:?} wto={:?}",
        client.nodelay().unwrap(),
        client.read_timeout().unwrap(),
        client.write_timeout().unwrap(),
    );
    println!(
        "zero_rto={:?}",
        client.set_read_timeout(Some(Duration::ZERO)).unwrap_err().kind()
    );
    client.set_read_timeout(Some(Duration::from_nanos(1))).unwrap();
    println!("tiny_rto={:?}", client.read_timeout().unwrap());
    client.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
    client.set_write_timeout(Some(Duration::from_millis(500))).unwrap();
    client.set_nodelay(true).unwrap();
    println!(
        "set_opts: nodelay={} rto={:?} wto={:?}",
        client.nodelay().unwrap(),
        client.read_timeout().unwrap(),
        client.write_timeout().unwrap(),
    );

    // Write via &TcpStream (immutable ref!) and peek + read on server
    let client_ref: &TcpStream = &client;
    (&*client_ref).write_all(b"hello tcp").unwrap();
    let mut peek_buf = [0u8; 5];
    let pn = server.peek(&mut peek_buf).unwrap();
    let mut read_buf = [0u8; 9];
    server.read_exact(&mut read_buf).unwrap();
    println!("peek={} read={}", std::str::from_utf8(&peek_buf[..pn]).unwrap(), std::str::from_utf8(&read_buf).unwrap());

    // Clone stream and send reply through clone, then shutdown Write -> EOF
    let mut server_clone = server.try_clone().unwrap();
    server_clone.write_all(b"reply ok").unwrap();
    server_clone.shutdown(Shutdown::Write).unwrap();
    drop(server_clone);
    drop(server);
    let mut got = String::new();
    client.read_to_string(&mut got).unwrap();
    println!("client_read={got}");

    // 3. Multi-process TCP echo with incoming() + Command child
    let exe = env::current_exe().unwrap();
    let mut child = Command::new(exe)
        .arg("--child-echo")
        .arg(bound.to_string())
        .spawn()
        .unwrap();
    let mut incoming = listener.incoming();
    let mut accepted = incoming.next().unwrap().unwrap();
    let mut req = String::new();
    accepted.read_to_string(&mut req).unwrap();
    let resp = format!("echo:{req}");
    accepted.write_all(resp.as_bytes()).unwrap();
    accepted.shutdown(Shutdown::Write).unwrap();
    drop(accepted);
    let status = child.wait().unwrap();
    println!("child_ok={} req={req}", status.success());

    // Nonblocking listener accept returns WouldBlock when no client is queued
    let listener_clone = listener.try_clone().unwrap();
    listener_clone.set_nonblocking(true).unwrap();
    println!("nb_accept={:?}", listener_clone.accept().unwrap_err().kind());

    // 4. UDP over 127.0.0.1:0 (unconnected send_to/peek_from/recv_from + connected send/recv)
    let u1 = UdpSocket::bind("127.0.0.1:0").unwrap();
    let u2 = UdpSocket::bind("127.0.0.1:0").unwrap();
    println!("ttl_overflow={:?}", u1.set_multicast_ttl_v4(256).unwrap_err());
    u1.set_ttl(37).unwrap();
    assert_eq!(u1.ttl().unwrap(), 37);
    let a1 = u1.local_addr().unwrap();
    let a2 = u2.local_addr().unwrap();
    println!("udp_unconn_peer={:?} bc={}", u1.peer_addr().unwrap_err().kind(), u1.broadcast().unwrap());
    u1.send_to(b"udp-one", a2).unwrap();
    let mut up = [0u8; 16];
    let (pn, from1) = u2.peek_from(&mut up).unwrap();
    let mut ur = [0u8; 16];
    let (rn, from2) = u2.recv_from(&mut ur).unwrap();
    println!(
        "udp_dgram: peek={} recv={} from_ok={}",
        std::str::from_utf8(&up[..pn]).unwrap(),
        std::str::from_utf8(&ur[..rn]).unwrap(),
        from1 == a1 && from2 == a1,
    );

    u2.connect(a1).unwrap();
    println!("udp_conn_peer={}", u2.peer_addr().unwrap() == a1);
    let u2_clone = u2.try_clone().unwrap();
    u2_clone.send(b"udp-two").unwrap();
    let n2 = u1.recv(&mut ur).unwrap();
    println!("udp_connected={}", std::str::from_utf8(&ur[..n2]).unwrap());
    u1.set_nonblocking(true).unwrap();
    println!("udp_nb={:?}", u1.recv(&mut ur).unwrap_err().kind());
}
