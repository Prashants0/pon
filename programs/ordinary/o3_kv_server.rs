//! A key-value server on a local TCP port, one thread per connection, and clients that talk to it.
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::Duration;

#[derive(Default)]
struct Store {
    data: RwLock<BTreeMap<String, String>>,
    commands: AtomicUsize,
    connections: AtomicUsize,
    stopping: AtomicBool,
}

#[derive(Debug, PartialEq)]
enum Command<'a> {
    Get(&'a str),
    Set(&'a str, &'a str),
    Delete(&'a str),
    Incr(&'a str, i64),
    Keys(&'a str),
    Count,
    Quit,
    Shutdown,
}

fn parse(line: &str) -> Result<Command<'_>, String> {
    let line = line.trim_end_matches(['\r', '\n']);
    let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
    let key = |rest: &'_ str| -> Result<(), String> {
        if rest.is_empty() || rest.contains(' ') { Err(format!("{verb} needs exactly one key")) } else { Ok(()) }
    };
    match verb.to_ascii_uppercase().as_str() {
        "GET" => key(rest).map(|()| Command::Get(rest)),
        "DEL" => key(rest).map(|()| Command::Delete(rest)),
        "SET" => match rest.split_once(' ') {
            Some((k, v)) if !k.is_empty() => Ok(Command::Set(k, v)),
            _ => Err("SET needs a key and a value".to_string()),
        },
        "INCR" => {
            let mut words = rest.split(' ');
            match (words.next(), words.next(), words.next()) {
                (Some(k), None, _) if !k.is_empty() => Ok(Command::Incr(k, 1)),
                (Some(k), Some(by), None) => by.parse().map(|by| Command::Incr(k, by)).map_err(|e| format!("bad amount: {e}")),
                _ => Err("INCR needs a key and maybe an amount".into()),
            }
        }
        "KEYS" => Ok(Command::Keys(rest)),
        "COUNT" if rest.is_empty() => Ok(Command::Count),
        "QUIT" => Ok(Command::Quit),
        "SHUTDOWN" => Ok(Command::Shutdown),
        other => Err(format!("unknown command {other:?}")),
    }
}

impl Store {
    fn execute(&self, command: &Command) -> String {
        self.commands.fetch_add(1, Ordering::Relaxed);
        match *command {
            Command::Get(key) => match self.data.read().unwrap().get(key) {
                Some(value) => format!("OK {value}"),
                None => "NONE".to_string(),
            },
            Command::Set(key, value) => {
                let old = self.data.write().unwrap().insert(key.to_string(), value.to_string());
                if old.is_some() { "OK replaced".into() } else { "OK new".into() }
            }
            Command::Delete(key) => match self.data.write().unwrap().remove(key) {
                Some(_) => "OK".into(),
                None => "NONE".into(),
            },
            Command::Incr(key, by) => {
                let mut data = self.data.write().unwrap();
                let entry = data.entry(key.to_string()).or_insert_with(|| "0".to_string());
                match entry.parse::<i64>().ok().and_then(|n| n.checked_add(by)) {
                    Some(n) => {
                        *entry = n.to_string();
                        format!("OK {n}")
                    }
                    None => "ERR not a number or too large".to_string(),
                }
            }
            Command::Keys(prefix) => {
                let data = self.data.read().unwrap();
                let keys: Vec<&str> = data.range(prefix.to_string()..).take_while(|(k, _)| k.starts_with(prefix)).map(|(k, _)| k.as_str()).collect();
                format!("OK {} {}", keys.len(), keys.join(","))
            }
            Command::Count => format!("OK {}", self.data.read().unwrap().len()),
            Command::Quit | Command::Shutdown => "BYE".to_string(),
        }
    }
}

fn serve(stream: TcpStream, store: &Store) -> io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = BufWriter::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let answer = match parse(&line) {
            Ok(command) => {
                let answer = store.execute(&command);
                if command == Command::Shutdown {
                    store.stopping.store(true, Ordering::SeqCst);
                }
                if matches!(command, Command::Quit | Command::Shutdown) {
                    writeln!(writer, "{answer}")?;
                    writer.flush()?;
                    return writer.get_ref().shutdown(Shutdown::Both);
                }
                answer
            }
            Err(message) => format!("ERR {message}"),
        };
        writeln!(writer, "{answer}")?;
        writer.flush()?;
    }
}

