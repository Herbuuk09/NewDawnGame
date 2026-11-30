//! Blok dokusu "acinim" (net) bicimi.
//!
//! Her blogun TEK bir PNG'si vardir: N x N'lik kare hucrelerden 3 sutun x 4
//! satirlik bir acinim, resmin SOL USTUNE dayali:
//!
//! ```text
//!   satir 0:  [ bos ] [ UST  ] [ bos ]
//!   satir 1:  [ SOL ] [  ON  ] [ SAG ]
//!   satir 2:  [ bos ] [ ARKA ] [ bos ]
//!   satir 3:  [ bos ] [ ALT  ] [ bos ]
//! ```
//!
//! Resim tam 3:4 ise N = genislik / 3. Daha buyuk (saydam) bir tuvaldeyse N,
//! (0, 0)'dan baslayan opak alanin boyundan bulunur (3N x 4N). Kare resim eski
//! bicimdir: alti yuz de ayni resim.
//!
//! Yon kurali (sanatci icin, README.txt'de de var):
//!  * yan yuzler (on/arka/sol/sag) disaridan bakana gore DIK: resmin ustu
//!    blogun ustu, resmin solu bakanin solu;
//!  * UST: yukaridan bakilir, ON kenari resmin ALTINDA;
//!  * ALT: asagidan bakilir, ON kenari resmin USTUNDE;
//!  * SOL / SAG: ONE bakan kisinin solu / sagi.
//!
//! Dunyada bloklarin henuz yonu yok: ON yuz hep +Z'ye bakar (bkz.
//! `face_for_dir`). Ileride: koyulan firin oyuncuya donsun (blok yonu).
use macroquad::prelude::Image;

/// Mesh'teki yuz yonleri (dunya): 0 ust +Y, 1 alt -Y, 2 +X, 3 -X, 4 +Z, 5 -Z.
/// Atlas ve doku tablosu (blok, yon) anahtarini bu sirayla kullanir.
pub const DIR_COUNT: usize = 6;

/// Acinimdaki yuzler
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetFace {
    Up,
    Down,
    Front,
    Back,
    Left,
    Right,
}

impl NetFace {
    /// Acinimdaki hucresi (sutun, satir)
    pub fn cell(self) -> (u32, u32) {
        match self {
            NetFace::Up => (1, 0),
            NetFace::Left => (0, 1),
            NetFace::Front => (1, 1),
            NetFace::Right => (2, 1),
            NetFace::Back => (1, 2),
            NetFace::Down => (1, 3),
        }
    }
}

/// Acinimin kullanilmayan hucreleri (sutun, satir): sol ustteki tuval
/// algilamasinda saydam olmalari beklenir.
const EMPTY_CELLS: [(u32, u32); 6] = [(0, 0), (2, 0), (0, 2), (2, 2), (0, 3), (2, 3)];

/// Dunya yonu -> acinim yuzu. ON = +Z secildi: eski ust yuz UV'si (u +X'e,
/// v +Z'ye artar) "ON kenari resmin altinda" kuralina birebir uyar, yani eski
/// paketlerin ust dokulari donmeden ayni gorunur. +Z'den bakan kisinin sagi +X.
pub fn face_for_dir(dir: usize) -> NetFace {
    match dir {
        0 => NetFace::Up,
        1 => NetFace::Down,
        2 => NetFace::Right,
        3 => NetFace::Left,
        4 => NetFace::Front,
        _ => NetFace::Back,
    }
}

/// Bir blok resminin bicimi
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Acinim; hucre boyu (piksel)
    Net { cell: u32 },
    /// Eski bicim: tek kare, alti yuz ayni
    Square,
}

fn alpha(img: &Image, x: u32, y: u32) -> u8 {
    img.bytes[(y as usize * img.width as usize + x as usize) * 4 + 3]
}

/// (x, y)'den baslayan n x n kare tamamen saydam mi
fn region_transparent(img: &Image, x0: u32, y0: u32, n: u32) -> bool {
    (y0..y0 + n).all(|y| (x0..x0 + n).all(|x| alpha(img, x, y) == 0))
}

