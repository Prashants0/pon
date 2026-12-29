fn bwt_encode(input: &[u8]) -> (Vec<u8>, usize) {
    let n = input.len();
    let mut indices: Vec<usize> = (0..n).collect();
    indices.sort_by(|&a, &b| {
        for k in 0..n {
            let ca = input[(a + k) % n];
            let cb = input[(b + k) % n];
            if ca != cb {
                return ca.cmp(&cb);
            }
        }
        a.cmp(&b)
    });
    let primary = indices.iter().position(|&idx| idx == 0).unwrap();
    let last_col = indices.iter().map(|&idx| input[(idx + n - 1) % n]).collect();
    (last_col, primary)
}

fn bwt_decode(last_col: &[u8], primary: usize) -> Vec<u8> {
    let n = last_col.len();
    let mut first: Vec<(u8, usize)> = last_col.iter().copied().enumerate().map(|(i, b)| (b, i)).collect();
    first.sort();
    let mut out = Vec::with_capacity(n);
    let mut idx = primary;
    for _ in 0..n {
        let (b, next) = first[idx];
        out.push(b);
        idx = next;
    }
    out
}

fn mtf_encode(data: &[u8]) -> Vec<u8> {
    let mut alphabet: Vec<u8> = (0..=255).collect();
    let mut out = Vec::with_capacity(data.len());
    for &b in data {
        let pos = alphabet.iter().position(|&x| x == b).unwrap();
        out.push(pos as u8);
        alphabet.remove(pos);
        alphabet.insert(0, b);
    }
    out
}

fn mtf_decode(data: &[u8]) -> Vec<u8> {
    let mut alphabet: Vec<u8> = (0..=255).collect();
    let mut out = Vec::with_capacity(data.len());
    for &pos in data {
        let idx = pos as usize;
        let b = alphabet.remove(idx);
        alphabet.insert(0, b);
        out.push(b);
    }
    out
}

fn rle_encode(data: &[u8]) -> Vec<(u8, usize)> {
    let mut runs = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let val = data[i];
        let mut count = 1;
        while i + count < data.len() && data[i + count] == val {
            count += 1;
        }
        runs.push((val, count));
        i += count;
    }
    runs
}

fn rle_decode(runs: &[(u8, usize)]) -> Vec<u8> {
    let mut out = Vec::new();
    for &(val, count) in runs {
        out.resize(out.len() + count, val);
    }
    out
}

fn main() {
    let samples = [
        "banana$banana$banana$",
        "mississippi_river_mississippi",
        "aaaaabbbbbcccccdddddaaaaa",
    ];
    for s in samples {
        let (bwt, primary) = bwt_encode(s.as_bytes());
        let mtf = mtf_encode(&bwt);
        let rle = rle_encode(&mtf);

        let inv_mtf = rle_decode(&rle);
        let inv_bwt = mtf_decode(&inv_mtf);
        let restored = bwt_decode(&inv_bwt, primary);
        assert_eq!(restored, s.as_bytes());
        let zeros = mtf.iter().filter(|&&x| x == 0).count();
        println!(
            "len={} primary={} mtf_zeros={} rle_runs={}",
            s.len(),
            primary,
            zeros,
            rle.len()
        );
    }
}
