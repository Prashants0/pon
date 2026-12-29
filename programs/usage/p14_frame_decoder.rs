#[derive(Debug, PartialEq, Eq)]
enum DecodeState {
    Sync0,
    Sync1,
    LenHi,
    LenLo(u8),
    Payload { expected: usize, buf: Vec<u8> },
    CrcHi { payload: Vec<u8> },
    CrcLo { payload: Vec<u8>, crc_hi: u8 },
}

#[derive(Debug)]
enum FrameEvent {
    Frame(Vec<u8>),
    BadCrc { expected: u16, got: u16 },
    Oversize(usize),
}

fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn encode_frame(payload: &[u8]) -> Vec<u8> {
    let len = payload.len() as u16;
    let crc = crc16_ccitt(payload);
    let mut out = Vec::with_capacity(6 + payload.len());
    out.push(0xAA);
    out.push(0x55);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(payload);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

struct FrameDecoder {
    state: DecodeState,
    max_len: usize,
}

impl FrameDecoder {
    fn new(max_len: usize) -> Self {
        Self {
            state: DecodeState::Sync0,
            max_len,
        }
    }

    fn feed(&mut self, bytes: &[u8]) -> Vec<FrameEvent> {
        let mut events = Vec::new();
        for &b in bytes {
            let st = std::mem::replace(&mut self.state, DecodeState::Sync0);
            self.state = match st {
                DecodeState::Sync0 => {
                    if b == 0xAA { DecodeState::Sync1 } else { DecodeState::Sync0 }
                }
                DecodeState::Sync1 => {
                    if b == 0x55 {
                        DecodeState::LenHi
                    } else if b == 0xAA {
                        DecodeState::Sync1
                    } else {
                        DecodeState::Sync0
                    }
                }
                DecodeState::LenHi => DecodeState::LenLo(b),
                DecodeState::LenLo(hi) => {
                    let len = u16::from_be_bytes([hi, b]) as usize;
                    if len > self.max_len {
                        events.push(FrameEvent::Oversize(len));
                        DecodeState::Sync0
                    } else if len == 0 {
                        DecodeState::CrcHi { payload: Vec::new() }
                    } else {
                        DecodeState::Payload {
                            expected: len,
                            buf: Vec::with_capacity(len),
                        }
                    }
                }
                DecodeState::Payload { expected, mut buf } => {
                    buf.push(b);
                    if buf.len() == expected {
                        DecodeState::CrcHi { payload: buf }
                    } else {
                        DecodeState::Payload { expected, buf }
                    }
                }
                DecodeState::CrcHi { payload } => DecodeState::CrcLo { payload, crc_hi: b },
                DecodeState::CrcLo { payload, crc_hi } => {
                    let got = u16::from_be_bytes([crc_hi, b]);
                    let expected = crc16_ccitt(&payload);
                    if got == expected {
                        events.push(FrameEvent::Frame(payload));
                    } else {
                        events.push(FrameEvent::BadCrc { expected, got });
                    }
                    DecodeState::Sync0
                }
            };
        }
        events
    }
}

fn main() {
    let mut stream = vec![0x00, 0xAA, 0x11]; // noise
    stream.extend(encode_frame(b"HELLO"));
    let mut bad = encode_frame(b"WORLD");
    *bad.last_mut().unwrap() ^= 0xFF; // corrupt CRC
    stream.extend(bad);
    stream.extend(encode_frame(b""));
    stream.extend(encode_frame(b"PING:42"));

    let mut dec = FrameDecoder::new(64);
    for chunk in stream.chunks(3) {
        for ev in dec.feed(chunk) {
            match ev {
                FrameEvent::Frame(p) => {
                    println!("OK frame: {:?}", std::str::from_utf8(&p).unwrap());
                }
                FrameEvent::BadCrc { expected, got } => {
                    println!("BAD CRC expected={expected:#06x} got={got:#06x}");
                }
                FrameEvent::Oversize(n) => println!("OVERSIZE {n}"),
            }
        }
    }
}
