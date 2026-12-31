// Fault (Low/Cost): `loop_reserve` (LOOP_GROWTH = 800) in `d96e488` is dumped
// unconditionally into `self.left` on the first loop callee (even when `weight <= self.left`),
// leaking 800 extra budget to subsequent calls (including non-loop calls). Combined with
// pre-existing `slot_arg` (`i.weight - i.memory`), one caller calling an unpromotable
// 64-element loop helper 300 times expands `__text` to 170,412 B (42,603 insns),
// up from 162,012 B (40,503 insns) on baseline S/multi/tovi.
// Place: crates/tovi_opt/src/inline.rs:247-253.
//
// How to see it:
//   tovi build --release --no-daemon x03.rs -o x03 && otool -l x03 | grep -A3 'sectname __text'

fn bb(x: u32) -> u32 {
    if x == 999999 { bb(x - 1) + bb(x - 2) } else { x }
}

fn copy_rot(s: &mut [u64; 64], n: u32) {
    for _ in 0..n {
        s[0] = s[1]; s[1] = s[2]; s[2] = s[3]; s[3] = s[4];
        s[4] = s[5]; s[5] = s[6]; s[6] = s[7]; s[7] = s[8];
        s[8] = s[9]; s[9] = s[10]; s[10] = s[11]; s[11] = s[12];
        s[12] = s[13]; s[13] = s[14]; s[14] = s[15]; s[15] = s[16];
        s[16] = s[17]; s[17] = s[18]; s[18] = s[19]; s[19] = s[20];
        s[20] = s[21]; s[21] = s[22]; s[22] = s[23]; s[23] = s[24];
        s[24] = s[25]; s[25] = s[26]; s[26] = s[27]; s[27] = s[28];
        s[28] = s[29]; s[29] = s[30]; s[30] = s[31]; s[31] = s[32];
        s[32] = s[33]; s[33] = s[34]; s[34] = s[35]; s[35] = s[36];
        s[36] = s[37]; s[37] = s[38]; s[38] = s[39]; s[39] = s[40];
        s[40] = s[41]; s[41] = s[42]; s[42] = s[43]; s[43] = s[44];
        s[44] = s[45]; s[45] = s[46]; s[46] = s[47]; s[47] = s[48];
        s[48] = s[49]; s[49] = s[50]; s[50] = s[51]; s[51] = s[52];
        s[52] = s[53]; s[53] = s[54]; s[54] = s[55]; s[55] = s[56];
        s[56] = s[57]; s[57] = s[58]; s[58] = s[59]; s[59] = s[60];
        s[60] = s[61]; s[61] = s[62]; s[62] = s[63]; s[63] = s[0];
    }
}

