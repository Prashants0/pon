// WRONG RESULT (weight: high, blocks merging). Commit f06cc44c6.
// `accept` fails with EINVAL when the peer has reset the connection before it is accepted.
// Any client (a port scan, a health check, SO_LINGER 0) can thereby make a server in Tovi stop
// (`stream?`, `.unwrap()` in `for stream in listener.incoming()`), where the one of rustc goes on.
// rustc, debug and -O:  true / ok, then Err(ConnectionReset) from read / ok
// Tovi, debug and release: true / err Os { code: 22, kind: InvalidInput, message: "Invalid argument" } / ok
// PLACE: crates/tovi_front/src/sys_darwin_net.tovi, `sys_net_accept` calls `sys_net_prep(client)`, which sets
// SO_NOSIGPIPE; Darwin's setsockopt gives EINVAL on a socket whose both directions are shut. Rust's
// `Socket::accept` (std/src/sys/net/connection/socket/unix.rs) sets only close-on-exec.
// REPAIR: only `c___fcntl(fd, 2, 1)` for an accepted socket. It has SO_NOSIGPIPE from the listener
// already (checked in C with getsockopt: 1).
use std::io::Read;
use std::net::*;
use std::process::Command;
use std::time::Duration;
fn main() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = l.local_addr().unwrap();
    let reset = "import socket,struct,sys\ns=socket.create_connection(('127.0.0.1',int(sys.argv[1])))\ns.setsockopt(socket.SOL_SOCKET,0x1080,struct.pack('ii',1,0))\ns.close()";
    let done = Command::new("/usr/bin/python3").args(["-I", "-c", reset, &at.port().to_string()]).status().unwrap();
    println!("{}", done.success());
    std::thread::sleep(Duration::from_millis(100));
    let _good = TcpStream::connect(at).unwrap();
    for _ in 0..2 {
        match l.accept() {
            Ok((mut s, _)) => {
                s.set_nonblocking(true).unwrap();
                println!("ok {:?}", s.read(&mut [0; 4]).map_err(|e| e.kind()));
            }
            Err(e) => println!("err {e:?}"),
        }
    }
}