/// Buyuk saydam tuvalin sol ustune dayali acinim: hucre boyu
fn anchored_net(img: &Image) -> Option<u32> {
    let (w, h) = (img.width as u32, img.height as u32);
    let (mut bw, mut bh) = (0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            if alpha(img, x, y) > 0 {
                bw = bw.max(x + 1);
                bh = bh.max(y + 1);
            }
        }
    }
    if bw == 0 {
        return None;
    }
    // Kenar pikselleri saydam olabilir: boyu iki yonden de tahmin et, buyugunu al.
    // Opak alan son sutun ve son satirdaki hucrelere ulasmali; tutarsizsa red.
    let n = bw.div_ceil(3).max(bh.div_ceil(4));
    if 3 * n > w || 4 * n > h || bw <= 2 * n || bh <= 3 * n {
        return None;
    }
    EMPTY_CELLS
        .iter()
        .all(|&(c, r)| region_transparent(img, c * n, r * n, n))
        .then_some(n)
}

/// Resmin bicimi; anlasilamiyorsa (kare degil, acinim degil) None.
pub fn detect_layout(img: &Image) -> Option<Layout> {
    let (w, h) = (img.width as u32, img.height as u32);
    if w == 0 || h == 0 || img.bytes.len() != w as usize * h as usize * 4 {
        return None;
    }
    if w % 3 == 0 && w * 4 == h * 3 {
        return Some(Layout::Net { cell: w / 3 });
    }
    if let Some(cell) = anchored_net(img) {
        return Some(Layout::Net { cell });
    }
    (w == h).then_some(Layout::Square)
}

/// n x n kare kesit
fn crop(img: &Image, x0: u32, y0: u32, n: u32) -> Image {
    let (w, n_us) = (img.width as usize, n as usize);
    let mut bytes = Vec::with_capacity(n_us * n_us * 4);
    for y in y0 as usize..y0 as usize + n_us {
        let start = (y * w + x0 as usize) * 4;
        bytes.extend_from_slice(&img.bytes[start..start + n_us * 4]);
    }
    Image { bytes, width: n as u16, height: n as u16 }
}

/// Dikey ayna (ust satir alta)
fn flip_v(img: &Image) -> Image {
    let row = img.width as usize * 4;
    let bytes = img.bytes.chunks_exact(row).rev().flatten().copied().collect();
    Image { bytes, width: img.width, height: img.height }
}

/// Acinimdan bir yuzun hucresi (dokunulmamis, acinimdaki haliyle); bos
/// (tamamen saydam) hucre None.
pub fn net_cell(img: &Image, cell: u32, face: NetFace) -> Option<Image> {
    let (c, r) = face.cell();
    let (x0, y0) = (c * cell, r * cell);
    if x0 + cell > img.width as u32 || y0 + cell > img.height as u32 || region_transparent(img, x0, y0, cell) {
        return None;
    }
    Some(crop(img, x0, y0, cell))
}

/// Blok resminin dunya yonlerindeki dokulari (`DIR_COUNT` sirasi), mesh'in UV
/// kuralina gore cevrilmis: atlasa / kup yuzlerine dogrudan konur.
///  * yan yuzler ve UST: hucre oldugu gibi (mesh UV'si kurala zaten uyar);
///  * ALT: mesh'te v +Z'ye (ON'a) dogru artar ama kural "ON resmin ustunde"
///    der: hucre dikey aynalanir.
///
/// Eski kare resim alti yuze de oldugu gibi konur (eskisiyle birebir ayni).
/// Anlasilamayan resim None.
pub fn split_faces(img: &Image) -> Option<[Option<Image>; DIR_COUNT]> {
    match detect_layout(img)? {
        Layout::Square => Some(std::array::from_fn(|_| Some(img.clone()))),
        Layout::Net { cell } => Some(std::array::from_fn(|dir| {
            let tile = net_cell(img, cell, face_for_dir(dir))?;
            Some(if dir == 1 { flip_v(&tile) } else { tile })
        })),
    }
}

