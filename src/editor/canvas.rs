//! Editorun tuvali: blogun 3 x 4 hucrelik acinimi (bkz.
//! resource_packs::block_net). Tuval dosyadaki resmin AYNISIDIR: kaydederken
//! oldugu gibi yazilir, oyun onu block_net::split_faces ile yuzlere ayirir.
//! Bos (kose) hucreler her zaman saydam kalir; boyama sadece alti yuz
//! hucresinde olur.
//!
//! Duz resim (esya simgesi, arayuz parcasi): `flat` doluysa tuval tek parca
//! W x H resimdir; butun resim tek "yuz" (ON) sayilir, ayni araclar calisir.
use crate::resource_packs::block_net::{face_for_dir, NetFace, DIR_COUNT};
use macroquad::prelude::Image;

/// Piksel rengi (RGBA bayt)
pub type Rgba = [u8; 4];
pub const CLEAR: Rgba = [0, 0, 0, 0];

/// Yuzler, ekrandaki sirayla (acinimda yukaridan asagi, soldan saga)
pub const FACES: [NetFace; 6] = [
    NetFace::Up,
    NetFace::Left,
    NetFace::Front,
    NetFace::Right,
    NetFace::Back,
    NetFace::Down,
];

/// Yuzun Turkce adi
pub fn face_label(face: NetFace) -> &'static str {
    match face {
        NetFace::Up => "Üst",
        NetFace::Left => "Sol",
        NetFace::Front => "Ön",
        NetFace::Right => "Sağ",
        NetFace::Back => "Arka",
        NetFace::Down => "Alt",
    }
}

/// Kullanicinin sablonundaki yuz renkleri (cerceve / etiket)
pub fn face_key_color(face: NetFace) -> Rgba {
    match face {
        NetFace::Up => [255, 128, 128, 255],   // acik kirmizi
        NetFace::Front => [150, 20, 20, 255],  // koyu kirmizi
        NetFace::Back => [30, 40, 150, 255],   // koyu mavi
        NetFace::Down => [128, 192, 255, 255], // acik mavi
        NetFace::Right => [40, 190, 60, 255],  // yesil
        NetFace::Left => [250, 230, 40, 255],  // sari
    }
}

/// Editorde secilebilen hucre boylari
pub const CELL_SIZES: [u32; 3] = [16, 32, 64];
/// Okunan dosyanin hucre boyu bundan buyukse kucultulur (dosya siniri 3N <= 1024)
pub const MAX_CELL: u32 = 256;
/// Duz resmin en buyuk kenari (arayuz parcalarinin yukleyici siniri)
pub const MAX_FLAT: u32 = 512;

#[derive(Clone, PartialEq, Debug)]
pub struct NetCanvas {
    /// Hucre boyu (N)
    pub n: u32,
    /// 3N x 4N RGBA, satir satir (ust satir once); duz resimde W x H
    pub px: Vec<u8>,
    /// Duz resim: (W, H). None: blok acinimi
    pub flat: Option<(u32, u32)>,
}

impl NetCanvas {
    /// Tamamen saydam tuval
    pub fn new(n: u32) -> NetCanvas {
        let n = n.clamp(1, MAX_CELL);
        NetCanvas { n, px: vec![0; (3 * n * 4 * n * 4) as usize], flat: None }
    }

    /// Tamamen saydam duz resim (W x H)
    pub fn new_flat(w: u32, h: u32) -> NetCanvas {
        let (w, h) = (w.clamp(1, MAX_FLAT), h.clamp(1, MAX_FLAT));
        NetCanvas { n: w.max(h), px: vec![0; (w * h * 4) as usize], flat: Some((w, h)) }
    }

    /// RGBA baytlardan duz resim; boyu sinirdan buyukse kucultulur
    pub fn flat_from(w: u32, h: u32, bytes: &[u8]) -> NetCanvas {
        if w == 0 || h == 0 || bytes.len() != (w * h * 4) as usize {
            return NetCanvas::new_flat(16, 16);
        }
        let mut out = NetCanvas::new_flat(w, h);
        let (nw, nh) = out.flat.unwrap_or((w, h));
        out.px = if (nw, nh) == (w, h) { bytes.to_vec() } else { resample(bytes, w, h, nw, nh) };
        out
    }

    pub fn is_flat(&self) -> bool {
        self.flat.is_some()
    }

    pub fn width(&self) -> u32 {
        self.flat.map_or(3 * self.n, |f| f.0)
    }

    pub fn height(&self) -> u32 {
        self.flat.map_or(4 * self.n, |f| f.1)
    }