fn f(n: u32) -> u64 {
    let mut st = [1u64; 64];
    for j in 0..n {
        copy_rot(&mut st, j + 0); copy_rot(&mut st, j + 1); copy_rot(&mut st, j + 2); copy_rot(&mut st, j + 3);
        copy_rot(&mut st, j + 4); copy_rot(&mut st, j + 5); copy_rot(&mut st, j + 6); copy_rot(&mut st, j + 7);
        copy_rot(&mut st, j + 8); copy_rot(&mut st, j + 9); copy_rot(&mut st, j + 10); copy_rot(&mut st, j + 11);
        copy_rot(&mut st, j + 12); copy_rot(&mut st, j + 13); copy_rot(&mut st, j + 14); copy_rot(&mut st, j + 15);
        copy_rot(&mut st, j + 16); copy_rot(&mut st, j + 17); copy_rot(&mut st, j + 18); copy_rot(&mut st, j + 19);
        copy_rot(&mut st, j + 20); copy_rot(&mut st, j + 21); copy_rot(&mut st, j + 22); copy_rot(&mut st, j + 23);
        copy_rot(&mut st, j + 24); copy_rot(&mut st, j + 25); copy_rot(&mut st, j + 26); copy_rot(&mut st, j + 27);
        copy_rot(&mut st, j + 28); copy_rot(&mut st, j + 29); copy_rot(&mut st, j + 30); copy_rot(&mut st, j + 31);
        copy_rot(&mut st, j + 32); copy_rot(&mut st, j + 33); copy_rot(&mut st, j + 34); copy_rot(&mut st, j + 35);
        copy_rot(&mut st, j + 36); copy_rot(&mut st, j + 37); copy_rot(&mut st, j + 38); copy_rot(&mut st, j + 39);
        copy_rot(&mut st, j + 40); copy_rot(&mut st, j + 41); copy_rot(&mut st, j + 42); copy_rot(&mut st, j + 43);
        copy_rot(&mut st, j + 44); copy_rot(&mut st, j + 45); copy_rot(&mut st, j + 46); copy_rot(&mut st, j + 47);
        copy_rot(&mut st, j + 48); copy_rot(&mut st, j + 49); copy_rot(&mut st, j + 50); copy_rot(&mut st, j + 51);
        copy_rot(&mut st, j + 52); copy_rot(&mut st, j + 53); copy_rot(&mut st, j + 54); copy_rot(&mut st, j + 55);
        copy_rot(&mut st, j + 56); copy_rot(&mut st, j + 57); copy_rot(&mut st, j + 58); copy_rot(&mut st, j + 59);
        copy_rot(&mut st, j + 60); copy_rot(&mut st, j + 61); copy_rot(&mut st, j + 62); copy_rot(&mut st, j + 63);
        copy_rot(&mut st, j + 64); copy_rot(&mut st, j + 65); copy_rot(&mut st, j + 66); copy_rot(&mut st, j + 67);
        copy_rot(&mut st, j + 68); copy_rot(&mut st, j + 69); copy_rot(&mut st, j + 70); copy_rot(&mut st, j + 71);
        copy_rot(&mut st, j + 72); copy_rot(&mut st, j + 73); copy_rot(&mut st, j + 74); copy_rot(&mut st, j + 75);
        copy_rot(&mut st, j + 76); copy_rot(&mut st, j + 77); copy_rot(&mut st, j + 78); copy_rot(&mut st, j + 79);
        copy_rot(&mut st, j + 80); copy_rot(&mut st, j + 81); copy_rot(&mut st, j + 82); copy_rot(&mut st, j + 83);
        copy_rot(&mut st, j + 84); copy_rot(&mut st, j + 85); copy_rot(&mut st, j + 86); copy_rot(&mut st, j + 87);
        copy_rot(&mut st, j + 88); copy_rot(&mut st, j + 89); copy_rot(&mut st, j + 90); copy_rot(&mut st, j + 91);
        copy_rot(&mut st, j + 92); copy_rot(&mut st, j + 93); copy_rot(&mut st, j + 94); copy_rot(&mut st, j + 95);
        copy_rot(&mut st, j + 96); copy_rot(&mut st, j + 97); copy_rot(&mut st, j + 98); copy_rot(&mut st, j + 99);
        copy_rot(&mut st, j + 100); copy_rot(&mut st, j + 101); copy_rot(&mut st, j + 102); copy_rot(&mut st, j + 103);
        copy_rot(&mut st, j + 104); copy_rot(&mut st, j + 105); copy_rot(&mut st, j + 106); copy_rot(&mut st, j + 107);
        copy_rot(&mut st, j + 108); copy_rot(&mut st, j + 109); copy_rot(&mut st, j + 110); copy_rot(&mut st, j + 111);
        copy_rot(&mut st, j + 112); copy_rot(&mut st, j + 113); copy_rot(&mut st, j + 114); copy_rot(&mut st, j + 115);
        copy_rot(&mut st, j + 116); copy_rot(&mut st, j + 117); copy_rot(&mut st, j + 118); copy_rot(&mut st, j + 119);
        copy_rot(&mut st, j + 120); copy_rot(&mut st, j + 121); copy_rot(&mut st, j + 122); copy_rot(&mut st, j + 123);
        copy_rot(&mut st, j + 124); copy_rot(&mut st, j + 125); copy_rot(&mut st, j + 126); copy_rot(&mut st, j + 127);
        copy_rot(&mut st, j + 128); copy_rot(&mut st, j + 129); copy_rot(&mut st, j + 130); copy_rot(&mut st, j + 131);
        copy_rot(&mut st, j + 132); copy_rot(&mut st, j + 133); copy_rot(&mut st, j + 134); copy_rot(&mut st, j + 135);
        copy_rot(&mut st, j + 136); copy_rot(&mut st, j + 137); copy_rot(&mut st, j + 138); copy_rot(&mut st, j + 139);
        copy_rot(&mut st, j + 140); copy_rot(&mut st, j + 141); copy_rot(&mut st, j + 142); copy_rot(&mut st, j + 143);
        copy_rot(&mut st, j + 144); copy_rot(&mut st, j + 145); copy_rot(&mut st, j + 146); copy_rot(&mut st, j + 147);
        copy_rot(&mut st, j + 148); copy_rot(&mut st, j + 149); copy_rot(&mut st, j + 150); copy_rot(&mut st, j + 151);
        copy_rot(&mut st, j + 152); copy_rot(&mut st, j + 153); copy_rot(&mut st, j + 154); copy_rot(&mut st, j + 155);
        copy_rot(&mut st, j + 156); copy_rot(&mut st, j + 157); copy_rot(&mut st, j + 158); copy_rot(&mut st, j + 159);
        copy_rot(&mut st, j + 160); copy_rot(&mut st, j + 161); copy_rot(&mut st, j + 162); copy_rot(&mut st, j + 163);
        copy_rot(&mut st, j + 164); copy_rot(&mut st, j + 165); copy_rot(&mut st, j + 166); copy_rot(&mut st, j + 167);
        copy_rot(&mut st, j + 168); copy_rot(&mut st, j + 169); copy_rot(&mut st, j + 170); copy_rot(&mut st, j + 171);
        copy_rot(&mut st, j + 172); copy_rot(&mut st, j + 173); copy_rot(&mut st, j + 174); copy_rot(&mut st, j + 175);
        copy_rot(&mut st, j + 176); copy_rot(&mut st, j + 177); copy_rot(&mut st, j + 178); copy_rot(&mut st, j + 179);
        copy_rot(&mut st, j + 180); copy_rot(&mut st, j + 181); copy_rot(&mut st, j + 182); copy_rot(&mut st, j + 183);
        copy_rot(&mut st, j + 184); copy_rot(&mut st, j + 185); copy_rot(&mut st, j + 186); copy_rot(&mut st, j + 187);
        copy_rot(&mut st, j + 188); copy_rot(&mut st, j + 189); copy_rot(&mut st, j + 190); copy_rot(&mut st, j + 191);
        copy_rot(&mut st, j + 192); copy_rot(&mut st, j + 193); copy_rot(&mut st, j + 194); copy_rot(&mut st, j + 195);
        copy_rot(&mut st, j + 196); copy_rot(&mut st, j + 197); copy_rot(&mut st, j + 198); copy_rot(&mut st, j + 199);
        copy_rot(&mut st, j + 200); copy_rot(&mut st, j + 201); copy_rot(&mut st, j + 202); copy_rot(&mut st, j + 203);
        copy_rot(&mut st, j + 204); copy_rot(&mut st, j + 205); copy_rot(&mut st, j + 206); copy_rot(&mut st, j + 207);
        copy_rot(&mut st, j + 208); copy_rot(&mut st, j + 209); copy_rot(&mut st, j + 210); copy_rot(&mut st, j + 211);
        copy_rot(&mut st, j + 212); copy_rot(&mut st, j + 213); copy_rot(&mut st, j + 214); copy_rot(&mut st, j + 215);
        copy_rot(&mut st, j + 216); copy_rot(&mut st, j + 217); copy_rot(&mut st, j + 218); copy_rot(&mut st, j + 219);
        copy_rot(&mut st, j + 220); copy_rot(&mut st, j + 221); copy_rot(&mut st, j + 222); copy_rot(&mut st, j + 223);
        copy_rot(&mut st, j + 224); copy_rot(&mut st, j + 225); copy_rot(&mut st, j + 226); copy_rot(&mut st, j + 227);
        copy_rot(&mut st, j + 228); copy_rot(&mut st, j + 229); copy_rot(&mut st, j + 230); copy_rot(&mut st, j + 231);
        copy_rot(&mut st, j + 232); copy_rot(&mut st, j + 233); copy_rot(&mut st, j + 234); copy_rot(&mut st, j + 235);
        copy_rot(&mut st, j + 236); copy_rot(&mut st, j + 237); copy_rot(&mut st, j + 238); copy_rot(&mut st, j + 239);
        copy_rot(&mut st, j + 240); copy_rot(&mut st, j + 241); copy_rot(&mut st, j + 242); copy_rot(&mut st, j + 243);
        copy_rot(&mut st, j + 244); copy_rot(&mut st, j + 245); copy_rot(&mut st, j + 246); copy_rot(&mut st, j + 247);
        copy_rot(&mut st, j + 248); copy_rot(&mut st, j + 249); copy_rot(&mut st, j + 250); copy_rot(&mut st, j + 251);
        copy_rot(&mut st, j + 252); copy_rot(&mut st, j + 253); copy_rot(&mut st, j + 254); copy_rot(&mut st, j + 255);
        copy_rot(&mut st, j + 256); copy_rot(&mut st, j + 257); copy_rot(&mut st, j + 258); copy_rot(&mut st, j + 259);
        copy_rot(&mut st, j + 260); copy_rot(&mut st, j + 261); copy_rot(&mut st, j + 262); copy_rot(&mut st, j + 263);
        copy_rot(&mut st, j + 264); copy_rot(&mut st, j + 265); copy_rot(&mut st, j + 266); copy_rot(&mut st, j + 267);
        copy_rot(&mut st, j + 268); copy_rot(&mut st, j + 269); copy_rot(&mut st, j + 270); copy_rot(&mut st, j + 271);
        copy_rot(&mut st, j + 272); copy_rot(&mut st, j + 273); copy_rot(&mut st, j + 274); copy_rot(&mut st, j + 275);
        copy_rot(&mut st, j + 276); copy_rot(&mut st, j + 277); copy_rot(&mut st, j + 278); copy_rot(&mut st, j + 279);
        copy_rot(&mut st, j + 280); copy_rot(&mut st, j + 281); copy_rot(&mut st, j + 282); copy_rot(&mut st, j + 283);
        copy_rot(&mut st, j + 284); copy_rot(&mut st, j + 285); copy_rot(&mut st, j + 286); copy_rot(&mut st, j + 287);
        copy_rot(&mut st, j + 288); copy_rot(&mut st, j + 289); copy_rot(&mut st, j + 290); copy_rot(&mut st, j + 291);
        copy_rot(&mut st, j + 292); copy_rot(&mut st, j + 293); copy_rot(&mut st, j + 294); copy_rot(&mut st, j + 295);
        copy_rot(&mut st, j + 296); copy_rot(&mut st, j + 297); copy_rot(&mut st, j + 298); copy_rot(&mut st, j + 299);
    }
    st[0] ^ st[63]
}

fn main() {
    println!("{}", f(bb(2)));
}
