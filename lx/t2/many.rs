fn work(n: u64) { let mut s = 0u64; for i in 0..n * 1000 { s = s.wrapping_mul(31).wrapping_add(i); } if s == 1 { println!("one"); } }
#[test] fn t0() { work(0); }
#[test] fn t1() { println!("{}", "x".repeat(200000)); }
#[test] fn t2() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t3() { panic!("no 3"); }
#[test] fn t4() { std::process::exit(3); }
#[test] fn t5() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t6() { work(6); }
#[test] fn t7() { println!("{}", "x".repeat(200000)); }
#[test] fn t8() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t9() { panic!("no 9"); }
#[test] fn t10() { std::process::exit(3); }
#[test] fn t11() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t12() { work(12); }
#[test] fn t13() { println!("{}", "x".repeat(200000)); }
#[test] fn t14() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t15() { panic!("no 15"); }
#[test] fn t16() { std::process::exit(3); }
#[test] fn t17() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t18() { work(18); }
#[test] fn t19() { println!("{}", "x".repeat(200000)); }
#[test] fn t20() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t21() { panic!("no 21"); }
#[test] fn t22() { std::process::exit(3); }
#[test] fn t23() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t24() { work(24); }
#[test] fn t25() { println!("{}", "x".repeat(200000)); }
#[test] fn t26() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t27() { panic!("no 27"); }
#[test] fn t28() { std::process::exit(3); }
#[test] fn t29() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t30() { work(30); }
#[test] fn t31() { println!("{}", "x".repeat(200000)); }
#[test] fn t32() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t33() { panic!("no 33"); }
#[test] fn t34() { std::process::exit(3); }
#[test] fn t35() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t36() { work(36); }
#[test] fn t37() { println!("{}", "x".repeat(200000)); }
#[test] fn t38() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t39() { panic!("no 39"); }
#[test] fn t40() { std::process::exit(3); }
#[test] fn t41() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t42() { work(42); }
#[test] fn t43() { println!("{}", "x".repeat(200000)); }
#[test] fn t44() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t45() { panic!("no 45"); }
#[test] fn t46() { std::process::exit(3); }
#[test] fn t47() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t48() { work(48); }
#[test] fn t49() { println!("{}", "x".repeat(200000)); }
#[test] fn t50() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t51() { panic!("no 51"); }
#[test] fn t52() { std::process::exit(3); }
#[test] fn t53() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t54() { work(54); }
#[test] fn t55() { println!("{}", "x".repeat(200000)); }
#[test] fn t56() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t57() { panic!("no 57"); }
#[test] fn t58() { std::process::exit(3); }
#[test] fn t59() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t60() { work(60); }
#[test] fn t61() { println!("{}", "x".repeat(200000)); }
#[test] fn t62() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t63() { panic!("no 63"); }
#[test] fn t64() { std::process::exit(3); }
#[test] fn t65() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t66() { work(66); }
#[test] fn t67() { println!("{}", "x".repeat(200000)); }
#[test] fn t68() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t69() { panic!("no 69"); }
#[test] fn t70() { std::process::exit(3); }
#[test] fn t71() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t72() { work(72); }
#[test] fn t73() { println!("{}", "x".repeat(200000)); }
#[test] fn t74() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t75() { panic!("no 75"); }
#[test] fn t76() { std::process::exit(3); }
#[test] fn t77() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t78() { work(78); }
#[test] fn t79() { println!("{}", "x".repeat(200000)); }
#[test] fn t80() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t81() { panic!("no 81"); }
#[test] fn t82() { std::process::exit(3); }
#[test] fn t83() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t84() { work(84); }
#[test] fn t85() { println!("{}", "x".repeat(200000)); }
#[test] fn t86() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t87() { panic!("no 87"); }
#[test] fn t88() { std::process::exit(3); }
#[test] fn t89() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t90() { work(90); }
#[test] fn t91() { println!("{}", "x".repeat(200000)); }
#[test] fn t92() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t93() { panic!("no 93"); }
#[test] fn t94() { std::process::exit(3); }
#[test] fn t95() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t96() { work(96); }
#[test] fn t97() { println!("{}", "x".repeat(200000)); }
#[test] fn t98() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t99() { panic!("no 99"); }
#[test] fn t100() { std::process::exit(3); }
#[test] fn t101() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t102() { work(102); }
#[test] fn t103() { println!("{}", "x".repeat(200000)); }
#[test] fn t104() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t105() { panic!("no 105"); }
#[test] fn t106() { std::process::exit(3); }
#[test] fn t107() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t108() { work(108); }
#[test] fn t109() { println!("{}", "x".repeat(200000)); }
#[test] fn t110() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t111() { panic!("no 111"); }
#[test] fn t112() { std::process::exit(3); }
#[test] fn t113() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t114() { work(114); }
#[test] fn t115() { println!("{}", "x".repeat(200000)); }
#[test] fn t116() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t117() { panic!("no 117"); }
#[test] fn t118() { std::process::exit(3); }
#[test] fn t119() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t120() { work(120); }
#[test] fn t121() { println!("{}", "x".repeat(200000)); }
#[test] fn t122() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t123() { panic!("no 123"); }
#[test] fn t124() { std::process::exit(3); }
#[test] fn t125() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t126() { work(126); }
#[test] fn t127() { println!("{}", "x".repeat(200000)); }
#[test] fn t128() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t129() { panic!("no 129"); }
#[test] fn t130() { std::process::exit(3); }
#[test] fn t131() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t132() { work(132); }
#[test] fn t133() { println!("{}", "x".repeat(200000)); }
#[test] fn t134() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t135() { panic!("no 135"); }
#[test] fn t136() { std::process::exit(3); }
#[test] fn t137() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t138() { work(138); }
#[test] fn t139() { println!("{}", "x".repeat(200000)); }
#[test] fn t140() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t141() { panic!("no 141"); }
#[test] fn t142() { std::process::exit(3); }
#[test] fn t143() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
#[test] fn t144() { work(144); }
#[test] fn t145() { println!("{}", "x".repeat(200000)); }
#[test] fn t146() { std::thread::sleep(std::time::Duration::from_millis(50)); }
#[test] fn t147() { panic!("no 147"); }
#[test] fn t148() { std::process::exit(3); }
#[test] fn t149() { let s = std::process::Command::new("true").status().unwrap(); assert!(s.success()); }
fn main() { println!("main"); }
