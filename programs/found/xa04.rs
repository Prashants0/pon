// Silent wrong result: DirEntry::file_type() calls symlink_metadata(self.path()) (fs.tovi)
// instead of caching dirent.d_type (offset 20 of Darwin struct dirent) in sys_next (sys_darwin.tovi).
// If an entry is deleted after ReadDir::next(), rustc --edition 2024 (debug and -O) returns
// Ok((true, false, false)), while Tovi returns Err(NotFound).
use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let base = PathBuf::from(env::var("TMPDIR").unwrap_or_else(|_| "/tmp".to_string()))
        .join("tovi_found_xa04_dtype");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let f = base.join("gone.txt");
    fs::write(&f, "bye").unwrap();

    let mut rd = fs::read_dir(&base).unwrap();
    let ent = rd.next().unwrap().unwrap();
    fs::remove_file(&f).unwrap();
    let ft = ent.file_type().map(|t| (t.is_file(), t.is_dir(), t.is_symlink())).map_err(|e| e.kind());
    println!("deleted_ft={:?}", ft);

    let _ = fs::remove_dir_all(&base);
}
