use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, File};
use std::io::Write;
use std::path::{self, MAIN_SEPARATOR, MAIN_SEPARATOR_STR, Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

fn main() {
    // 1. env::consts & path constants/helpers
    println!(
        "consts: os={} arch={} family={} exe={:?}/{:?} dll={:?}/{:?}/{:?} sep={}/{:?} is_sep={} {}",
        env::consts::OS,
        env::consts::ARCH,
        env::consts::FAMILY,
        env::consts::EXE_SUFFIX,
        env::consts::EXE_EXTENSION,
        env::consts::DLL_PREFIX,
        env::consts::DLL_SUFFIX,
        env::consts::DLL_EXTENSION,
        MAIN_SEPARATOR,
        MAIN_SEPARATOR_STR,
        path::is_separator('/'),
        path::is_separator('\\'),
    );

    // 2. split_paths & join_paths
    let parts: Vec<PathBuf> = env::split_paths("/usr/bin::/bin").collect();
    println!("split={parts:?}");
    let joined = env::join_paths(["/usr/local/bin", "/usr/bin"]).unwrap();
    println!("joined={joined:?}");
    let bad = env::join_paths(["ok", "bad:path"]).unwrap_err();
    println!("join_err={} {:?}", bad, bad);

    // 3. OsStr ASCII methods & Path::with_added_extension / PathBuf::add_extension
    let mut name = OsString::from("Report_2026.Tar");
    println!(
        "os: ascii={} eq_ci={} low={:?} up={:?}",
        name.is_ascii(),
        name.eq_ignore_ascii_case("report_2026.tar"),
        name.to_ascii_lowercase(),
        name.to_ascii_uppercase(),
    );
    name.make_ascii_lowercase();
    println!("os_mut_low={name:?}");
    let os_ref: &OsStr = &name;
    println!("os_ref_up={:?}", os_ref.to_ascii_uppercase());

    let mut archive = PathBuf::from("archive");
    println!("add1={} {:?}", archive.add_extension("tar"), archive);
    println!("add2={} {:?}", archive.add_extension("gz"), archive);
    println!(
        "with_added={:?} empty_add={:?}",
        Path::new("notes/").with_added_extension("md"),
        Path::new("").with_added_extension("md"),
    );

    // 4. path::absolute
    let cwd = env::current_dir().unwrap();
    let abs = path::absolute("sub/./file.txt").unwrap();
    println!(
        "abs_match={} empty_err={:?}",
        abs == cwd.join("sub/file.txt"),
        path::absolute("").unwrap_err().kind(),
    );

    // 5. Real filesystem ops in a clean temp directory
    let root = env::temp_dir().join(format!("tovi_fs_inspect_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let mut db = DirBuilder::new();
    println!("db={db:?}");
    db.recursive(true);
    println!("db_rec={db:?}");
    let nested = root.join("alpha/beta");
    db.create(&nested).unwrap();
    db.create(&nested).unwrap();
    println!(
        "db_nonrec_exists={:?}",
        DirBuilder::new().create(&nested).unwrap_err().kind()
    );

    let file_a = nested.join("data.txt");
    {
        let mut f = File::create(&file_a).unwrap();
        f.write_all(b"hello tovi").unwrap();
    }
    let file_b = nested.join("hard.txt");
    fs::hard_link(&file_a, &file_b).unwrap();

    let sym = nested.join("sym.txt");
    assert!(Command::new("ln").args(["-s", "data.txt"]).arg(&sym).status().unwrap().success());
    let broken = nested.join("broken.txt");
    assert!(Command::new("ln").args(["-s", "missing.txt"]).arg(&broken).status().unwrap().success());

    println!(
        "exists: a={:?} b={:?} sym={:?} broken={:?} missing={:?}",
        fs::exists(&file_a),
        fs::exists(&file_b),
        fs::exists(&sym),
        fs::exists(&broken),
        fs::exists(nested.join("missing.txt")),
    );
    println!("hard_link_content={}", fs::read_to_string(&file_b).unwrap());
    println!(
        "read_link: sym={:?} path_sym={:?} broken={:?} reg={:?}",
        fs::read_link(&sym).unwrap(),
        sym.read_link().unwrap(),
        fs::read_link(&broken).unwrap(),
        fs::read_link(&file_a).unwrap_err().kind(),
    );

    let canon_a = fs::canonicalize(&file_a).unwrap();
    let canon_sym = fs::canonicalize(&sym).unwrap();
    let canon_dot = file_a.parent().unwrap().join("./data.txt").canonicalize().unwrap();
    println!("canon_eq={} {}", canon_a == canon_dot, canon_a == canon_sym);

    // 6. Permissions & Metadata timestamps
    let meta = fs::metadata(&file_a).unwrap();
    println!(
        "times_after_epoch: acc={} mod={} cre={}",
        meta.accessed().unwrap() > UNIX_EPOCH,
        meta.modified().unwrap() > UNIX_EPOCH,
        meta.created().unwrap() > UNIX_EPOCH,
    );
    let mut perms = meta.permissions();
    let orig_perms = perms.clone();
    println!("ro_init={}", perms.readonly());
    perms.set_readonly(true);
    fs::set_permissions(&file_a, perms.clone()).unwrap();
    let ro_meta = fs::metadata(&file_a).unwrap();
    println!(
        "ro_after={} perms_eq={} dbg={:?}",
        ro_meta.permissions().readonly(),
        ro_meta.permissions() == perms,
        ro_meta.permissions(),
    );
    // Restore writable via File::set_permissions so cleanup works
    let ro_file = File::open(&file_a).unwrap();
    ro_file.set_permissions(orig_perms).unwrap();
    println!("ro_restored={}", fs::metadata(&file_a).unwrap().permissions().readonly());

    fs::remove_dir_all(&root).unwrap();
    println!("cleaned={:?}", fs::exists(&root));
}