    /// Bir yuzun boyu: acinimda N x N, duz resimde butun resim
    pub fn face_size(&self) -> (u32, u32) {
        self.flat.unwrap_or((self.n, self.n))
    }

    /// Pikselin yuzu; bos hucre ya da tuval disi None (duz resimde hep ON)
    pub fn face_at(&self, x: i32, y: i32) -> Option<NetFace> {
        if x < 0 || y < 0 || x as u32 >= self.width() || y as u32 >= self.height() {
            return None;
        }
        if self.is_flat() {
            return Some(NetFace::Front);
        }
        let cell = (x as u32 / self.n, y as u32 / self.n);
        FACES.into_iter().find(|f| f.cell() == cell)
    }

    /// Yuzun tuvaldeki sol ust kosesi (piksel)
    pub fn face_origin(&self, face: NetFace) -> (u32, u32) {
        if self.is_flat() {
            return (0, 0);
        }
        let (c, r) = face.cell();
        (c * self.n, r * self.n)
    }

    fn index(&self, x: u32, y: u32) -> usize {
        ((y * self.width() + x) * 4) as usize
    }

    pub fn get(&self, x: u32, y: u32) -> Rgba {
        let i = self.index(x, y);
        self.px[i..i + 4].try_into().unwrap_or(CLEAR)
    }

    /// Pikseli boyar (sadece yuz hucrelerinde). Degistiyse true.
    pub fn set(&mut self, x: i32, y: i32, c: Rgba) -> bool {
        if self.face_at(x, y).is_none() {
            return false;
        }
        let i = self.index(x as u32, y as u32);
        if self.px[i..i + 4] == c {
            return false;
        }
        self.px[i..i + 4].copy_from_slice(&c);
        true
    }