fn start_server(store: Arc<Store>) -> io::Result<(SocketAddr, thread::JoinHandle<usize>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    let handle = thread::Builder::new().name("acceptor".into()).spawn(move || {
        let mut workers = Vec::new();
        for stream in listener.incoming() {
            if store.stopping.load(Ordering::SeqCst) {
                break;
            }
            let Ok(stream) = stream else { continue };
            store.connections.fetch_add(1, Ordering::Relaxed);
            let store = Arc::clone(&store);
            workers.push(thread::spawn(move || serve(stream, &store).is_ok()));
        }
        workers.into_iter().map(|w| w.join().unwrap()).filter(|ok| *ok).count()
    })?;
    Ok((address, handle))
}

struct Client {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Client {
    fn connect(address: SocketAddr) -> io::Result<Client> {
        let stream = TcpStream::connect(address)?;
        stream.set_read_timeout(Some(Duration::from_secs(20)))?;
        stream.set_nodelay(true)?;
        Ok(Client { reader: BufReader::new(stream.try_clone()?), writer: stream })
    }

    fn ask(&mut self, request: &str) -> io::Result<String> {
        self.writer.write_all(request.as_bytes())?;
        self.writer.write_all(b"\n")?;
        let mut answer = String::new();
        self.reader.read_line(&mut answer)?;
        Ok(answer.trim_end().to_string())
    }
}

fn main() -> io::Result<()> {
    let store = Arc::new(Store::default());
    let (address, server) = start_server(Arc::clone(&store))?;
    println!("listening on a local port: {}", address.ip().is_loopback() && address.port() != 0);

    let mut client = Client::connect(address)?;
    let script = [
        "SET name tovi",
        "GET name",
        "SET name a language for agents",
        "get name",
        "GET nothing",
        "INCR visits",
        "INCR visits 41",
        "INCR visits -2",
        "INCR name",
        "INCR visits lots",
        "SET user:1 ann",
        "SET user:2 bob",
        "SET user:10 cy",
        "KEYS user:",
        "KEYS",
        "DEL user:2",
        "DEL user:2",
        "COUNT",
        "SET",
        "GET a b",
        "FLY away",
        "",
        "INCR big 9223372036854775807",
        "INCR big",
    ];
    for request in script {
        println!("{request:<32} -> {}", client.ask(request)?);
    }
    println!("{:<32} -> {}", "QUIT", client.ask("QUIT")?);
    println!("after QUIT the connection is closed: {}", client.ask("GET name")?.is_empty());

    // Many clients at once, each adding to a shared counter and to a key of its own.
    let results = Arc::new(Mutex::new(Vec::new()));
    let clients: Vec<_> = (0..8)
        .map(|id| {
            let results = Arc::clone(&results);
            thread::spawn(move || -> io::Result<()> {
                let mut client = Client::connect(address)?;
                for round in 0..50 {
                    client.ask("INCR shared")?;
                    client.ask(&format!("SET worker:{id} round {round}"))?;
                }
                let own = client.ask(&format!("GET worker:{id}"))?;
                results.lock().unwrap().push((id, own));
                client.ask("QUIT")?;
                Ok(())
            })
        })
        .collect();
    for client in clients {
        client.join().expect("client thread panicked")?;
    }
    let mut results = Arc::try_unwrap(results).unwrap().into_inner().unwrap();
    results.sort();
    println!("workers: {:?}", results.iter().map(|(id, answer)| format!("{id}={answer}")).collect::<Vec<_>>());

    let mut admin = Client::connect(address)?;
    println!("shared counter: {}", admin.ask("GET shared")?);
    println!("keys: {}", admin.ask("KEYS worker:")?);
    println!("shutdown: {}", admin.ask("SHUTDOWN")?);
    // The acceptor is still waiting in `accept`; one more connection wakes it up.
    drop(TcpStream::connect(address));
    let clean = server.join().expect("server thread panicked");
    println!("{clean} of {} connections ended cleanly", store.connections.load(Ordering::Relaxed));
    println!("{} commands, {} keys left", store.commands.load(Ordering::Relaxed), store.data.read().unwrap().len());
    println!("connecting again fails: {}", TcpStream::connect(address).is_err());
    assert_eq!(parse("set k v w\r\n"), Ok(Command::Set("k", "v w")));
    Ok(())
}
