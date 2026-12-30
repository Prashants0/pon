// An enum whose numbers are all taken cannot say itself that it is gone.
#[derive(Debug)]
struct D(u8);
impl Drop for D {
    fn drop(&mut self) { println!("d{}", self.0) }
}
enum E {
    V0(D, D), V1(D, String), V2(D, D), V3(D, String), V4(D, D), V5(D, String), V6(D, D), V7(D, String), V8(D, D), V9(D, String), V10(D, D), V11(D, String), V12(D, D), V13(D, String), V14(D, D), V15(D, String),
    V16(D, D), V17(D, String), V18(D, D), V19(D, String), V20(D, D), V21(D, String), V22(D, D), V23(D, String), V24(D, D), V25(D, String), V26(D, D), V27(D, String), V28(D, D), V29(D, String), V30(D, D), V31(D, String),
    V32(D, D), V33(D, String), V34(D, D), V35(D, String), V36(D, D), V37(D, String), V38(D, D), V39(D, String), V40(D, D), V41(D, String), V42(D, D), V43(D, String), V44(D, D), V45(D, String), V46(D, D), V47(D, String),
    V48(D, D), V49(D, String), V50(D, D), V51(D, String), V52(D, D), V53(D, String), V54(D, D), V55(D, String), V56(D, D), V57(D, String), V58(D, D), V59(D, String), V60(D, D), V61(D, String), V62(D, D), V63(D, String),
    V64(D, D), V65(D, String), V66(D, D), V67(D, String), V68(D, D), V69(D, String), V70(D, D), V71(D, String), V72(D, D), V73(D, String), V74(D, D), V75(D, String), V76(D, D), V77(D, String), V78(D, D), V79(D, String),
    V80(D, D), V81(D, String), V82(D, D), V83(D, String), V84(D, D), V85(D, String), V86(D, D), V87(D, String), V88(D, D), V89(D, String), V90(D, D), V91(D, String), V92(D, D), V93(D, String), V94(D, D), V95(D, String),
    V96(D, D), V97(D, String), V98(D, D), V99(D, String), V100(D, D), V101(D, String), V102(D, D), V103(D, String), V104(D, D), V105(D, String), V106(D, D), V107(D, String), V108(D, D), V109(D, String), V110(D, D), V111(D, String),
    V112(D, D), V113(D, String), V114(D, D), V115(D, String), V116(D, D), V117(D, String), V118(D, D), V119(D, String), V120(D, D), V121(D, String), V122(D, D), V123(D, String), V124(D, D), V125(D, String), V126(D, D), V127(D, String),
    V128(D, D), V129(D, String), V130(D, D), V131(D, String), V132(D, D), V133(D, String), V134(D, D), V135(D, String), V136(D, D), V137(D, String), V138(D, D), V139(D, String), V140(D, D), V141(D, String), V142(D, D), V143(D, String),
    V144(D, D), V145(D, String), V146(D, D), V147(D, String), V148(D, D), V149(D, String), V150(D, D), V151(D, String), V152(D, D), V153(D, String), V154(D, D), V155(D, String), V156(D, D), V157(D, String), V158(D, D), V159(D, String),
    V160(D, D), V161(D, String), V162(D, D), V163(D, String), V164(D, D), V165(D, String), V166(D, D), V167(D, String), V168(D, D), V169(D, String), V170(D, D), V171(D, String), V172(D, D), V173(D, String), V174(D, D), V175(D, String),
    V176(D, D), V177(D, String), V178(D, D), V179(D, String), V180(D, D), V181(D, String), V182(D, D), V183(D, String), V184(D, D), V185(D, String), V186(D, D), V187(D, String), V188(D, D), V189(D, String), V190(D, D), V191(D, String),
    V192(D, D), V193(D, String), V194(D, D), V195(D, String), V196(D, D), V197(D, String), V198(D, D), V199(D, String), V200(D, D), V201(D, String), V202(D, D), V203(D, String), V204(D, D), V205(D, String), V206(D, D), V207(D, String),
    V208(D, D), V209(D, String), V210(D, D), V211(D, String), V212(D, D), V213(D, String), V214(D, D), V215(D, String), V216(D, D), V217(D, String), V218(D, D), V219(D, String), V220(D, D), V221(D, String), V222(D, D), V223(D, String),
    V224(D, D), V225(D, String), V226(D, D), V227(D, String), V228(D, D), V229(D, String), V230(D, D), V231(D, String), V232(D, D), V233(D, String), V234(D, D), V235(D, String), V236(D, D), V237(D, String), V238(D, D), V239(D, String),
    V240(D, D), V241(D, String), V242(D, D), V243(D, String), V244(D, D), V245(D, String), V246(D, D), V247(D, String), V248(D, D), V249(D, String), V250(D, D), V251(D, String), V252(D, D), V253(D, String), V254(D, D), V255(D, String),
}
fn go(c: u8) {
    let e = if c % 2 == 0 { E::V2(D(1), D(2)) } else { E::V3(D(3), "s".into()) };
    if c < 2 {
        match e {
            E::V2(d, _) => println!("t {}", d.0),
            E::V3(d, _) => println!("u {}", d.0),
            _ => {}
        }
    }
    println!("end");
}
fn main() {
    for i in 0..4 {
        go(i)
    }
}