    /// Duz cizgi (Bresenham); bos hucrelerin ustunden gecen kisim boyanmaz
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), c: Rgba) -> bool {
        let mut changed = false;
        for (x, y) in line_points(from, to) {
            changed |= self.set(x, y, c);
        }
        changed
    }

    /// Kova: (x, y) ile ayni renkteki komsu pikselleri boyar; yuzun hucresinin
    /// disina tasmaz (yan yuz ayni renkte olsa da).
    pub fn fill(&mut self, x: i32, y: i32, c: Rgba) -> bool {
        let Some(face) = self.face_at(x, y) else {
            return false;
        };
        let target = self.get(x as u32, y as u32);
        if target == c {
            return false;
        }
        let (x0, y0) = self.face_origin(face);
        let (fw, fh) = self.face_size();
        let mut stack = vec![(x as u32, y as u32)];
        while let Some((px, py)) = stack.pop() {
            if self.get(px, py) != target {
                continue;
            }
            let i = self.index(px, py);
            self.px[i..i + 4].copy_from_slice(&c);
            if px > x0 {
                stack.push((px - 1, py));
            }
            if px + 1 < x0 + fw {
                stack.push((px + 1, py));
            }
            if py > y0 {
                stack.push((px, py - 1));
            }
            if py + 1 < y0 + fh {
                stack.push((px, py + 1));
            }
        }
        true
    }

    /// Yuzun pikselleri (N x N RGBA, acinimdaki haliyle; duz resimde hepsi)
    pub fn face_pixels(&self, face: NetFace) -> Vec<u8> {
        let (x0, y0) = self.face_origin(face);
        let (fw, fh) = self.face_size();
        let row = (fw * 4) as usize;
        let mut out = Vec::with_capacity(row * fh as usize);
        for y in y0..y0 + fh {
            let i = self.index(x0, y);
            out.extend_from_slice(&self.px[i..i + row]);
        }
        out
    }

    /// Yuze N x N piksel yazar (boyu tutmazsa hicbir sey yapmaz)
    pub fn set_face_pixels(&mut self, face: NetFace, pixels: &[u8]) -> bool {
        let (fw, fh) = self.face_size();
        let row = (fw * 4) as usize;
        if pixels.len() != row * fh as usize {
            return false;
        }
        let (x0, y0) = self.face_origin(face);
        let mut changed = false;
        for (k, y) in (y0..y0 + fh).enumerate() {
            let i = self.index(x0, y);
            let src = &pixels[k * row..(k + 1) * row];
            if &self.px[i..i + row] != src {
                self.px[i..i + row].copy_from_slice(src);
                changed = true;
            }
        }
        changed
    }

    /// Bir yuzu oldugu gibi diger bes yuze kopyalar
    pub fn apply_to_all(&mut self, face: NetFace) -> bool {
        if self.is_flat() {
            return false;
        }
        let src = self.face_pixels(face);
        let mut changed = false;
        for f in FACES {
            if f != face {
                changed |= self.set_face_pixels(f, &src);
            }
        }
        changed
    }

    /// Dosyaya yazilacak resim: tam 3N x 4N, bos hucreler saydam
    pub fn to_image(&self) -> Image {
        Image { bytes: self.px.clone(), width: self.width() as u16, height: self.height() as u16 }
    }

    /// Dunya yonlerindeki dokular (`DIR_COUNT` sirasi), oyunun yukleyicisiyle
    /// ayni kuralla (ALT dikey aynali). Tamamen saydam yuz de verilir
    /// (onizlemede saydam gorunsun).
    pub fn dir_tiles(&self) -> [Image; DIR_COUNT] {
        std::array::from_fn(|dir| {
            let tile = Image {
                bytes: self.face_pixels(face_for_dir(dir)),
                width: self.n as u16,
                height: self.n as u16,
            };
            if dir == 1 {
                flip_v(&tile)
            } else {
                tile
            }
        })
    }

    /// Dunya yonlerindeki dokulardan tuval (`dir_tiles`in tersi). Farkli
    /// boydaki doku en yakin komsuyla N'e olceklenir; eksik yuz saydam kalir.
    pub fn from_dir_tiles(tiles: &[Option<Image>; DIR_COUNT], n: u32) -> NetCanvas {
        let mut out = NetCanvas::new(n);
        let n = out.n;
        for (dir, tile) in tiles.iter().enumerate() {
            let Some(tile) = tile else {
                continue;
            };
            if tile.width == 0 || tile.height == 0 || tile.bytes.len() != tile.width as usize * tile.height as usize * 4 {
                continue;
            }
            let bytes = resample(&tile.bytes, tile.width as u32, tile.height as u32, n, n);
            let mut img = Image { bytes, width: n as u16, height: n as u16 };
            if dir == 1 {
                img = flip_v(&img);
            }
            out.set_face_pixels(face_for_dir(dir), &img.bytes);
        }
        out
    }

    /// Ayni resim baska hucre boyunda (en yakin komsu; piksel bozulmaz)
    pub fn resampled(&self, n: u32) -> NetCanvas {
        if let Some((w, h)) = self.flat {
            // Duz resim: genislik n olur, oran korunur
            return self.resized(n, (h * n / w.max(1)).max(1));
        }
        let n = n.clamp(1, MAX_CELL);
        if n == self.n {
            return self.clone();
        }
        let mut out = NetCanvas::new(n);
        for face in FACES {
            let src = self.face_pixels(face);
            out.set_face_pixels(face, &resample(&src, self.n, self.n, n, n));
        }
        out
    }
}

impl NetCanvas {
    /// Duz resmin baska boyda hali (en yakin komsu). Acinima dokunmaz.
    pub fn resized(&self, w: u32, h: u32) -> NetCanvas {
        let Some((ow, oh)) = self.flat else {
            return self.clone();
        };
        let mut out = NetCanvas::new_flat(w, h);
        let (nw, nh) = out.face_size();
        if (nw, nh) == (ow, oh) {
            return self.clone();
        }
        out.px = resample(&self.px, ow, oh, nw, nh);
        out
    }
}

/// Dikey ayna (ust satir alta)
pub fn flip_v(img: &Image) -> Image {
    let row = img.width as usize * 4;
    let bytes = img.bytes.chunks_exact(row.max(1)).rev().flatten().copied().collect();
    Image { bytes, width: img.width, height: img.height }
}

