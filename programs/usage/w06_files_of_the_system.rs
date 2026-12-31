// Files and folders, with what goes wrong: numbers and texts of errors are those of the system.
use std::env;
use std::fmt::Debug;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

fn say<T: Debug>(what: &str, r: io::Result<T>) {
    match r {
        Ok(v) => println!("{what}: {v:?}"),
        Err(e) => println!("{what}: {:?} {:?} {e}", e.kind(), e.raw_os_error()),
    }
}

fn names(p: &Path) -> io::Result<Vec<String>> {
    let mut all = vec![];
    for e in fs::read_dir(p)? {
        let e = e?;
        let t = e.file_type()?;
        assert_eq!(e.path(), p.join(e.file_name()));
        assert_eq!(t.is_dir(), e.metadata()?.is_dir());
        all.push(format!("{} {} {}", e.file_name().to_string_lossy(), t.is_dir(), t.is_file()));
    }
    all.sort();
    Ok(all)
}

fn main() -> io::Result<()> {
    let root = env::temp_dir().join(format!("tovi_files_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("a/b/c"))?;
    let a = root.join("a");
    let text = root.join("text.txt");

    fs::write(&text, "eins\nzwei\r\ndrei")?;
    say("read", fs::read_to_string(&text));
    say("lines", BufReader::new(File::open(&text)?).lines().collect::<io::Result<Vec<_>>>());
    say("len", fs::metadata(&text).map(|m| (m.len(), m.is_file(), m.is_dir(), m.permissions().readonly())));
    say("dir", fs::metadata(&a).map(|m| (m.is_file(), m.is_dir(), m.is_symlink())));
    say("names", names(&root));
    say("nothing", names(&root.join("a/b/c")));

    // Windows remembers what the list said, other systems look again.
    fs::write(a.join("b/f"), "abc")?;
    let mut list = fs::read_dir(a.join("b"))?.collect::<io::Result<Vec<_>>>()?;
    list.sort_by_key(|e| e.file_name());
    fs::write(a.join("b/f"), "z")?;
    for e in &list { say("entry", e.metadata().map(|m| (m.is_dir(), m.is_dir() || m.len() == 1))); }
    fs::remove_file(a.join("b/f"))?;
    for e in &list { say("entry", e.metadata().map(|m| m.is_dir())); say("type", e.file_type()); }

    let none = root.join("none");
    say("open none", File::open(&none).map(|_| ()));
    say("open below none", File::open(none.join("x")).map(|_| ()));
    say("open below file", File::open(text.join("x")).map(|_| ()));
    say("open nothing", File::open("").map(|_| ()));
    say("open zero", File::open(String::from_utf8(vec![97, 0, 98]).unwrap()).map(|_| ()));
    say("read dir as file", fs::read(&a));
    say("write dir", fs::write(&a, "x"));
    say("list none", names(&none));
    say("list file", names(&text));
    say("list empty", names(Path::new("")));
    say("mkdir again", fs::create_dir(&a));
    say("mkdir all again", fs::create_dir_all(&a));
    say("mkdir below none", fs::create_dir(none.join("x")));
    say("mkdir all on file", fs::create_dir_all(text.join("x")));
    say("rmdir full", fs::remove_dir(&a));
    say("rmdir file", fs::remove_dir(&text));
    say("rmdir none", fs::remove_dir(&none));
    say("rm none", fs::remove_file(&none));
    println!("rm dir: {}", fs::remove_file(&a).is_err());
    say("rm all none", fs::remove_dir_all(&none));
    println!("rm all file: {}", fs::remove_dir_all(&text).is_err());
    say("rename none", fs::rename(&none, root.join("x")));
    say("copy none", fs::copy(&none, root.join("x")));
    println!("copy dir: {}", fs::copy(&a, root.join("x")).is_err());
    say("canonical none", fs::canonicalize(&none));
    println!("link none: {}", fs::hard_link(&none, root.join("x")).is_err());
    println!("read link of file: {}", fs::read_link(&text).is_err());
    say("exists", none.try_exists());
    say("exists", text.try_exists());

    say("new again", OpenOptions::new().write(true).create_new(true).open(&text).map(|_| ()));
    say("no way", OpenOptions::new().open(&text).map(|_| ()));
    say("create to read", OpenOptions::new().read(true).create(true).open(&text).map(|_| ()));
    say("append and cut", OpenOptions::new().append(true).truncate(true).open(&text).map(|_| ()));
    say("write to reader", File::open(&text)?.write(b"x"));
    say("read from writer", OpenOptions::new().write(true).open(&text)?.read(&mut [0; 4]));

    let mut f = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(root.join("ü 漢.bin"))?;
    say("write", f.write(b"0123456789"));
    say("seek", f.seek(SeekFrom::End(-3)));
    let mut part = [0; 5];
    say("read", f.read(&mut part).map(|n| part[..n].to_vec()));
    say("seek", f.seek(SeekFrom::Current(-6)));
    say("seek before", f.seek(SeekFrom::End(-30)));
    say("cut", f.set_len(6));
    say("grow", f.set_len(8));
    let mut twin = f.try_clone()?;
    say("twin", twin.seek(SeekFrom::Start(4)));
    let mut rest = vec![];
    say("rest", f.read_to_end(&mut rest).map(|n| (n, rest)));
    say("sync", f.sync_all());
    say("len", f.metadata().map(|m| m.len()));
    let mut g = OpenOptions::new().append(true).open(root.join("ü 漢.bin"))?;
    g.seek(SeekFrom::Start(0))?;
    say("append", g.write_all(b"xy"));
    say("all", fs::read(root.join("ü 漢.bin")));
    drop((f, g, twin));

    say("copy", fs::copy(&text, root.join("copy.txt")));
    say("copy over", fs::copy(root.join("ü 漢.bin"), root.join("copy.txt")));
    say("rename over", fs::rename(root.join("copy.txt"), &text));
    say("read", fs::read(&text));
    say("rename dir", fs::rename(&a, root.join("z")));
    say("hard link", fs::hard_link(&text, root.join("second")));
    say("read", fs::read(root.join("second")).map(|b| b.len()));
    println!("{}", fs::canonicalize(root.join("z/./b/../b/c"))?.ends_with("z/b/c"));
    println!("{:?}", fs::canonicalize(&root)? == root.canonicalize()?);

    let mut p = fs::metadata(&text)?.permissions();
    p.set_readonly(true);
    say("protect", fs::set_permissions(&text, p.clone()));
    say("protected", fs::metadata(&text).map(|m| m.permissions().readonly()));
    println!("write: {:?}", File::create(&text).map(|_| ()).map_err(|e| e.kind() == ErrorKind::PermissionDenied));
    p.set_readonly(false);
    say("open again", fs::set_permissions(&text, p));
    let age = SystemTime::now().duration_since(fs::metadata(&text)?.modified()?).unwrap_or(Duration::ZERO);
    println!("{}", age < Duration::from_secs(600));

    // Removed while somebody has it open
    let mut f = File::open(&text)?;
    say("remove open", fs::remove_file(&text));
    let mut s = vec![];
    say("still there", f.read_to_end(&mut s));
    println!("{}", text.exists());
    drop(f);

    // A long path
    let mut deep = root.join("deep");
    for _ in 0..12 { deep.push("a name of some thirty letters"); deep.push("b"); }
    say("deep", fs::create_dir_all(&deep));
    say("deep file", fs::write(deep.join("f"), "deep"));
    say("deep read", fs::read_to_string(deep.join("f")));
    println!("{}", deep.as_os_str().len() > 300);
    say("rm all", fs::remove_dir_all(&root));
    say("gone", root.try_exists());

    let old = env::current_dir()?;
    fs::create_dir_all(root.join("here"))?;
    say("cd", env::set_current_dir(root.join("here")));
    fs::write("inner", "1")?;
    say("cd names", names(Path::new(".")));
    say("cd none", env::set_current_dir("none"));
    say("cd up", env::set_current_dir(".."));
    say("inner", fs::read_to_string("here/inner"));
    env::set_current_dir(old)?;
    fs::remove_dir_all(&root)
}
