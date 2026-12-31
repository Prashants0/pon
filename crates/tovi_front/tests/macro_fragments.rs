//! Compare which arm rustc selects, including a hard error after a fragment
//! has started. Each case is its own crate because a parse error can be fatal.
mod common;
use std::{fs, process::Command};
#[test]
#[ignore = "fragment matrix, one rustc invocation per supported case"]
fn fragment_matrix() {
    assert!(common::have_rustc());
    let dir = common::temp_dir("fragments");
    let inputs = [
        "",
        "abc",
        "Self",
        "self",
        "Self::T",
        "foo::bar",
        "::std::f64::consts::PI",
        "std::collections::HashMap::new()",
        "::std::mem::size_of::<i32>()",
        "<T as Tr>::Item",
        "Vec<i32>",
        "&'a mut T",
        "&str",
        "*const u8",
        "fn(i32)->bool",
        "!",
        "_",
        "(1, 2)",
        "(x,y)",
        "(i32,u32)",
        "[a,b]",
        "[i32;4]",
        "()",
        "{}",
        "{1+2}",
        "const {1}",
        "unsafe {3}",
        "x+1",
        "x +",
        "3",
        "-3",
        "-x",
        "-",
        "true",
        "false",
        "1.2",
        "'a'",
        "'a",
        "'static",
        "\"text\"",
        "b'a'",
        "foo(1)",
        "Some(x)",
        "Some(_)",
        "a | b",
        "1..=2",
        "..",
        "|x| x+1",
        "|| 1",
        "macro_name!()",
        "if true {1} else {2}",
        "let x=2",
        "let x=2;",
        ";",
        "fn f(){}",
        "struct S;",
        "pub",
        "pub(crate)",
        "pub(in crate)",
        "pub fn f() {}",
        "debug = 1",
        "derive(Clone)",
        "a, b",
        "&",
        "=>",
        "@",
        "/// hi\nx",
    ];
    let mut wrong = 0;
    for k in [
        "ident", "literal", "lifetime", "tt", "expr", "ty", "path", "pat", "block", "stmt", "item",
        "vis", "meta",
    ] {
        let mut tested = 0;
        let mut refused = 0;
        for input in inputs {
            let src = format!(
                "macro_rules! m {{ ($x:{k})=>{{first}}; ($($t:tt)*)=>{{second}} }} fn f(){{m!({input});}}"
            );
            let arm = match tovi_front::macros::expand(&src) {
                Ok(Some((s, _))) => {
                    if s.contains("first") {
                        1
                    } else if s.contains("second") {
                        2
                    } else {
                        panic!("{s}")
                    }
                }
                Err(ds) if ds[0].code == "unsupported" => 3,
                Err(_) => 0,
                _ => panic!("{src}"),
            };
            let oracle = src
                .replace("{first}", "{1}")
                .replace("{second}", "{2}")
                .replace("fn f(){m!", "const _:()=assert!(m!");
            let oracle = format!(
                "{}{});",
                &oracle[..oracle.len() - 2],
                if arm == 3 {
                    ">0".to_owned()
                } else {
                    format!("=={arm}")
                }
            );
            fs::write(dir.join("probe.rs"), oracle).unwrap();
            let o = Command::new("rustc")
                .current_dir(&dir)
                .args([
                    "--edition=2024",
                    "--crate-type=lib",
                    "--emit=metadata",
                    "-Awarnings",
                    "probe.rs",
                ])
                .output()
                .unwrap();
            tested += 1;
            let err = String::from_utf8_lossy(&o.stderr);
            if arm == 3 {
                if o.status.success() {
                    refused += 1
                }
                continue;
            }
            // With an error of its own rustc may still name the arm.
            if o.status.success() != (arm != 0) || arm != 0 && err.contains("E0080") {
                eprintln!(
                    "mismatch {k} {input:?} Tovi {arm} rustc {}",
                    err.lines().next().unwrap_or_default()
                );
                wrong += 1
            }
        }
        eprintln!(
            "{k}: {tested}/{} checked, {refused} valid refused",
            inputs.len()
        );
        assert_eq!(tested, inputs.len());
        assert!(refused < 24);
    }
    let _ = fs::remove_dir_all(dir);
    assert_eq!(wrong, 0);
}
