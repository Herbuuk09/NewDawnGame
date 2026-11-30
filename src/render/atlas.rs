//! Blok doku atlasi: dokularin atlastaki yerleri ve atlas dokusu.
#[allow(unused_imports)]
use macroquad::miniquad;
use macroquad::prelude::*;

/// Bir blogun atlastaki doku sayisi (her dunya yonu icin bir)
pub const ATLAS_FACES: usize = crate::resource_packs::DIR_COUNT;

/// Atlas izgarasi: grid x grid dokuluk yer. Oyunun kendi bloklarina 16x16
/// yeter (42 blok); modlar blok ekledikce 32x32'ye cikar. Son kare hep beyaz.
pub fn atlas_grid() -> usize {
    let slots = crate::mods::registry().atlas_blocks().len() * ATLAS_FACES + 1;
    if slots <= 64 {
        8
    } else if slots <= 256 {
        16
    } else {
        32
    }
}

/// (blok, yuz) -> atlastaki doku numarasi (sira mod kaydindan gelir)
pub fn atlas_slot(key: (u8, u8)) -> Option<usize> {
    let block = crate::mods::registry().atlas_index(key.0)?;
    Some(block * ATLAS_FACES + (key.1 as usize).min(ATLAS_FACES - 1))
}

/// Atlastaki dokunun izgara hucresi (sutun, satir). Vertex'e 2 bayt olarak
/// yazilir; shader hucre boyuyla carpar. Doku bulunamazsa son (beyaz) kare.
pub fn atlas_cell(key: (u8, u8)) -> [u8; 2] {
    let grid = atlas_grid();
    let slot = atlas_slot(key).unwrap_or(grid * grid - 1);
    [(slot % grid) as u8, (slot / grid) as u8]
}

/// Atlas dokusu, bir dokunun piksel boyu (yarim piksel kenar payi icin) ve
/// izgara boyu (shader'da hucre -> doku koordinati)
pub struct BlockAtlas {
    pub texture: Texture2D,
    pub tile_px: u32,
    pub grid: usize,
}

impl BlockAtlas {
    /// Paket resimlerinden atlas kurar. Farkli boyuttaki dokular en buyuk
    /// boya (en fazla 256) en-yakin-komsu ile olceklenir.
    pub fn build(images: &[((u8, u8), Image)]) -> BlockAtlas {
        let grid = atlas_grid();
        // Buyuk izgarada doku boyu sinirlanir: atlas en fazla 4096 piksel olsun
        let max_tile = (4096 / grid as u32).min(256);
        let tile = images
            .iter()
            .map(|(_, img)| img.width.max(img.height) as u32)
            .max()
            .unwrap_or(16)
            .clamp(16, max_tile);
        let size = tile * grid as u32;
        let mut atlas = Image::gen_image_color(size as u16, size as u16, WHITE);
        for (key, img) in images {
            let Some(slot) = atlas_slot(*key) else {
                continue;
            };
            if img.width == 0 || img.height == 0 {
                continue;
            }
            let ox = (slot % grid) as u32 * tile;
            let oy = (slot / grid) as u32 * tile;
            for y in 0..tile {
                for x in 0..tile {
                    let sx = x * img.width as u32 / tile;
                    let sy = y * img.height as u32 / tile;
                    atlas.set_pixel(ox + x, oy + y, img.get_pixel(sx, sy));
                }
            }
        }
        let texture = Texture2D::from_image(&atlas);
        texture.set_filter(FilterMode::Nearest);
        BlockAtlas {
            texture,
            tile_px: tile,
            grid,
        }
    }
}

// ======================= GPU'DA KALAN CHUNK MESH'LERI =======================
// Her chunk'in TUM geometrisi (6 yon + su) tek bir vertex/indeks tamponu
// ciftindedir; yonler ve su bu tamponda ayri araliklardir. Boylece:
//  * cizimde chunk basina tek "tampon bagla" (pahali olan bu) yapilir, gorunen
//    yonler araliklarla cizilir,
//  * suruculer onbinlerce kucuk tampon tutmaz (her tamponun RAM'de sabit yuku var).
// Yuklenen mesh'in RAM kopyasi birakilir.