/// En yakin komsu olcekleme (RGBA)
pub fn resample(src: &[u8], w: u32, h: u32, nw: u32, nh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    if w == 0 || h == 0 {
        return out;
    }
    for y in 0..nh {
        let sy = (y as u64 * h as u64 / nh as u64) as u32;
        for x in 0..nw {
            let sx = (x as u64 * w as u64 / nw as u64) as u32;
            let s = ((sy * w + sx) * 4) as usize;
            let d = ((y * nw + x) * 4) as usize;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    out
}

/// Iki nokta arasindaki pikseller (uclar dahil)
pub fn line_points(from: (i32, i32), to: (i32, i32)) -> Vec<(i32, i32)> {
    let (mut x, mut y) = from;
    let (dx, dy) = ((to.0 - x).abs(), -(to.1 - y).abs());
    let (sx, sy) = (if x < to.0 { 1 } else { -1 }, if y < to.1 { 1 } else { -1 });
    let mut err = dx + dy;
    let mut out = Vec::with_capacity((dx - dy + 1) as usize);
    loop {
        out.push((x, y));
        if (x, y) == to || out.len() > 4096 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource_packs::block_net::{self, Layout};

    fn colored(n: u32) -> NetCanvas {
        let mut c = NetCanvas::new(n);
        for face in FACES {
            let (x0, y0) = c.face_origin(face);
            for y in 0..n {
                for x in 0..n {
                    let mark = x < n / 2 && y < n / 2;
                    let col = if mark { [255, 255, 255, 255] } else { face_key_color(face) };
                    assert!(c.set((x0 + x) as i32, (y0 + y) as i32, col));
                }
            }
        }
        c
    }

    /// Editorun yuz <-> hucre eslemesi block_net'inkiyle ayni ve kullanicinin
    /// sablonundaki gibi: satir 0 _ UST _, satir 1 SOL ON SAG, satir 2 _ ARKA _,
    /// satir 3 _ ALT _
    #[test]
    fn face_cells_match_block_net_and_template() {
        let c = NetCanvas::new(4);
        let layout = [
            [None, Some(NetFace::Up), None],
            [Some(NetFace::Left), Some(NetFace::Front), Some(NetFace::Right)],
            [None, Some(NetFace::Back), None],
            [None, Some(NetFace::Down), None],
        ];
        for (r, row) in layout.iter().enumerate() {
            for (col, want) in row.iter().enumerate() {
                for (dx, dy) in [(0, 0), (3, 3), (1, 2)] {
                    let got = c.face_at(col as i32 * 4 + dx, r as i32 * 4 + dy);
                    assert_eq!(got, *want, "hucre ({col}, {r})");
                }
                if let Some(face) = want {
                    assert_eq!(face.cell(), (col as u32, r as u32));
                }
            }
        }
        assert_eq!(c.face_at(-1, 5), None);
        assert_eq!(c.face_at(12, 5), None);
        assert_eq!(c.face_at(5, 16), None);
        // Etiketler
        let labels: Vec<&str> = FACES.iter().map(|f| face_label(*f)).collect();
        assert_eq!(labels, ["Üst", "Sol", "Ön", "Sağ", "Arka", "Alt"]);
    }

    /// Bos hucreye boya surulmez: dosya her zaman acinim olarak algilanir
    #[test]
    fn empty_cells_stay_transparent() {
        let mut c = NetCanvas::new(4);
        assert!(!c.set(0, 0, [9, 9, 9, 255]));
        assert!(!c.set(11, 15, [9, 9, 9, 255]));
        assert!(!c.fill(0, 0, [9, 9, 9, 255]));
        // Ustten capraz cizgi: sadece yuz hucrelerine duser
        c.line((0, 0), (11, 15), [9, 9, 9, 255]);
        for y in 0..16 {
            for x in 0..12 {
                if c.face_at(x, y).is_none() {
                    assert_eq!(c.get(x as u32, y as u32), CLEAR);
                }
            }
        }
        let img = c.to_image();
        assert_eq!((img.width, img.height), (12, 16));
        assert_eq!(block_net::detect_layout(&img), Some(Layout::Net { cell: 4 }));
    }

    /// Kova sadece tiklanan yuzun hucresini boyar; ayni renkteki komsu yuze
    /// ve ayni hucredeki ayri bolgeye gecmez
    #[test]
    fn flood_fill_is_bounded_to_the_cell() {
        let mut c = NetCanvas::new(4);
        let grey = [100, 100, 100, 255];
        for face in FACES {
            let (x0, y0) = c.face_origin(face);
            for y in 0..4 {
                for x in 0..4 {
                    c.set((x0 + x) as i32, (y0 + y) as i32, grey);
                }
            }
        }
        // ON hucresinde dikey duvar: sag sutun ayri bolge
        let (fx, fy) = c.face_origin(NetFace::Front);
        for y in 0..4 {
            c.set((fx + 2) as i32, (fy + y) as i32, [0, 0, 0, 255]);
        }
        let red = [200, 0, 0, 255];
        assert!(c.fill(fx as i32, fy as i32, red));
        for y in 0..4u32 {
            assert_eq!(c.get(fx, fy + y), red);
            assert_eq!(c.get(fx + 1, fy + y), red);
            assert_eq!(c.get(fx + 3, fy + y), grey, "duvarin otesi");
        }
        // Komsu yuzler (SOL, SAG, UST, ARKA) dokunulmadi
        for face in [NetFace::Left, NetFace::Right, NetFace::Up, NetFace::Back, NetFace::Down] {
            assert!(c.face_pixels(face).chunks(4).all(|p| p == grey), "{face:?}");
        }
        // Ayni renge doldurmak degisiklik degil
        assert!(!c.fill(fx as i32, fy as i32, red));
    }

    /// Kaydedilen tuval (resim) yukleyicinin bulacagi yuzleri birebir verir;
    /// dir_tiles da split_faces ile ayni
    #[test]
    fn dir_tiles_match_loader_split() {
        let c = colored(8);
        let split = block_net::split_faces(&c.to_image()).expect("acinim");
        let tiles = c.dir_tiles();
        for dir in 0..DIR_COUNT {
            assert_eq!(split[dir].as_ref().map(|t| &t.bytes), Some(&tiles[dir].bytes), "yon {dir}");
        }
        // Ters yon: yon dokularindan ayni tuval
        let back = NetCanvas::from_dir_tiles(&split, 8);
        assert_eq!(back, c);
    }

    #[test]
    fn copy_paste_and_apply_to_all() {
        let mut c = colored(4);
        let front = c.face_pixels(NetFace::Front);
        assert!(c.set_face_pixels(NetFace::Back, &front));
        assert_eq!(c.face_pixels(NetFace::Back), front);
        assert!(!c.set_face_pixels(NetFace::Back, &front), "ayni icerik degisiklik degil");
        assert!(!c.set_face_pixels(NetFace::Back, &front[..8]), "yanlis boy");
        assert!(c.apply_to_all(NetFace::Up));
        let up = c.face_pixels(NetFace::Up);
        assert!(FACES.iter().all(|f| c.face_pixels(*f) == up));
    }

    #[test]
    fn resample_keeps_pixels_sharp() {
        let c = colored(4);
        let big = c.resampled(16);
        assert_eq!((big.width(), big.height()), (48, 64));
        // Her kaynak piksel 4x4 blok olur
        for face in FACES {
            let (x0, y0) = big.face_origin(face);
            let (sx, sy) = c.face_origin(face);
            for y in 0..16 {
                for x in 0..16 {
                    assert_eq!(big.get(x0 + x, y0 + y), c.get(sx + x / 4, sy + y / 4));
                }
            }
        }
        assert_eq!(big.resampled(4), c);
    }

    /// Duz resim: her piksel boyanir, kova butun resimde calisir, yuz
    /// islemleri butun resmi tasir, olcekleme pikselleri bozmaz
    #[test]
    fn flat_canvas_paints_everywhere() {
        let mut c = NetCanvas::new_flat(22, 10);
        assert_eq!((c.width(), c.height(), c.face_size()), (22, 10, (22, 10)));
        assert!(c.set(0, 0, [1, 2, 3, 255]));
        assert!(c.set(21, 9, [1, 2, 3, 255]));
        assert!(!c.set(22, 0, [1, 2, 3, 255]));
        assert_eq!(c.face_at(5, 5), Some(NetFace::Front));
        assert!(c.fill(10, 5, [9, 9, 9, 255]));
        assert_eq!(c.get(20, 0), [9, 9, 9, 255]);
        assert_eq!(c.get(0, 0), [1, 2, 3, 255]);
        assert_eq!(c.face_pixels(NetFace::Front), c.px);
        assert!(!c.apply_to_all(NetFace::Front));
        let img = c.to_image();
        assert_eq!((img.width, img.height), (22, 10));
        let back = NetCanvas::flat_from(22, 10, &img.bytes);
        assert_eq!(back, c);
        let big = c.resized(44, 20);
        assert_eq!(big.get(43, 19), [1, 2, 3, 255]);
        assert_eq!(big.resized(22, 10), c);
        assert_eq!(NetCanvas::new_flat(16, 16).resampled(32).face_size(), (32, 32));
        assert_ne!(NetCanvas::new_flat(4, 4), NetCanvas::new(4));
    }

    #[test]
    fn line_points_are_connected() {
        let pts = line_points((0, 0), (5, 2));
        assert_eq!(pts.first(), Some(&(0, 0)));
        assert_eq!(pts.last(), Some(&(5, 2)));
        for w in pts.windows(2) {
            assert!((w[0].0 - w[1].0).abs() <= 1 && (w[0].1 - w[1].1).abs() <= 1);
        }
        assert_eq!(line_points((3, 3), (3, 3)), vec![(3, 3)]);
    }
}
