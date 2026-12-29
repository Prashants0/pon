use std::slice;
use std::str;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Packet {
    tag: String,
    payload: Vec<u8>,
    values: Vec<i32>,
}

fn parse_header(line: &str) -> Option<(String, &str)> {
    let trimmed = line.trim_ascii();
    if trimmed.is_empty() || !trimmed.is_ascii() {
        return None;
    }
    let mut parts = trimmed.split_ascii_whitespace();
    let raw_tag = parts.next()?;
    let mut tag = raw_tag.to_string();
    tag.make_ascii_lowercase();
    let rest = trimmed.strip_prefix(raw_tag)?.trim_ascii_start();
    Some((tag, rest))
}

fn parse_numbers(text: &str) -> Vec<i32> {
    let mut nums = Vec::new();
    for piece in text.rsplit_terminator(',') {
        if let Ok(v) = piece.trim_ascii().parse::<i32>() {
            nums.push(v);
        }
    }
    nums.reverse();
    nums
}

fn safe_preview(text: &str, max_bytes: usize) -> String {
    let cut = text.floor_char_boundary(max_bytes);
    let head = match text.split_at_checked(cut) {
        Some((a, _)) => a,
        None => text,
    };
    let mut out = String::new();
    for ch in head.escape_default() {
        out.push(ch);
    }
    out
}

fn checksum_blocks(bytes: &[u8], width: usize) -> (Vec<u32>, Vec<u8>) {
    let chunks: slice::ChunksExact<'_, u8> = bytes.chunks_exact(width);
    let rem = chunks.remainder().to_vec();
    let mut sums = Vec::new();
    for block in chunks {
        let mut s = 0u32;
        for &b in block {
            s += b as u32;
        }
        sums.push(s);
    }
    (sums, rem)
}

fn split_frames(raw: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for frame in raw.split(|&b| b == 0) {
        let clean = frame.trim_ascii();
        if !clean.is_empty() {
            out.push(clean.to_ascii_lowercase());
        }
    }
    out
}

fn median_value(values: &[i32]) -> Option<i32> {
    if values.is_empty() {
        return None;
    }
    let mut copy = values.to_vec();
    let mid_idx = copy.len() / 2;
    let (_, mid, _) = copy.select_nth_unstable(mid_idx);
    Some(*mid)
}

fn rewrite_series(values: &mut Vec<i32>) -> (Vec<i32>, Vec<i32>) {
    let negatives: Vec<i32> = values.extract_if(.., |x| *x < 0).collect();
    while values.pop_if(|x| *x > 1000).is_some() {}
    let mut replaced = Vec::new();
    if values.len() >= 3 {
        replaced = values.splice(1..3, [50, 60]).collect();
    }
    if values.len() >= 2 {
        values.extend_from_within(0..2);
    }
    (negatives, replaced)
}

fn process_log(input: &str) -> Vec<Packet> {
    let mut packets = Vec::new();
    for line in input.lines() {
        let Some((tag, body)) = parse_header(line) else {
            continue;
        };
        let values = parse_numbers(body);
        let payload = body.as_bytes().trim_ascii().to_vec();
        packets.push(Packet { tag, payload, values });
    }
    packets
}

fn main() {
    let log = "  TEMP   12, -4, 19, 15, 22, 1200,\n  LOAD   4, 9, 2, 8, 5,\n  SKIP   café\n  PING   7, 3, 11,";
    let mut packets = process_log(log);
    println!("packets={}", packets.len());

    for pkt in &mut packets {
        let med = median_value(&pkt.values);
        let (neg, rep) = rewrite_series(&mut pkt.values);
        let (sums, rem) = checksum_blocks(&pkt.payload, 4);
        println!(
            "{}: med={:?} neg={:?} rep={:?} final={:?} blocks={} rem={}",
            pkt.tag,
            med,
            neg,
            rep,
            pkt.values,
            sums.len(),
            rem.escape_ascii()
        );
    }

    let raw_stream = b"  Alpha \x00\tBETA\r\n\x00  Gamma  ";
    let frames = split_frames(raw_stream);
    for (i, f) in frames.iter().enumerate() {
        let text = String::from_utf8_lossy_owned(f.clone());
        println!("frame {i}: {text}");
    }

    let note = "hi\t\"é🦀\"!";
    println!(
        "preview={} debug={} rmatches={:?}",
        safe_preview(note, 7),
        note.escape_debug(),
        "a=1;b=2;c=3".rmatches('=').count()
    );

    let mut left = [1, 2, 3];
    let mut right = [10, 20, 30];
    left.swap_with_slice(&mut right);
    let stripped = right.strip_prefix(&[1]).and_then(|s| s.strip_suffix(&[3]));
    println!("swapped={:?}/{:?} mid={:?}", left, right, stripped);

    let words: str::SplitAsciiWhitespace<'_> = "one  two\tthree".split_ascii_whitespace();
    let rev_words: Vec<_> = words.rev().collect();
    println!("rev_words={:?}", rev_words);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_numbers() {
        let (tag, body) = parse_header("  CPU  10, 20, 30, ").unwrap();
        assert_eq!(tag, "cpu");
        assert_eq!(parse_numbers(body), vec![10, 20, 30]);
        assert!(parse_header("  non-ascii é ").is_none());
    }

    #[test]
    fn char_boundaries_and_escapes() {
        let s = "aé🦀";
        assert_eq!(s.floor_char_boundary(2), 1);
        assert_eq!(s.ceil_char_boundary(2), 3);
        assert_eq!(s.split_at_checked(2), None);
        assert_eq!(s.split_at_checked(3), Some(("aé", "🦀")));
        assert_eq!(safe_preview("a\té", 3), "a\\t");
    }

    #[test]
    fn chunks_and_splits_mut() {
        let mut buf = [1, 0, 2, 0, 3, 4];
        let mut rce = buf.rchunks_exact_mut(2);
        rce.next().unwrap()[0] = 30;
        assert_eq!(rce.into_remainder().len(), 0);
        let parts: Vec<_> = buf.split_inclusive(|&x| x == 0).collect();
        assert_eq!(parts, vec![&[1, 0][..], &[2, 0][..], &[30, 4][..]]);
    }

    #[test]
    fn vec_edits_and_median() {
        let mut nums = vec![9, -1, 4, 2, 2000];
        assert_eq!(median_value(&nums), Some(4));
        let (neg, rep) = rewrite_series(&mut nums);
        assert_eq!(neg, vec![-1]);
        assert_eq!(rep, vec![4, 2]);
        assert_eq!(nums, vec![9, 50, 60, 9, 50]);
    }
}
