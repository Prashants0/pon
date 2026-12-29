//! SHA-256, using the ARM SHA-2 instructions when the CPU has them.

pub type Digest = [u8; 32];

const H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

#[rustfmt::skip]
static K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

type State = [u32; 8];

pub fn digest(data: &[u8]) -> Digest {
    digest_with(data, compress::<1>)
}

/// The same result without special instructions; public so that tests can compare them.
pub fn digest_portable(data: &[u8]) -> Digest {
    digest_with(data, compress_portable)
}

fn digest_with(data: &[u8], compress: fn(&mut [State; 1], [&[u8]; 1])) -> Digest {
    let mut state = [H0];
    let full = data.len() & !63;
    compress(&mut state, [&data[..full]]);
    let rest = &data[full..];
    let mut tail = [0u8; 128];
    tail[..rest.len()].copy_from_slice(rest);
    tail[rest.len()] = 0x80;
    let end = if rest.len() < 56 { 64 } else { 128 };
    tail[end - 8..end].copy_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    compress(&mut state, [&tail[..end]]);
    to_bytes(&state[0])
}

/// Hash each `page`-byte piece of `data` (the last may be shorter) into
/// consecutive 32-byte entries of `out`. `page` is a multiple of 64.
///
/// Several pages are hashed side by side: each SHA-2 instruction waits for the
/// previous one of its own page, so interleaving fills the idle slots. Two
/// pages keep an M4 fully busy; more gain nothing.
pub fn hash_pages(data: &[u8], page: usize, out: &mut [u8]) {
    const LANES: usize = 2;
    assert!(page > 0 && page % 64 == 0);
    assert_eq!(out.len(), data.len().div_ceil(page) * 32);
    let mut pad = [0u8; 64];
    pad[0] = 0x80;
    pad[56..].copy_from_slice(&(page as u64 * 8).to_be_bytes());

    let mut groups = data.chunks_exact(page * LANES);
    let mut outs = out.chunks_exact_mut(32 * LANES);
    for (group, out) in (&mut groups).zip(&mut outs) {
        let mut state = [H0; LANES];
        compress::<LANES>(&mut state, std::array::from_fn(|i| &group[i * page..(i + 1) * page]));
        compress::<LANES>(&mut state, [&pad; LANES]);
        for (s, o) in state.iter().zip(out.chunks_exact_mut(32)) {
            o.copy_from_slice(&to_bytes(s));
        }
    }
    let done = data.len() - groups.remainder().len();
    for (piece, o) in data[done..].chunks(page).zip(out[done / page * 32..].chunks_exact_mut(32)) {
        o.copy_from_slice(&digest(piece));
    }
}

fn to_bytes(state: &State) -> Digest {
    let mut out = [0; 32];
    for (o, w) in out.chunks_exact_mut(4).zip(state) {
        o.copy_from_slice(&w.to_be_bytes());
    }
    out
}

/// Feed whole 64-byte blocks to N independent states. All inputs have equal length.
fn compress<const N: usize>(states: &mut [State; N], data: [&[u8]; N]) {
    #[cfg(target_arch = "aarch64")]
    if std::arch::is_aarch64_feature_detected!("sha2") {
        assert!(data.iter().all(|d| d.len() == data[0].len() && d.len() % 64 == 0));
        // SAFETY: the CPU has the instructions, and the lengths were just checked.
        unsafe { compress_arm(states, data.map(|d| d.as_ptr()), data[0].len() / 64) };
        return;
    }
    for (s, d) in states.iter_mut().zip(data) {
        compress_portable(std::array::from_mut(s), [d]);
    }
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon,sha2")]
unsafe fn compress_arm<const N: usize>(states: &mut [State; N], data: [*const u8; N], blocks: usize) {
    use std::arch::aarch64::*;
    // SAFETY: every load stays within `blocks * 64` bytes of its pointer, or within K or a state.
    unsafe {
        let zero = vdupq_n_u32(0);
        let mut abcd = [zero; N];
        let mut efgh = [zero; N];
        for l in 0..N {
            abcd[l] = vld1q_u32(states[l].as_ptr());
            efgh[l] = vld1q_u32(states[l].as_ptr().add(4));
        }
        for b in 0..blocks {
            let (abcd0, efgh0) = (abcd, efgh);
            let mut m = [[zero; 4]; N];
            for l in 0..N {
                for i in 0..4 {
                    m[l][i] = vreinterpretq_u32_u8(vrev32q_u8(vld1q_u8(data[l].add(b * 64 + i * 16))));
                }
            }
            macro_rules! four_rounds {
                ($($i:literal)*) => {$(
                    let k = vld1q_u32(K.as_ptr().add($i * 4));
                    for l in 0..N {
                        let w = m[l][$i % 4];
                        let wk = vaddq_u32(w, k);
                        if $i < 12 {
                            m[l][$i % 4] = vsha256su1q_u32(
                                vsha256su0q_u32(w, m[l][($i + 1) % 4]),
                                m[l][($i + 2) % 4],
                                m[l][($i + 3) % 4],
                            );
                        }
                        let old = abcd[l];
                        abcd[l] = vsha256hq_u32(old, efgh[l], wk);
                        efgh[l] = vsha256h2q_u32(efgh[l], old, wk);
                    }
                )*};
            }
            four_rounds!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
            for l in 0..N {
                abcd[l] = vaddq_u32(abcd[l], abcd0[l]);
                efgh[l] = vaddq_u32(efgh[l], efgh0[l]);
            }
        }
        for l in 0..N {
            vst1q_u32(states[l].as_mut_ptr(), abcd[l]);
            vst1q_u32(states[l].as_mut_ptr().add(4), efgh[l]);
        }
    }
}

fn compress_portable(states: &mut [State; 1], data: [&[u8]; 1]) {
    let state = &mut states[0];
    for block in data[0].chunks_exact(64) {
        let mut w = [0u32; 64];
        for (w, b) in w.iter_mut().zip(block.chunks_exact(4)) {
            *w = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let (x, y) = (w[i - 15], w[i - 2]);
            let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(d: Digest) -> String {
        d.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn published_vectors() {
        let million = vec![b'a'; 1_000_000];
        let cases: [(&[u8], &str); 4] = [
            (b"", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
            (b"abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
            (
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
            (&million, "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"),
        ];
        for (data, want) in cases {
            assert_eq!(hex(digest(data)), want);
            assert_eq!(hex(digest_portable(data)), want);
        }
    }

    #[test]
    fn hardware_and_portable_agree_at_every_length() {
        let data: Vec<u8> = (0..400u32).map(|i| (i * 7 + i / 3) as u8).collect();
        for n in 0..data.len() {
            assert_eq!(digest(&data[..n]), digest_portable(&data[..n]), "length {n}");
        }
    }

    #[test]
    fn pages_match_single_digests() {
        let data: Vec<u8> = (0..4096u32 * 11 + 77).map(|i| (i ^ (i >> 7)) as u8).collect();
        for n in [0, 1, 4095, 4096, 4097, 4096 * 2, 4096 * 7 + 5, 4096 * 8, data.len()] {
            let mut out = vec![0; n.div_ceil(4096) * 32];
            hash_pages(&data[..n], 4096, &mut out);
            for (piece, got) in data[..n].chunks(4096).zip(out.chunks(32)) {
                assert_eq!(got, digest_portable(piece));
            }
        }
    }
}
