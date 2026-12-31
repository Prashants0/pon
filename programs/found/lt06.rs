// rustc (edition 2024, debug & -O): prints 7
// tovi65 (debug & --release): error[too-deep]: this is built from too many levels of other declarations (MAX_CHAIN = 64 in types.rs:155 refuses legal 64..250-deep direct struct chains)
struct S0(i32);
struct S1(S0); struct S2(S1); struct S3(S2); struct S4(S3); struct S5(S4); struct S6(S5); struct S7(S6); struct S8(S7);
struct S9(S8); struct S10(S9); struct S11(S10); struct S12(S11); struct S13(S12); struct S14(S13); struct S15(S14); struct S16(S15);
struct S17(S16); struct S18(S17); struct S19(S18); struct S20(S19); struct S21(S20); struct S22(S21); struct S23(S22); struct S24(S23);
struct S25(S24); struct S26(S25); struct S27(S26); struct S28(S27); struct S29(S28); struct S30(S29); struct S31(S30); struct S32(S31);
struct S33(S32); struct S34(S33); struct S35(S34); struct S36(S35); struct S37(S36); struct S38(S37); struct S39(S38); struct S40(S39);
struct S41(S40); struct S42(S41); struct S43(S42); struct S44(S43); struct S45(S44); struct S46(S45); struct S47(S46); struct S48(S47);
struct S49(S48); struct S50(S49); struct S51(S50); struct S52(S51); struct S53(S52); struct S54(S53); struct S55(S54); struct S56(S55);
struct S57(S56); struct S58(S57); struct S59(S58); struct S60(S59); struct S61(S60); struct S62(S61); struct S63(S62); struct S64(S63);

fn main() {
    let x = S64(S63(S62(S61(S60(S59(S58(S57(S56(S55(S54(S53(S52(S51(S50(S49(S48(S47(S46(S45(S44(S43(S42(S41(S40(S39(S38(S37(S36(S35(S34(S33(S32(S31(S30(S29(S28(S27(S26(S25(S24(S23(S22(S21(S20(S19(S18(S17(S16(S15(S14(S13(S12(S11(S10(S9(S8(S7(S6(S5(S4(S3(S2(S1(S0(7)))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))));
    println!("{}", x.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0);
}
