//! Kucuk PNG yazici (RGBA 8 bit). macroquad'in `export_png`'si resmi dikeyde
//! cevirir (ekran goruntusu icin) ve hata olursa programi durdurur (panic);
//! editor dosyalari bununla yazilir. Sikistirma: sabit Huffman'li deflate +
//! basit LZ77 (piksel cizimlerinde tekrar eden pikseller iyi sikisir).

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const WINDOW: usize = 32 * 1024;
const MAX_MATCH: usize = 258;

struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    bits: u32,
}

impl BitWriter {
    /// `n` bit, en dusuk bit once (deflate'in normal bit sirasi)
    fn put(&mut self, value: u32, n: u32) {
        self.acc |= value << self.bits;
        self.bits += n;
        while self.bits >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }

    /// Huffman kodu: en yuksek bit once yazilir
    fn put_code(&mut self, code: u32, n: u32) {
        let mut rev = 0;
        for i in 0..n {
            rev |= ((code >> i) & 1) << (n - 1 - i);
        }
        self.put(rev, n);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

/// Sabit Huffman tablosunda harf / uzunluk sembolu
fn put_litlen(w: &mut BitWriter, sym: u32) {
    match sym {
        0..=143 => w.put_code(0x30 + sym, 8),
        144..=255 => w.put_code(0x190 + sym - 144, 9),
        256..=279 => w.put_code(sym - 256, 7),
        _ => w.put_code(0xC0 + sym - 280, 8),
    }
}

fn put_match(w: &mut BitWriter, len: usize, dist: usize) {
    let li = LEN_BASE.iter().rposition(|&b| b as usize <= len).unwrap_or(0);
    put_litlen(w, 257 + li as u32);
    w.put((len - LEN_BASE[li] as usize) as u32, LEN_EXTRA[li] as u32);
    let di = DIST_BASE.iter().rposition(|&b| b as usize <= dist).unwrap_or(0);
    w.put_code(di as u32, 5);
    w.put((dist - DIST_BASE[di] as usize) as u32, DIST_EXTRA[di] as u32);
}

fn match_len(data: &[u8], a: usize, b: usize) -> usize {
    let max = (data.len() - b).min(MAX_MATCH);
    let mut n = 0;
    while n < max && data[a + n] == data[b + n] {
        n += 1;
    }
    n
}

/// Tek blokluk deflate (sabit Huffman). `hint`: denenecek ek uzakliklar
/// (or. bir piksel = 4, bir satir).
fn deflate(data: &[u8], hints: &[usize]) -> Vec<u8> {
    let mut w = BitWriter { out: Vec::with_capacity(data.len() / 4 + 16), acc: 0, bits: 0 };
    w.put(1, 1); // son blok
    w.put(1, 2); // sabit Huffman
    const HASH: usize = 1 << 14;
    let mut head = vec![usize::MAX; HASH];
    let hash = |i: usize| -> usize {
        let v = (data[i] as usize) | (data[i + 1] as usize) << 8 | (data[i + 2] as usize) << 16;
        (v.wrapping_mul(2_654_435_761)) >> 7 & (HASH - 1)
    };
    let mut i = 0;
    while i < data.len() {
        let mut best = (0usize, 0usize);
        if i + 3 <= data.len() {
            let h = hash(i);
            let mut cands = [usize::MAX; 4];
            cands[0] = head[h];
            for (k, &d) in hints.iter().take(3).enumerate() {
                if d <= i {
                    cands[k + 1] = i - d;
                }
            }
            for c in cands {
                if c == usize::MAX || c >= i || i - c > WINDOW {
                    continue;
                }
                let len = match_len(data, c, i);
                if len > best.0 {
                    best = (len, i - c);
                }
            }
            head[h] = i;
        }
        if best.0 >= 3 {
            put_match(&mut w, best.0, best.1);
            for j in i + 1..(i + best.0).min(data.len().saturating_sub(2)) {
                head[hash(j)] = j;
            }
            i += best.0;
        } else {
            put_litlen(&mut w, data[i] as u32);
            i += 1;
        }
    }
    put_litlen(&mut w, 256);
    w.finish()
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for part in parts {
        for &byte in *part {
            crc ^= byte as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
}

/// RGBA pikselleri (ust satir once) PNG baytlarina cevirir
pub fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let row = width as usize * 4;
    if width == 0 || height == 0 || rgba.len() != row * height as usize {
        return None;
    }
    // Her satirin basinda filtre bayti 0 (filtre yok)
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgba.chunks_exact(row) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut z = vec![0x78, 0x01];
    z.extend(deflate(&raw, &[4, row + 1, row + 5]));
    z.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bit, RGBA
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use macroquad::prelude::{Image, ImageFormat};

    fn decode(bytes: &[u8]) -> Image {
        Image::from_file_with_format(bytes, Some(ImageFormat::Png)).expect("gecerli png")
    }

    #[test]
    fn encoded_png_decodes_to_same_pixels() {
        // Duz renk, desen ve gurultu: eslesme ve harf yollarinin hepsi
        let (w, h) = (48u32, 64u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut seed = 12345u32;
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let c = if y < 16 {
                    [200, 30, 30, 255]
                } else if y < 40 {
                    [(x * 5) as u8, (y * 3) as u8, ((x ^ y) * 7) as u8, if x % 3 == 0 { 0 } else { 255 }]
                } else {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    seed.to_le_bytes()
                };
                px[i..i + 4].copy_from_slice(&c);
            }
        }
        let png = encode_rgba(w, h, &px).unwrap();
        let img = decode(&png);
        assert_eq!((img.width as u32, img.height as u32), (w, h));
        assert_eq!(img.bytes, px);
        // Duz renkli resim gercekten sikisir
        let flat = vec![7u8; (w * h * 4) as usize];
        let small = encode_rgba(w, h, &flat).unwrap();
        assert!(small.len() < 400, "{}", small.len());
        assert_eq!(decode(&small).bytes, flat);
        // Uzun eslesmeler (258'den buyuk) ve tek piksel
        let one = encode_rgba(1, 1, &[1, 2, 3, 4]).unwrap();
        assert_eq!(decode(&one).bytes, vec![1, 2, 3, 4]);
        assert!(encode_rgba(2, 2, &[0; 3]).is_none());
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(crc32(&[b"123456789"]), 0xCBF4_3926);
    }
}
