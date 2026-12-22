//! Minimal WAV reading and writing for offline renders and tests.
//! Reads 16/24/32-bit PCM and 32-bit float; writes 24-bit PCM.

use std::io::{self, Read, Write};

/// Planar audio: one `Vec` per channel.
pub struct Audio {
    pub rate: u32,
    pub channels: Vec<Vec<f32>>,
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

pub fn read(mut r: impl Read) -> io::Result<Audio> {
    let mut buf = Vec::new();
    r.read_to_end(&mut buf)?;
    if buf.len() < 12 || &buf[0..4] != b"RIFF" || &buf[8..12] != b"WAVE" {
        return Err(bad("not a RIFF/WAVE file"));
    }
    let u16_at = |i: usize| u16::from_le_bytes([buf[i], buf[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]);
    let mut pos = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    while pos + 8 <= buf.len() {
        let id = &buf[pos..pos + 4];
        let len = u32_at(pos + 4) as usize;
        let body = pos + 8;
        let end = (body + len).min(buf.len());
        if id == b"fmt " {
            if len < 16 {
                return Err(bad("short fmt chunk"));
            }
            let mut tag = u16_at(body);
            if tag == 0xFFFE && len >= 26 {
                tag = u16_at(body + 24); // WAVE_FORMAT_EXTENSIBLE sub-format
            }
            fmt = Some((tag, u16_at(body + 2), u32_at(body + 4), u16_at(body + 14)));
        } else if id == b"data" {
            let (tag, ch, rate, bits) = fmt.ok_or_else(|| bad("data before fmt"))?;
            let ch = ch.max(1) as usize;
            let bytes = (bits / 8) as usize;
            if bytes == 0 {
                return Err(bad("zero bit depth"));
            }
            let frames = (end - body) / (bytes * ch);
            let mut out = vec![Vec::with_capacity(frames); ch];
            for f in 0..frames {
                for (c, o) in out.iter_mut().enumerate() {
                    let i = body + (f * ch + c) * bytes;
                    let v = match (tag, bits) {
                        (1, 16) => i16::from_le_bytes([buf[i], buf[i + 1]]) as f32 / 32768.0,
                        (1, 24) => {
                            let s = i32::from_le_bytes([0, buf[i], buf[i + 1], buf[i + 2]]) >> 8;
                            s as f32 / 8_388_608.0
                        }
                        (1, 32) => i32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]) as f32 / 2_147_483_648.0,
                        (3, 32) => f32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]),
                        _ => return Err(bad("unsupported sample format")),
                    };
                    o.push(v);
                }
            }
            return Ok(Audio { rate, channels: out });
        }
        pos = body + len + (len & 1);
    }
    Err(bad("no data chunk"))
}

pub fn write(mut w: impl Write, a: &Audio) -> io::Result<()> {
    let ch = a.channels.len().max(1);
    let frames = a.channels.first().map_or(0, |c| c.len());
    let data_len = (frames * ch * 3) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(ch as u16).to_le_bytes());
    out.extend_from_slice(&a.rate.to_le_bytes());
    out.extend_from_slice(&(a.rate * ch as u32 * 3).to_le_bytes());
    out.extend_from_slice(&((ch * 3) as u16).to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for f in 0..frames {
        for c in &a.channels {
            let v = (c[f].clamp(-1.0, 1.0) as f64 * 8_388_607.0).round() as i32;
            out.extend_from_slice(&v.to_le_bytes()[0..3]);
        }
    }
    w.write_all(&out)
}
