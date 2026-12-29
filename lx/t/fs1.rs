use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
fn nul() -> String { String::from_utf8(vec![97, 0, 98]).unwrap() }
fn sh(s: &str) { let o = Command::new("sh").arg("-c").arg(s).output().unwrap(); print!("[{}]{}{}", s, String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)); println!(" -> {}", o.status); }
fn show<T: std::fmt::Debug>(name: &str, r: io::Result<T>) { match r { Ok(v) => println!("{name}: ok {v:?}"), Err(e) => println!("{name}: {:?} | {} | {:?} | {:?}", e.kind(), e, e.raw_os_error(), e) } }
fn list(p: &str) { let mut v = vec![]; match fs::read_dir(p) { Ok(d) => for e in d { let e = e.unwrap(); let t = e.file_type().unwrap(); let m = e.metadata().unwrap(); v.push(format!("{:?} f{} d{} l{} len{}", e.file_name(), t.is_file(), t.is_dir(), t.is_symlink(), if m.is_file() || m.is_symlink() { m.len() } else { 0 })); }, Err(e) => println!("list {p}: {e:?}") } v.sort(); for x in v { println!("  {x}"); } }
fn main() {
    // permissions and umask
    fs::write("a", "hello").unwrap(); fs::create_dir("d").unwrap(); sh("umask; stat -c '%a %n' a d");
    sh("chmod 4751 a; stat -c %a a"); show("copy", fs::copy("a", "b")); sh("stat -c '%a %s' b");
    sh("chmod 444 a"); show("copy ro", fs::copy("a", "c")); sh("stat -c '%a' c"); show("copy onto ro", fs::copy("b", "c")); show("write ro", fs::write("a", "x")); show("read ro", fs::read_to_string("a"));
    show("copy self", fs::copy("b", "b")); show("len after", fs::metadata("b").map(|m| m.len()));
    show("copy dir", fs::copy("d", "e")); show("copy to dir", fs::copy("b", "d")); show("copy missing", fs::copy("zz", "e")); show("copy null", fs::copy("/dev/null", "e")); show("exists e", Ok(Path::new("e").exists()));
    show("copy to null", fs::copy("b", "/dev/null")); show("copy to full", fs::copy("b", "/dev/full"));
    show("copy proc", fs::copy("/proc/sys/kernel/ostype", "ost")); sh("cat ost; stat -c '%a %s' ost");
    // errors
    show("open dir r", File::open("d").map(|_| ())); show("open dir w", OpenOptions::new().write(true).open("d").map(|_| ())); show("read dir", fs::read("d")); show("read dir s", fs::read_to_string("d"));
    show("missing", File::open("no/such").map(|_| ())); show("notdir", File::open("a/x").map(|_| ())); show("slash", File::open("a/").map(|_| ())); show("empty", File::open("").map(|_| ())); show("nul", File::open(nul()).map(|_| ())); show("nul mkdir", fs::create_dir(nul()));
    let long = "x".repeat(256); show("long", File::create(&long).map(|_| ())); let l255 = "y".repeat(255); show("255", fs::write(&l255, "1")); show("rm255", fs::remove_file(&l255)); let vl = "z/".repeat(3000); show("very long", File::open(&vl).map(|_| ())); let odd = format!("{}{}", "./".repeat(300), "a"); show("dots", fs::metadata(&odd).map(|m| m.len()));
    show("create_new", OpenOptions::new().write(true).create_new(true).open("b").map(|_| ())); show("create_new 2", File::create_new("b").map(|_| ())); show("no mode", OpenOptions::new().open("b").map(|_| ())); show("create no write", OpenOptions::new().read(true).create(true).open("q").map(|_| ())); show("append trunc", OpenOptions::new().append(true).truncate(true).open("b").map(|_| ())); show("read trunc", OpenOptions::new().read(true).truncate(true).open("b").map(|_| ()));
    show("mkdir again", fs::create_dir("d")); show("mkdir deep", fs::create_dir("m/n")); show("mkdir all", fs::create_dir_all("m/n/o/p")); show("mkdir all again", fs::create_dir_all("m/n/o/p")); show("mkdir all file", fs::create_dir_all("b/n")); show("mkdir all is file", fs::create_dir_all("b")); show("mkdir all empty", fs::create_dir_all(""));
    show("rmdir full", fs::remove_dir("m")); show("rmdir file", fs::remove_dir("b")); show("rm dir", fs::remove_file("d")); show("rm missing", fs::remove_file("zz")); show("rmall file", fs::remove_dir_all("c")); show("rmall missing", fs::remove_dir_all("c1"));
    // links
    sh("ln -s d ld; ln -s nowhere ln; ln -s loop loop; ln -s b lb; ln b hb; mkfifo ff; mkdir -p m/n/k; ln -s ../../../d m/n/k/out; echo x > d/keep; ln -s /etc m/etc");
    list("."); list("m"); list("m/n"); list("nope"); list("b"); list("ld");
    for p in ["ld", "ln", "loop", "lb", "ff", "/dev/null", "/dev/fd", "/proc/self"] { let p = Path::new(p); println!("{:?} e{} f{} d{} l{}", p, p.exists(), p.is_file(), p.is_dir(), p.is_symlink()); show("try", p.try_exists()); }
    show("meta loop", fs::metadata("loop").map(|_| ())); show("write dangling", fs::write("ln", "made")); show("nowhere", fs::read_to_string("nowhere")); show("rm link dir", fs::remove_dir("ld")); show("rmall link", fs::remove_dir_all("ld")); show("keep", fs::read_to_string("d/keep")); show("rmall", fs::remove_dir_all("m")); show("keep", fs::read_to_string("d/keep")); show("etc", Ok(Path::new("/etc/passwd").exists()));
    show("create_new link", File::create_new("lb").map(|_| ()));
    // rename
    show("ren", fs::rename("b", "b2")); show("ren dir on file", fs::rename("d", "b2")); show("ren file on dir", fs::rename("b2", "d")); fs::create_dir("full").unwrap(); fs::write("full/x", "").unwrap(); show("ren dir on full", fs::rename("d", "full")); show("ren into self", fs::rename("full", "full/y")); show("ren miss", fs::rename("zz", "yy"));
    let shm = "/dev/shm/lx-rename-test"; fs::write("mv", "1").unwrap(); show("ren dev", fs::rename("mv", shm)); let _ = fs::remove_file(shm);
    // no permission (not as root)
    sh("mkdir np; echo 1 > np/x; chmod 000 np"); show("np list", fs::read_dir("np").map(|_| ())); show("np open", File::open("np/x").map(|_| ())); show("np exists", Ok(Path::new("np/x").exists())); show("np try", Path::new("np/x").try_exists()); show("np rmall", fs::remove_dir_all("np")); sh("chmod 755 np"); show("np rmall", fs::remove_dir_all("np"));
    sh("mkdir -p ro/sub; echo 1 > ro/x; chmod 555 ro"); show("ro rm", fs::remove_file("ro/x")); show("ro mk", File::create("ro/n").map(|_| ())); show("ro rmall", fs::remove_dir_all("ro")); sh("chmod 755 ro"); show("ro", fs::remove_dir_all("ro"));
    // special files
    let mut f = OpenOptions::new().write(true).open("/dev/full").unwrap(); show("full", f.write(b"abc")); show("full all", f.write_all(b"abc")); show("full flush", f.flush());
    let mut z = File::open("/dev/zero").unwrap(); let mut b = [1u8; 5000]; show("zero", z.read(&mut b)); println!("{}", b.iter().all(|x| *x == 0)); show("null", fs::read("/dev/null"));
    show("proc", fs::read_to_string("/proc/self/comm").map(|s| s.len() > 1)); show("proc maps", fs::read_to_string("/proc/self/maps").map(|s| s.len() > 200)); show("sys write", fs::write("/proc/version", "x")); show("ro fs", fs::write("/sys/kernel/x", "x"));
    let r = BufReader::new(File::open("/etc/passwd").unwrap()); println!("{}", r.lines().map(|l| l.unwrap()).filter(|l| l.starts_with("root:")).count());
    // sizes
    let f = OpenOptions::new().read(true).write(true).create(true).truncate(true).open("big").unwrap(); show("set_len", f.set_len(5_000_000_000)); show("len", f.metadata().map(|m| m.len())); show("set 0", f.set_len(3)); show("neg", f.set_len(u64::MAX)); show("sync", f.sync_all()); show("sync", f.sync_data()); println!("{}", fs::read("big").unwrap().len()); let g = File::open("big").unwrap(); show("set_len ro", g.set_len(1)); show("write ro", (&g).write(b"1"));
    show("sync null", File::open("/dev/null").unwrap().sync_all()); show("set_len null", File::create("/dev/null").unwrap().set_len(1));
    println!("{:?}", { let t = std::env::temp_dir(); t == PathBuf::from("/tmp") }); println!("{f:?}");
}
