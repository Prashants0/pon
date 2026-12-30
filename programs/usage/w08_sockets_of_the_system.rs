// Sockets on this computer: what they say of themselves, options, and what goes wrong.
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

const WINDOWS: bool = std::path::MAIN_SEPARATOR == '\\';
fn kind<T>(r: io::Result<T>) -> Option<ErrorKind> { r.err().map(|e| e.kind()) }
fn waits(k: Option<ErrorKind>) -> bool { matches!(k, Some(ErrorKind::WouldBlock | ErrorKind::TimedOut)) }

fn main() -> io::Result<()> {
    let l = TcpListener::bind("127.0.0.1:0")?;
    let addr = l.local_addr()?;
    println!("{}", format!("{l:?}").split(": ").count());
    println!("{}", format!("{l:?}").contains(if WINDOWS { "socket: " } else { "fd: " }));
    l.set_nonblocking(true)?;
    println!("{:?}", kind(l.accept()));
    l.set_nonblocking(false)?;
    println!("{:?}", TcpListener::bind(addr).map_err(|e| (e.kind(), e.raw_os_error(), e.to_string())).err());

    let mut a = TcpStream::connect(addr)?;
    let (mut b, from) = l.accept()?;
    println!("{} {}", from == a.local_addr()?, a.peer_addr()? == addr);
    a.write_all(b"hello")?;
    let mut buf = [0; 16];
    println!("{} {}", b.peek(&mut buf)?, b.read(&mut buf)?);
    a.set_nodelay(true)?;
    a.set_ttl(77)?;
    println!("{} {} {:?}", a.nodelay()?, a.ttl()?, a.take_error()?);
    for d in [None, Some(Duration::from_millis(250)), Some(Duration::from_secs(3)), Some(Duration::ZERO)] {
        println!("{:?} {:?} {:?}", a.set_read_timeout(d).map_err(|e| e.to_string()), a.read_timeout()?, a.write_timeout()?);
    }
    a.set_read_timeout(Some(Duration::from_millis(60)))?;
    let start = Instant::now();
    println!("{} {}", waits(kind(a.read(&mut buf))), start.elapsed() > Duration::from_millis(40));
    let mut twin = a.try_clone()?;
    twin.write_all(b"twin")?;
    println!("{:?}", b.read(&mut buf).map(|n| buf[..n].to_vec()));
    drop(twin);
    a.write_all(b"last")?;
    a.shutdown(Shutdown::Write)?;
    println!("{:?}", kind(a.write(b"x")));
    let mut s = String::new();
    b.read_to_string(&mut s)?;
    println!("{s:?}");
    a.set_read_timeout(None)?;
    b.write_all(&vec![7; 300_000][..100_000])?;
    drop(b);
    let mut all = vec![];
    println!("{} {}", a.read_to_end(&mut all)?, all.iter().all(|&b| b == 7));
    drop((a, l));

    println!("{:?}", kind(TcpStream::connect(addr)));
    println!("{:?}", kind(TcpStream::connect_timeout(&addr, Duration::from_secs(9))));
    println!("{:?}", TcpStream::connect_timeout(&addr, Duration::ZERO).is_err());
    println!("{:?}", TcpStream::connect(&[][..]).map_err(|e| e.to_string()).err());
    println!("{:?}", "localhost:80".to_socket_addrs()?.any(|a| a.ip().is_loopback()));
    println!("{}", ("no such host.invalid", 1).to_socket_addrs().is_err());
    println!("{:?}", "127.0.0.1".to_socket_addrs().map(|_| ()).map_err(|e| e.to_string()));
    println!("{:?}", "a:b".to_socket_addrs().map(|_| ()).map_err(|e| e.to_string()));

    let u = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    let v = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    println!("{}", u.send_to(b"0123456789", v.local_addr()?)?);
    println!("{:?}", v.peek_from(&mut buf).map(|(n, a)| (n, a.ip())));
    let mut small = [0; 4];
    println!("{:?} {small:?}", v.recv_from(&mut small).map(|r| r.0).map_err(|e| (e.kind(), e.raw_os_error())));
    v.set_nonblocking(true)?;
    println!("{:?}", kind(v.recv(&mut buf)));
    println!("{:?}", v.send(b"x").is_err());
    v.connect(u.local_addr()?)?;
    println!("{:?} {:?}", v.send(b"ab")?, u.recv(&mut buf)?);
    println!("{}", v.peer_addr()? == u.local_addr()?);
    println!("{:?} {:?}", u.broadcast()?, u.set_broadcast(true).and_then(|_| u.broadcast())?);
    println!("{:?} {:?}", u.multicast_loop_v4()?, u.set_multicast_loop_v4(false).and_then(|_| u.multicast_loop_v4())?);
    println!("{:?} {:?}", u.multicast_ttl_v4()?, u.set_multicast_ttl_v4(5).and_then(|_| u.multicast_ttl_v4())?);
    println!("{:?}", kind(u.join_multicast_v4(&Ipv4Addr::LOCALHOST, &Ipv4Addr::UNSPECIFIED)).is_some());
    if let Ok(w) = UdpSocket::bind((Ipv6Addr::LOCALHOST, 0)) {
        println!("{:?} {:?}", w.multicast_loop_v6()?, w.local_addr()?.is_ipv6());
        println!("{:?}", w.send_to(b"six", w.local_addr()?)?);
        println!("{:?}", w.recv_from(&mut buf).map(|(n, a)| (n, a.ip())));
    }
    let any: SocketAddr = "0.0.0.0:0".parse().unwrap();
    println!("{}", UdpSocket::bind(any)?.local_addr()?.port() > 0);
    Ok(())
}