/// `split_faces`in tersi: yon dokularindan (hepsi ayni kare boyda) 3N x 4N
/// acinim. Default paketini donusturen uretec icin (bkz. resource_packs
/// testleri: make_default_block_nets).
#[cfg(test)]
pub fn compose_net(tiles: &[Option<Image>; DIR_COUNT]) -> Option<Image> {
    let n = tiles.iter().flatten().next()?.width as u32;
    let mut out = Image { bytes: vec![0; (3 * n * 4 * n * 4) as usize], width: 3 * n as u16, height: 4 * n as u16 };
    for (dir, tile) in tiles.iter().enumerate() {
        let Some(tile) = tile else {
            continue;
        };
        if (tile.width as u32, tile.height as u32) != (n, n) {
            return None;
        }
        let tile = if dir == 1 { flip_v(tile) } else { tile.clone() };
        let (c, r) = face_for_dir(dir).cell();
        for y in 0..n as usize {
            let src = &tile.bytes[y * n as usize * 4..(y + 1) * n as usize * 4];
            let start = ((r as usize * n as usize + y) * 3 * n as usize + c as usize * n as usize) * 4;
            out.bytes[start..start + n as usize * 4].copy_from_slice(src);
        }
    }
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// PNG olarak kaydeder. macroquad'in export_png'si resmi dikeyde cevirir
    /// (ekran goruntuleri icin): once biz ceviririz.
    pub(crate) fn save_png(img: &Image, path: &std::path::Path) {
        flip_v(img).export_png(&path.to_string_lossy());
    }

    /// compose_net -> split_faces ayni dokulari geri verir (ALT dahil)
    #[test]
    fn compose_then_split_round_trips() {
        let tiles = split_faces(&colored_net(4, 12, 16)).unwrap();
        let net = compose_net(&tiles).unwrap();
        assert_eq!(net.bytes, colored_net(4, 12, 16).bytes);
        assert_eq!(split_faces(&net).unwrap().map(|t| t.map(|i| i.bytes)), tiles.map(|t| t.map(|i| i.bytes)));
    }

    const CLEAR: [u8; 4] = [0, 0, 0, 0];

    fn blank(w: u32, h: u32) -> Image {
        Image { bytes: vec![0; (w * h * 4) as usize], width: w as u16, height: h as u16 }
    }

    fn put(img: &mut Image, x: u32, y: u32, c: [u8; 4]) {
        let i = ((y * img.width as u32 + x) * 4) as usize;
        img.bytes[i..i + 4].copy_from_slice(&c);
    }

    pub(crate) fn px(img: &Image, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.width as u32 + x) * 4) as usize;
        img.bytes[i..i + 4].try_into().unwrap()
    }

    /// Kullanicinin sablonundaki renkler
    pub(crate) fn face_color(face: NetFace) -> [u8; 4] {
        match face {
            NetFace::Up => [255, 128, 128, 255],    // acik kirmizi
            NetFace::Front => [128, 0, 0, 255],     // koyu kirmizi
            NetFace::Back => [0, 0, 128, 255],      // koyu mavi
            NetFace::Down => [128, 192, 255, 255],  // acik mavi
            NetFace::Right => [0, 192, 0, 255],     // yesil
            NetFace::Left => [255, 255, 0, 255],    // sari
        }
    }

    /// Her hucrenin sol-ust ceyreginde beyaz isaret (yon / ayna kontrolu)
    pub(crate) const MARK: [u8; 4] = [255, 255, 255, 255];

    const FACES: [NetFace; 6] =
        [NetFace::Up, NetFace::Down, NetFace::Front, NetFace::Back, NetFace::Left, NetFace::Right];

    /// `canvas` x `canvas*4/3` (ya da daha buyuk) tuvalde, sol uste dayali acinim
    pub(crate) fn colored_net(n: u32, w: u32, h: u32) -> Image {
        let mut img = blank(w, h);
        for face in FACES {
            let (c, r) = face.cell();
            for y in 0..n {
                for x in 0..n {
                    let marker = x < n / 2 && y < n / 2;
                    put(&mut img, c * n + x, r * n + y, if marker { MARK } else { face_color(face) });
                }
            }
        }
        img
    }

    #[test]
    fn detects_exact_net_canvas_net_and_square() {
        assert_eq!(detect_layout(&colored_net(16, 48, 64)), Some(Layout::Net { cell: 16 }));
        assert_eq!(detect_layout(&colored_net(4, 12, 16)), Some(Layout::Net { cell: 4 }));
        // 3:4 tam resimde bos hucreler boyali olsa da acinimdir
        let mut painted = colored_net(8, 24, 32);
        put(&mut painted, 0, 0, [9, 9, 9, 255]);
        assert_eq!(detect_layout(&painted), Some(Layout::Net { cell: 8 }));
        // Buyuk saydam tuval, acinim sol ustte (kare ve kare olmayan tuval)
        assert_eq!(detect_layout(&colored_net(16, 64, 64)), Some(Layout::Net { cell: 16 }));
        assert_eq!(detect_layout(&colored_net(16, 100, 70)), Some(Layout::Net { cell: 16 }));
        assert_eq!(detect_layout(&colored_net(32, 512, 512)), Some(Layout::Net { cell: 32 }));
        // Kenar pikselleri saydam: yine bulunur
        let mut ragged = colored_net(16, 64, 64);
        for y in 16..32 {
            put(&mut ragged, 0, y, CLEAR);
        }
        assert_eq!(detect_layout(&ragged), Some(Layout::Net { cell: 16 }));
        // Eski kare doku (opak, ya da yer yer saydam yaprak)
        let mut square = blank(16, 16);
        for y in 0..16 {
            for x in 0..16 {
                put(&mut square, x, y, if (x + y) % 3 == 0 { CLEAR } else { [30, 160, 30, 255] });
            }
        }
        assert_eq!(detect_layout(&square), Some(Layout::Square));
        let opaque = Image { bytes: vec![200; 16 * 16 * 4], width: 16, height: 16 };
        assert_eq!(detect_layout(&opaque), Some(Layout::Square));
    }

    #[test]
    fn inconsistent_images_are_rejected() {
        // Kare degil, 3:4 degil, opak alan acinima benzemiyor
        let mut odd = blank(40, 20);
        for y in 0..20 {
            for x in 0..40 {
                put(&mut odd, x, y, [1, 2, 3, 255]);
            }
        }
        assert_eq!(detect_layout(&odd), None);
        // Opak alan 40x40: 3:4 degil -> buyuk karede eski kare sayilir, kare
        // olmayan tuvalde red
        let mut blob = blank(64, 80);
        for y in 0..40 {
            for x in 0..40 {
                put(&mut blob, x, y, [1, 2, 3, 255]);
            }
        }
        assert_eq!(detect_layout(&blob), None);
        // Acinim boyunda ama bos olmasi gereken hucre boyali: red (kare
        // olmayan tuval) / eski kare (kare tuval)
        let mut dirty = colored_net(16, 64, 80);
        put(&mut dirty, 40, 40, [5, 5, 5, 255]); // satir 2, sutun 2
        assert_eq!(detect_layout(&dirty), None);
        let mut dirty_sq = colored_net(16, 64, 64);
        put(&mut dirty_sq, 2, 2, [5, 5, 5, 255]); // satir 0, sutun 0
        assert_eq!(detect_layout(&dirty_sq), Some(Layout::Square));
        // Tamamen saydam / bozuk boyutlu resim
        assert_eq!(detect_layout(&blank(30, 50)), None);
        assert_eq!(detect_layout(&Image { bytes: vec![0; 10], width: 16, height: 16 }), None);
        assert!(split_faces(&blank(30, 50)).is_none());
    }

    /// Hangi dunya yonu hangi hucreyi alir; yan yuzler ve UST aynen, ALT
    /// dikey aynali. Bos hucre None.
    #[test]
    fn faces_map_to_world_directions() {
        let net = colored_net(8, 24, 32);
        let faces = split_faces(&net).unwrap();
        let expect = [NetFace::Up, NetFace::Down, NetFace::Right, NetFace::Left, NetFace::Front, NetFace::Back];
        for (dir, face) in expect.into_iter().enumerate() {
            assert_eq!(face_for_dir(dir), face);
            let tile = faces[dir].as_ref().unwrap();
            assert_eq!((tile.width, tile.height), (8, 8));
            assert_eq!(px(tile, 7, 7), face_color(face), "yon {dir}");
            let marker_row = if dir == 1 { 7 } else { 0 };
            assert_eq!(px(tile, 0, marker_row), MARK, "yon {dir}: isaret yeri");
            assert_eq!(px(tile, 7, marker_row), face_color(face), "yon {dir}: ayna olmamali");
        }
        // ON (+Z) dogu-bati sirasi: +Z'den bakanin sagi +X = SAG
        assert_eq!(face_for_dir(2), NetFace::Right);
        // Bos hucre: o yuz yok (cagiran baska kaynaga gecer)
        let mut partial = colored_net(8, 24, 32);
        for y in 8..16 {
            for x in 16..24 {
                put(&mut partial, x, y, CLEAR);
            }
        }
        let faces = split_faces(&partial).unwrap();
        assert!(faces[2].is_none() && faces[3].is_some());
        // Eski kare: alti yuz ayni resim, alt yuz de aynalanmadan
        let mut square = blank(4, 4);
        put(&mut square, 0, 0, MARK);
        let faces = split_faces(&square).unwrap();
        assert!(faces.iter().all(|f| f.as_ref().map(|t| px(t, 0, 0)) == Some(MARK)));
    }
}
