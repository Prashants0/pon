// An enum whose numbers are all taken cannot say itself that it is gone.
#[derive(Debug)]
struct D(u8);
impl Drop for D {
    fn drop(&mut self) { println!("d{}", self.0) }
}
enum E {
    V0(D), V1(D), V2(D), V3(D), V4(D), V5(D), V6(D), V7(D), V8(D), V9(D), V10(D), V11(D), V12(D), V13(D), V14(D), V15(D),
    V16(D), V17(D), V18(D), V19(D), V20(D), V21(D), V22(D), V23(D), V24(D), V25(D), V26(D), V27(D), V28(D), V29(D), V30(D), V31(D),
    V32(D), V33(D), V34(D), V35(D), V36(D), V37(D), V38(D), V39(D), V40(D), V41(D), V42(D), V43(D), V44(D), V45(D), V46(D), V47(D),
    V48(D), V49(D), V50(D), V51(D), V52(D), V53(D), V54(D), V55(D), V56(D), V57(D), V58(D), V59(D), V60(D), V61(D), V62(D), V63(D),
    V64(D), V65(D), V66(D), V67(D), V68(D), V69(D), V70(D), V71(D), V72(D), V73(D), V74(D), V75(D), V76(D), V77(D), V78(D), V79(D),
    V80(D), V81(D), V82(D), V83(D), V84(D), V85(D), V86(D), V87(D), V88(D), V89(D), V90(D), V91(D), V92(D), V93(D), V94(D), V95(D),
    V96(D), V97(D), V98(D), V99(D), V100(D), V101(D), V102(D), V103(D), V104(D), V105(D), V106(D), V107(D), V108(D), V109(D), V110(D), V111(D),
    V112(D), V113(D), V114(D), V115(D), V116(D), V117(D), V118(D), V119(D), V120(D), V121(D), V122(D), V123(D), V124(D), V125(D), V126(D), V127(D),
    V128(D), V129(D), V130(D), V131(D), V132(D), V133(D), V134(D), V135(D), V136(D), V137(D), V138(D), V139(D), V140(D), V141(D), V142(D), V143(D),
    V144(D), V145(D), V146(D), V147(D), V148(D), V149(D), V150(D), V151(D), V152(D), V153(D), V154(D), V155(D), V156(D), V157(D), V158(D), V159(D),
    V160(D), V161(D), V162(D), V163(D), V164(D), V165(D), V166(D), V167(D), V168(D), V169(D), V170(D), V171(D), V172(D), V173(D), V174(D), V175(D),
    V176(D), V177(D), V178(D), V179(D), V180(D), V181(D), V182(D), V183(D), V184(D), V185(D), V186(D), V187(D), V188(D), V189(D), V190(D), V191(D),
    V192(D), V193(D), V194(D), V195(D), V196(D), V197(D), V198(D), V199(D), V200(D), V201(D), V202(D), V203(D), V204(D), V205(D), V206(D), V207(D),
    V208(D), V209(D), V210(D), V211(D), V212(D), V213(D), V214(D), V215(D), V216(D), V217(D), V218(D), V219(D), V220(D), V221(D), V222(D), V223(D),
    V224(D), V225(D), V226(D), V227(D), V228(D), V229(D), V230(D), V231(D), V232(D), V233(D), V234(D), V235(D), V236(D), V237(D), V238(D), V239(D),
    V240(D), V241(D), V242(D), V243(D), V244(D), V245(D), V246(D), V247(D), V248(D), V249(D), V250(D), V251(D), V252(D), V253(D), V254(D), V255(D),
}
fn f(i: u8) -> E {
    if i > 2 {
        panic!("p")
    }
    E::V5(D(i))
}
fn main() {
    let r = std::panic::catch_unwind(|| {
        let a = f(1);
        let b = a;
        let v = vec![f(2), b];
        let c = f(3);
        drop(v);
        drop(c);
    });
    println!("{}", r.is_err());
    let r = std::panic::catch_unwind(|| {
        let a = f(1);
        if std::env::args().count() > 0 {
            let b = a;
            println!("b");
        }
        f(9);
    });
    println!("{}", r.is_err());
    let t = std::thread::spawn(move || {
        let a = f(0);
        let b = a;
        b
    });
    let e = t.join().unwrap();
    println!("j");
    let k = e;
}
