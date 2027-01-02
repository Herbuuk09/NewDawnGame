//! Blok doku atlasi: dokularin atlastaki yerleri, atlas dokusu ve mipmap'leri.
#[allow(unused_imports)]
use macroquad::miniquad;
use macroquad::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};

/// Bir blogun atlastaki doku sayisi (her dunya yonu icin bir)
pub const ATLAS_FACES: usize = crate::resource_packs::DIR_COUNT;

// ======================= MIPMAP AYARI =======================
// Uzaktaki bloklar ekranda dokudan kucuk gorunur; mipmap yoksa her karede
// dokudan rastgele bir piksel secilir ve uzak arazi kaynar/titrer. Mipmap'te
// her doku kendi kucultulmus kopyalarini tasir (16, 8, 4, 2, 1 piksel).
// Atlas dokulari 2'nin kuvveti boyda ve hizali oldugu icin 2x2 kutu filtresi
// hicbir zaman iki dokuyu karistirmaz (bkz. build_mip_chain). Shader'da
// birlestirilmis yuzlerin fract() dikisi, seviye surekli UV'nin turevinden
// secilerek giderilir (bkz. chunk_shader_sources).

/// Ayarlar ekraninda mipmap secenekleri (sira = ayar degeri)
pub const MIPMAP_NAMES: [&str; 4] = ["Kapalı", "2", "4", "Maks"];
/// En yuksek mipmap ayari (`--bench-max` icin)
pub const MIPMAP_MAX: usize = MIPMAP_NAMES.len() - 1;
/// Varsayilan mipmap ayari: kapali (eski goruntu birebir; isteyen acar)
pub const MIPMAP_DEFAULT: usize = 0;

/// Ayar -> en fazla kac kucultulmus seviye. Seviyeler 16 piksellik dokuya
/// gore sayilir (paketteki daha buyuk bir doku yuzunden atlas buyuduyse
/// buyutulmus kopyalarin seviyeleri eklenir); en fazla doku 1 piksel olana kadar.
pub fn mip_levels_for(setting: usize, tile_px: u32) -> u32 {
    let full = tile_px.max(1).trailing_zeros();
    let upscaled = full.saturating_sub(4);
    match setting {
        0 => 0,
        1 => full.min(upscaled + 2),
        2 => full.min(upscaled + 4),
        _ => full,
    }
}

/// Uygulanan mipmap ayari (shader desteklemiyorsa 0). Atlas kurulurken
/// okunur, `sync_mipmaps` ile guncellenir.
static WANTED_MIPMAP: AtomicU32 = AtomicU32::new(0);

/// Yan yana dizilince tekrari goze batan bloklar: her yuzunun atlasta
/// `VARIANTS` dokusu vardir, hangisinin cizilecegini shader blogun yerinden
/// secer (render.rs `varied_uv`).
pub const VARIED: [u8; 11] = {
    use crate::blocks::*;
    [GRASS, STONE, DIRT, SAND, WOOD, LEAVES, SNOW, PLANKS, COAL_ORE, COBBLESTONE, IRON_ORE]
};
pub const VARIANTS: usize = 4;

/// Etkin pakette varyanti olan bloklar (`VARIED` sirasiyla bitler). Varyantsiz
/// paketin dokusu dondurulmez: deseni yonlu olabilir.
static WITH_VARIANTS: AtomicU32 = AtomicU32::new(0);

/// Dokusunda saydam piksel olan bloklar (cam): yalnizca onlar piksel atan shader'la cizilir
static HOLED: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

pub fn set_holed_blocks(blocks: &[u8]) {
    for (i, word) in HOLED.iter().enumerate() {
        word.store(blocks.iter().filter(|&&b| b as usize / 32 == i).fold(0, |m, b| m | 1 << (b % 32)), Ordering::Relaxed);
    }
}

pub fn has_holes(block: u8) -> bool {
    HOLED[block as usize / 32].load(Ordering::Relaxed) >> (block % 32) & 1 == 1
}

pub fn set_varied_blocks(blocks: &[u8]) {
    let bits = VARIED.iter().enumerate().filter(|(_, b)| blocks.contains(b)).map(|(i, _)| 1 << i).sum();
    WITH_VARIANTS.store(bits, Ordering::Relaxed);
}

/// Yuzun degisme bicimi: 0 sabit, 1 yalniz varyant, 2 + yatay ayna, 3 + dondurme
pub fn vary_style(block: u8, dir: u8) -> u8 {
    use crate::blocks::*;
    let on = VARIED.iter().position(|&b| b == block).is_some_and(|i| WITH_VARIANTS.load(Ordering::Relaxed) >> i & 1 == 1);
    let side = dir >= 2;
    match block {
        _ if !on => 0,
        // Derzler ve kabuk komsu blokta surer
        COBBLESTONE => 1,
        WOOD if side => 1,
        PLANKS => 2,
        // Catlaklarin golgesi yanlarda hep asagi duser
        STONE | COAL_ORE | IRON_ORE if side => 2,
        _ => 3,
    }
}

/// Atlas izgarasi: grid x grid dokuluk yer. Son kare hep beyaz.
pub fn atlas_grid() -> usize {
    let blocks = crate::mods::registry().atlas_blocks().len();
    let slots = (blocks + VARIED.len() * (VARIANTS - 1)) * ATLAS_FACES + 1;
    if slots <= 64 {
        8
    } else if slots <= 256 {
        16
    } else {
        32
    }
}

/// (blok, yuz) -> atlastaki doku numarasi. Once varyantli bloklar: her yuzun
/// dokulari ayni satirda yan yana (izgara `VARIANTS`in kati), donen numara
/// ilkinindir. Otekiler mod kaydinin sirasiyla.
pub fn atlas_slot(key: (u8, u8)) -> Option<usize> {
    let reg = crate::mods::registry();
    let index = reg.atlas_index(key.0)?;
    let face = (key.1 as usize).min(ATLAS_FACES - 1);
    if let Some(i) = VARIED.iter().position(|&b| b == key.0) {
        return Some((i * ATLAS_FACES + face) * VARIANTS);
    }
    let before = VARIED.iter().filter(|&&b| reg.atlas_index(b).is_some_and(|i| i < index)).count();
    Some((VARIED.len() * VARIANTS + index - before) * ATLAS_FACES + face)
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
    /// Yuklu kucultulmus seviye sayisi (0 = mipmap yok)
    mip_levels: u32,
    /// Mipmap'li yerlesim: her doku 2 kat buyuk bir yuvanin ortasinda, etrafi
    /// dokunun kendi tekrariyla (yarim doku) dolu. Kucuk seviyelerde ekran
    /// kartinin filtresi (surucude zorla acilmis anizotropik / bilinear dahil)
    /// yuvanin disina tasmaz; tasdigi yer dokunun kendi devami: dikis olmaz.
    padded: bool,
}

/// Izgara icin en buyuk doku boyu: atlas en fazla 4096 piksel olsun
fn max_tile(grid: usize, padded: bool) -> u32 {
    let slots = if padded { 2 } else { 1 } * grid as u32;
    (4096 / slots).min(256)
}

/// Doku resimlerini (yuva numarasi, resim) atlasa dizer. `padded`: yuva 2 kat,
/// doku ortada, kenar bosluklari dokunun tekrari. Resimler `tile` boyuna
/// en-yakin-komsu ile olceklenir; bos yuvalar beyaz.
fn compose_atlas<'a>(
    slots: impl Iterator<Item = (usize, &'a Image)>,
    grid: usize,
    tile: u32,
    padded: bool,
) -> Image {
    let slot_px = if padded { tile * 2 } else { tile };
    let pad = if padded { tile / 2 } else { 0 };
    let size = slot_px * grid as u32;
    let mut atlas = Image::gen_image_color(size as u16, size as u16, WHITE);
    for (slot, img) in slots {
        if img.width == 0 || img.height == 0 || slot >= grid * grid {
            continue;
        }
        let (iw, ih) = (img.width as u32, img.height as u32);
        let ox = (slot % grid) as u32 * slot_px;
        let oy = (slot / grid) as u32 * slot_px;
        for y in 0..slot_px {
            let sy = ((y + tile - pad) % tile) * ih / tile;
            for x in 0..slot_px {
                let sx = ((x + tile - pad) % tile) * iw / tile;
                let i = ((sy * iw + sx) * 4) as usize;
                let o = (((oy + y) * size + ox + x) * 4) as usize;
                atlas.bytes[o..o + 4].copy_from_slice(&img.bytes[i..i + 4]);
            }
        }
    }
    atlas
}

/// Atlastaki her yuvanin dokusu (compose_atlas'in tersi; ayar degisince GPU'dan
/// okunan atlasi yeniden dizmek icin)
fn extract_tiles(atlas: &Image, grid: usize, tile: u32, padded: bool) -> Vec<Image> {
    let slot_px = if padded { tile * 2 } else { tile };
    let pad = if padded { tile / 2 } else { 0 };
    let size = atlas.width as u32;
    (0..grid * grid)
        .map(|slot| {
            let mut img = Image::gen_image_color(tile as u16, tile as u16, WHITE);
            let ox = (slot % grid) as u32 * slot_px + pad;
            let oy = (slot / grid) as u32 * slot_px + pad;
            for y in 0..tile {
                for x in 0..tile {
                    let i = (((oy + y) * size + ox + x) * 4) as usize;
                    let o = ((y * tile + x) * 4) as usize;
                    img.bytes[o..o + 4].copy_from_slice(&atlas.bytes[i..i + 4]);
                }
            }
            img
        })
        .collect()
}

impl BlockAtlas {
    /// Paket resimlerinden atlas kurar. Farkli boyuttaki dokular en buyuk
    /// boya (2'nin kuvvetine yuvarlanir, en fazla 256) en-yakin-komsu ile olceklenir.
    /// Her resim, girecegi yuvalarla verilir.
    pub fn build(images: &[(Vec<usize>, Image)]) -> BlockAtlas {
        let grid = atlas_grid();
        let setting = WANTED_MIPMAP.load(Ordering::Relaxed) as usize;
        let padded = setting > 0;
        let cap = max_tile(grid, padded);
        // 2'nin kuvveti: mipmap'te dokular 1 piksele kadar hizali kuculsun
        let tile = images
            .iter()
            .map(|(_, img)| img.width.max(img.height) as u32)
            .max()
            .unwrap_or(16)
            .clamp(16, cap)
            .next_power_of_two()
            .min(cap);
        let slots = images.iter().flat_map(|(slots, img)| slots.iter().map(move |&s| (s, img)));
        let atlas = compose_atlas(slots, grid, tile, padded);
        let levels = mip_levels_for(setting, tile);
        let (texture, mip_levels) = upload_atlas(&atlas, tile, padded, levels);
        BlockAtlas {
            texture,
            tile_px: tile,
            grid,
            mip_levels,
            padded,
        }
    }

    /// Mipmap ayarini uygular (her karede cagrilabilir; degismediyse bir sey
    /// yapmaz). `shader_ok`: chunk shader'i surekli UV turevini destekliyor mu
    /// (desteklemiyorsa mipmap birlestirilmis yuzlerde dikis cizer: kapali kalir).
    /// Degisince atlas GPU'dan bir kez okunup yeni yerlesimle yeniden kurulur;
    /// eski doku (macroquad'in yonettigi) birakilinca silinir.
    pub fn sync_mipmaps(&mut self, setting: usize, shader_ok: bool) {
        let setting = if shader_ok { setting.min(MIPMAP_MAX) } else { 0 };
        WANTED_MIPMAP.store(setting as u32, Ordering::Relaxed);
        let padded = setting > 0;
        let tile = self.tile_px.min(max_tile(self.grid, padded));
        let want = mip_levels_for(setting, tile);
        if want == self.mip_levels && padded == self.padded {
            return;
        }
        let base = self.texture.get_texture_data();
        let tiles = extract_tiles(&base, self.grid, self.tile_px, self.padded);
        drop(base);
        let atlas = compose_atlas(tiles.iter().enumerate(), self.grid, tile, padded);
        drop(tiles);
        let (texture, levels) = upload_atlas(&atlas, tile, padded, want);
        self.texture = texture;
        self.tile_px = tile;
        self.mip_levels = levels;
        self.padded = padded;
    }

    /// Chunk shader'inin `Inset` uniform'u: x = yarim piksel kenar payi
    /// (dokunun kesri), y = yuva boyu (1 / izgara), z = dokunun yuva icindeki
    /// boyu, w = yuvadaki kenar boslugu (mipmap'siz yerlesimde 1 ve 0).
    pub fn shader_inset(&self) -> Vec4 {
        let (scale, offset) = if self.padded { (0.5, 0.25) } else { (1.0, 0.0) };
        vec4(0.5 / self.tile_px.max(1) as f32, 1.0 / self.grid.max(1) as f32, scale, offset)
    }

    /// Blok yuzunun atlastaki yeri (0..1 doku koordinati), kenar payi dusulmus
    pub fn face_rect(&self, key: (u8, u8)) -> Rect {
        let (inset, [col, row]) = (self.shader_inset(), atlas_cell(key));
        let at = |c: u8| (c as f32 + inset.w + inset.x * inset.z) * inset.y;
        let size = (1.0 - 2.0 * inset.x) * inset.z * inset.y;
        Rect::new(at(col), at(row), size, size)
    }

    /// Bloklarin ortalama rengi (ustu agir basar); blok numarasina gore
    pub fn block_colors(&self) -> Vec<[u8; 3]> {
        let tiles = extract_tiles(&self.texture.get_texture_data(), self.grid, self.tile_px, self.padded);
        (0..=255u8)
            .map(|b| {
                let (mut sum, mut total) = ([0u64; 3], 0u64);
                for face in 0..ATLAS_FACES as u8 {
                    let Some(img) = atlas_slot((b, face)).and_then(|s| tiles.get(s)) else { continue };
                    let weight = if face == 0 { 3 } else { 1 };
                    for p in img.bytes.chunks_exact(4).filter(|p| p[3] > 127) {
                        (0..3).for_each(|i| sum[i] += p[i] as u64 * weight);
                        total += weight;
                    }
                }
                sum.map(|s| if total > 0 { (s / total) as u8 } else { 128 })
            })
            .collect()
    }

    /// Yuklu kucultulmus seviye sayisi (0 = mipmap yok)
    #[allow(dead_code)] // olcum / tani ciktisi icin
    pub fn mip_levels(&self) -> u32 {
        self.mip_levels
    }
}

/// Atlas resmini GPU'ya yukler; `levels` > 0 ise kucultulmus seviyeler de.
/// Dondurur: (doku, gercekten yuklenen seviye sayisi)
fn upload_atlas(atlas: &Image, tile: u32, padded: bool, levels: u32) -> (Texture2D, u32) {
    let texture = Texture2D::from_image(atlas);
    texture.set_filter(FilterMode::Nearest);
    let size = atlas.width as u32;
    let slot_px = if padded { tile * 2 } else { tile };
    if levels == 0
        || atlas.width != atlas.height
        || !size.is_power_of_two()
        || !slot_px.is_power_of_two()
        || !size.is_multiple_of(slot_px)
    {
        return (texture, 0);
    }
    // Doku 1 piksele inene kadar (yuva 2 piksel): levels <= log2(tile)
    let chain = build_mip_chain(&atlas.bytes, size, slot_px, levels.min(tile.trailing_zeros()));
    let uploaded = unsafe { upload_mips(&texture, &chain) };
    (texture, if uploaded { chain.len() as u32 } else { 0 })
}

/// Kare atlasin (kenar `size`, doku boyu `tile`, ikisi de 2'nin kuvveti)
/// kucultulmus seviyeleri: her seviye bir oncekinin 2x2 kutu ortalamasi.
/// Dokular `tile`'in katlarinda hizali ve 2x2 blok hep cift koordinattan
/// basladigi icin bir blok asla iki dokuya tasmaz: her doku kendi
/// zincirini alir (komsu dokunun rengi sizmaz). Doku 1 pikselden kuculmez.
pub fn build_mip_chain(base: &[u8], size: u32, tile: u32, levels: u32) -> Vec<(u32, Vec<u8>)> {
    debug_assert!(size.is_power_of_two() && tile.is_power_of_two() && size.is_multiple_of(tile));
    let mut chain: Vec<(u32, Vec<u8>)> = Vec::new();
    let (mut s, mut t) = (size as usize, tile);
    for _ in 0..levels {
        if t < 2 || s < 2 {
            break;
        }
        let prev: &[u8] = chain.last().map(|(_, b)| b.as_slice()).unwrap_or(base);
        let ns = s / 2;
        let mut next = vec![0u8; ns * ns * 4];
        for y in 0..ns {
            let r0 = (2 * y) * s * 4;
            let r1 = (2 * y + 1) * s * 4;
            for x in 0..ns {
                let c0 = 2 * x * 4;
                for c in 0..4 {
                    let sum = prev[r0 + c0 + c] as u32
                        + prev[r0 + c0 + 4 + c] as u32
                        + prev[r1 + c0 + c] as u32
                        + prev[r1 + c0 + 4 + c] as u32;
                    next[(y * ns + x) * 4 + c] = ((sum + 2) / 4) as u8;
                }
            }
        }
        chain.push((ns as u32, next));
        s = ns;
        t /= 2;
    }
    chain
}

const GL_TEXTURE_BINDING_2D: u32 = 0x8069;

/// Kucultulmus seviyeleri (1..) dogrudan GL ile yukler ve doku filtresini
/// "seviye icinde en yakin piksel, seviyeler arasi yumusak" yapar (piksel
/// sanati keskin kalir, seviye gecisi gorunmez). miniquad 0.4'un dizi
/// kaynagi her seviyeye tam boy verdigi icin kullanilamaz. Bagli doku geri
/// yuklenir: miniquad'in doku onbellegi bozulmaz.
unsafe fn upload_mips(texture: &Texture2D, chain: &[(u32, Vec<u8>)]) -> bool {
    use miniquad::gl::*;
    let ctx = get_internal_gl().quad_context;
    if !matches!(ctx.info().backend, miniquad::Backend::OpenGl) || chain.is_empty() {
        return false;
    }
    #[allow(irrefutable_let_patterns)]
    let miniquad::RawId::OpenGl(raw) = ctx.texture_raw_id(texture.raw_miniquad_id()) else {
        return false;
    };
    let mut previous: GLint = 0;
    glGetIntegerv(GL_TEXTURE_BINDING_2D, &mut previous);
    glBindTexture(GL_TEXTURE_2D, raw);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    for (i, (s, bytes)) in chain.iter().enumerate() {
        glTexImage2D(
            GL_TEXTURE_2D,
            i as GLint + 1,
            GL_RGBA as GLint,
            *s as GLint,
            *s as GLint,
            0,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            bytes.as_ptr() as *const _,
        );
    }
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_BASE_LEVEL, 0);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAX_LEVEL, chain.len() as GLint);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST_MIPMAP_LINEAR as GLint);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST as GLint);
    glBindTexture(GL_TEXTURE_2D, previous as GLuint);
    true
}

// ======================= CHUNK SHADER SURUMLERI =======================
// Chunk fragment shader'i dokuyu `ATLAS_SAMPLE(doku, atlas_koordinati,
// surekli_koordinat)` ile okur. Birlestirilmis yuzlerde atlas koordinati
// fract() ile her blokta basa doner; ekran kartinin mipmap seviyesi bu
// koordinatin turevinden secildigi icin dikiste en kucuk seviye secilir
// (bloklar arasinda ince cizgiler). Burada seviye, hic sicramayan surekli
// koordinatin turevinden secilir:
//  * GLSL 130/150/330: textureGrad. Turev esyonlu (izotropik) verilir: surucude
//    zorla acilmis anizotropik filtre, egik bakista ornekleri dokunun uzun
//    ekseni boyunca yayip komsu yuvaya tasirdi (uzak karda mavi su cizgileri).
//    Esyonlu turevle tek ornek ve kenar boslugu (yarim doku) her seviyede yeter.
//  * GLSL 100 + OES_standard_derivatives: texture2D bias ile duzeltme
//  * hicbiri derlenmezse duz texture2D ve mipmap kapali kalir.
// `EXACT_SAMPLE(doku, koordinat)`: blok blok sicrayan koordinatla okuma (suyun
// akintisi, kopugu). Ayni anizotropik filtre blok sinirinda komsu degerleri
// karistirir, suda kesik ince cizgi olurdu: turev sifir verilir.
// Ayni GLSL 100 govdesi kullanilir; eski anahtar kelimeler #define ile cevrilir.

/// (vertex, fragment, mipmap destekli mi) adaylari, denenme sirasiyla.
/// `vertex` / `fragment`: `#version 100` ile baslayan temel kaynaklar.
pub fn chunk_shader_sources(
    support: &miniquad::GlslSupport,
    vertex: &str,
    fragment: &str,
) -> Vec<(String, String, bool)> {
    let strip = |src: &str| -> String {
        match src.trim_start().strip_prefix("#version") {
            Some(rest) => rest.split_once('\n').map(|(_, body)| body).unwrap_or("").to_string(),
            None => src.to_string(),
        }
    };
    let (vbody, fbody) = (strip(vertex), strip(fragment));
    let mut out = Vec::new();
    for (ok, version) in [
        (support.v330, "330"),
        (support.v150, "150"),
        // Arazi havuzu 1.40 ister (pool.rs); surucu bilmiyorsa siradaki denenir
        (support.v130, "140"),
        (support.v130, "130"),
    ] {
        if !ok {
            continue;
        }
        out.push((
            format!("#version {version}\n#define attribute in\n#define varying out\n{vbody}"),
            format!(
                "#version {version}\n#define varying in\n#define texture2D texture\n\
                 out vec4 nd_FragColor;\n#define gl_FragColor nd_FragColor\n\
                 vec4 nd_atlas_sample(sampler2D s, vec2 c, vec2 g) {{\n\
                 g *= float(textureSize(s, 0).x);\n\
                 vec2 gx = dFdx(g); vec2 gy = dFdy(g);\n\
                 return textureLod(s, c, 0.5 * log2(max(max(dot(gx, gx), dot(gy, gy)), 1e-12)));\n\
                 }}\n\
                 #define ND_DERIV\n\
                 #define FLAT_SAMPLE(s, c) textureLod(s, c, 0.0)\n\
                 #define EXACT_SAMPLE(s, c) textureGrad(s, c, vec2(0.0), vec2(0.0))\n\
                 #define ATLAS_SAMPLE(s, c, g) nd_atlas_sample(s, c, g)\n{fbody}"
            ),
            true,
        ));
    }
    out.push((
        format!("#version 100\n{vbody}"),
        format!(
            "#version 100\n#extension GL_OES_standard_derivatives : enable\n\
             #ifdef GL_FRAGMENT_PRECISION_HIGH\n#define ND_P highp\n#else\n#define ND_P mediump\n#endif\n\
             lowp vec4 nd_atlas_sample(sampler2D s, ND_P vec2 c, ND_P vec2 g) {{\n\
             ND_P vec2 gx = dFdx(g); ND_P vec2 gy = dFdy(g);\n\
             ND_P vec2 cx = dFdx(c); ND_P vec2 cy = dFdy(c);\n\
             ND_P float want = max(max(dot(gx, gx), dot(gy, gy)), 1e-20);\n\
             ND_P float have = max(max(dot(cx, cx), dot(cy, cy)), 1e-20);\n\
             return texture2D(s, c, min(0.5 * log2(want / have), 0.0));\n\
             }}\n\
             #define ND_DERIV\n\
             #define FLAT_SAMPLE(s, c) texture2D(s, c)\n\
             #define EXACT_SAMPLE(s, c) texture2D(s, c)\n\
             #define ATLAS_SAMPLE(s, c, g) nd_atlas_sample(s, c, g)\n{fbody}"
        ),
        true,
    ));
    out.push((
        format!("#version 100\n{vbody}"),
        format!("#version 100\n#define FLAT_SAMPLE(s, c) texture2D(s, c)\n#define EXACT_SAMPLE(s, c) texture2D(s, c)\n#define ATLAS_SAMPLE(s, c, g) texture2D(s, c)\n{fbody}"),
        false,
    ));
    out
}

/// Dolu bloklarin shader'i, ekranin bir pikseline inen dort piksel golge
/// orneklerini paylassin diye (`ND_QUAD`) ya da dordu bir kerede boyansin diye
/// (`coarse`, `ND_COARSE`; bkz. rate.rs): GLSL 4.50 ister, yoksa None
pub fn quad_shader_sources(support: &miniquad::GlslSupport, vertex: &str, fragment: &str, coarse: bool) -> Option<[String; 2]> {
    let (v, f, _) = chunk_shader_sources(support, vertex, fragment).into_iter().next().filter(|_| support.v330 || support.v150 || support.v130)?;
    // Suruculer baglamin surumunden yeni GLSL'i de derler
    let way = if coarse { "ND_COARSE" } else { "ND_QUAD" };
    Some([v, f].map(|s| format!("#version 450\n#define {way}\n{}", s.split_once('\n').map_or("", |(_, body)| body))))
}

/// Chunk shader'ini kurar: adaylari sirayla dener. Dondurur: (shader,
/// mipmap destekli mi). Son aday (duz GLSL 100) de derlenmezse hata.
pub fn new_chunk_shader(
    ctx: &mut dyn miniquad::RenderingBackend,
    vertex: &str,
    fragment: &str,
    meta: impl Fn() -> miniquad::ShaderMeta,
) -> Result<(miniquad::ShaderId, bool), miniquad::ShaderError> {
    let support = ctx.info().glsl_support.clone();
    let mut last_err = None;
    for (v, f, mip) in chunk_shader_sources(&support, vertex, fragment) {
        match ctx.new_shader(miniquad::ShaderSource::Glsl { vertex: &super::portable(&v), fragment: &super::portable(&f) }, meta()) {
            Ok(shader) => return Ok((shader, mip)),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.expect("en az bir aday var"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hicbir iki yuz ayni yuvaya dusmez; varyantlar satir sonunda bolunmez
    #[test]
    fn atlas_slots_never_overlap() {
        let mut seen = std::collections::HashSet::new();
        for &b in crate::mods::registry().atlas_blocks() {
            let n = if VARIED.contains(&b) { VARIANTS } else { 1 };
            for face in 0..ATLAS_FACES as u8 {
                let slot = atlas_slot((b, face)).unwrap();
                assert!((slot..slot + n).all(|s| seen.insert(s)), "{b} {face}");
                assert_eq!(slot / atlas_grid(), (slot + n - 1) / atlas_grid());
            }
        }
        assert!(seen.iter().all(|&s| s < atlas_grid() * atlas_grid() - 1));
    }

    /// 2x2 dokuluk atlas, her doku tek renk: her seviyede her piksel kendi
    /// dokusunun rengi olmali (komsu doku sizmaz).
    #[test]
    fn mip_chain_keeps_tiles_isolated() {
        let (tile, grid) = (16u32, 2u32);
        let size = tile * grid;
        let colors = [[255u8, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [10, 20, 30, 128]];
        let mut base = vec![0u8; (size * size * 4) as usize];
        for y in 0..size {
            for x in 0..size {
                let t = ((y / tile) * grid + x / tile) as usize;
                let i = ((y * size + x) * 4) as usize;
                base[i..i + 4].copy_from_slice(&colors[t]);
            }
        }
        let chain = build_mip_chain(&base, size, tile, 99);
        // 16 -> 8, 4, 2, 1: dort seviye, doku 1 pikselden kuculmez
        assert_eq!(chain.len(), 4);
        for (s, bytes) in &chain {
            let t = s / grid;
            assert_eq!(bytes.len() as u32, s * s * 4);
            for y in 0..*s {
                for x in 0..*s {
                    let want = colors[((y / t) * grid + x / t) as usize];
                    let i = ((y * s + x) * 4) as usize;
                    assert_eq!(&bytes[i..i + 4], &want, "seviye {s}, piksel ({x},{y})");
                }
            }
        }
    }

    /// Desenli doku: kutu ortalamasi dogru ve seviye siniri uygulanir
    #[test]
    fn mip_chain_box_filter_and_limit() {
        let mut base = vec![0u8; 64];
        for y in 0..4 {
            for x in 0..4 {
                // Satranc: 0 ve 200 -> ortalama 100
                let v = if (x + y) % 2 == 0 { 200 } else { 0 };
                let i = (y * 4 + x) * 4;
                base[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        let chain = build_mip_chain(&base, 4, 4, 1);
        assert_eq!(chain.len(), 1);
        assert_eq!(chain[0].0, 2);
        assert!(chain[0].1.chunks(4).all(|p| p == [100, 100, 100, 255]));
    }

    #[test]
    fn mip_levels_follow_setting_and_tile() {
        assert_eq!(mip_levels_for(0, 16), 0);
        assert_eq!(mip_levels_for(1, 16), 2);
        assert_eq!(mip_levels_for(2, 16), 4);
        assert_eq!(mip_levels_for(MIPMAP_MAX, 16), 4);
        assert_eq!(mip_levels_for(MIPMAP_MAX, 256), 8);
        // 64 piksel (16'lik dokular 4x buyutulmus): seviyeler 16'ya gore
        assert_eq!(mip_levels_for(1, 64), 4);
        assert_eq!(mip_levels_for(2, 64), 6);
        assert_eq!(mip_levels_for(1, 256), 6);
        assert_eq!(mip_levels_for(99, 32), 5);
    }

    /// Kenar boslukli yerlesim: bosluk dokunun tekrari (filtre tassa da ayni
    /// doku okunur), ters islem dokulari geri verir, mip zinciri yuvalari
    /// karistirmaz.
    #[test]
    fn padded_atlas_wraps_and_roundtrips() {
        let (grid, tile) = (2usize, 4u32);
        // Her doku: piksel = (yuva, x, y, 255)
        let tiles: Vec<Image> = (0..4u8)
            .map(|slot| {
                let mut img = Image::gen_image_color(4, 4, WHITE);
                for y in 0..4u8 {
                    for x in 0..4u8 {
                        let i = ((y as usize) * 4 + x as usize) * 4;
                        img.bytes[i..i + 4].copy_from_slice(&[slot, x, y, 255]);
                    }
                }
                img
            })
            .collect();
        let atlas = compose_atlas(tiles.iter().enumerate(), grid, tile, true);
        assert_eq!(atlas.width, 16);
        let px = |x: u32, y: u32| {
            let i = ((y * 16 + x) * 4) as usize;
            [atlas.bytes[i], atlas.bytes[i + 1], atlas.bytes[i + 2]]
        };
        // Yuva 0: doku (2,2)'den baslar; sol ust bosluk dokunun sag alt kosesi
        assert_eq!(px(2, 2), [0, 0, 0]);
        assert_eq!(px(0, 0), [0, 2, 2]);
        assert_eq!(px(7, 7), [0, 1, 1]);
        // Yuva 3 (sag alt): ayni duzen
        assert_eq!(px(8 + 2, 8 + 2), [3, 0, 0]);
        assert_eq!(px(8 + 7, 8), [3, 1, 2]);
        let back = extract_tiles(&atlas, grid, tile, true);
        for (a, b) in back.iter().zip(&tiles) {
            assert_eq!(a.bytes, b.bytes);
        }
        let plain = compose_atlas(tiles.iter().enumerate(), grid, tile, false);
        let back = extract_tiles(&plain, grid, tile, false);
        assert_eq!(back[3].bytes, tiles[3].bytes);
        // Kucuk seviyelerde her yuva yalniz kendi rengini tasir
        let chain = build_mip_chain(&atlas.bytes, 16, 8, 2);
        assert_eq!(chain.len(), 2);
        let (s, bytes) = &chain[1];
        for y in 0..*s {
            for x in 0..*s {
                let slot = ((y / 2) * 2 + x / 2) as u8;
                assert_eq!(bytes[((y * s + x) * 4) as usize], slot);
            }
        }
    }

    /// Shader adaylari: mipmap'li surumler once, duz GLSL 100 en sonda
    #[test]
    fn shader_candidates_order() {
        let v = "#version 100\nattribute vec3 position;\nvoid main() {}";
        let f = "#version 100\nvoid main() { gl_FragColor = ATLAS_SAMPLE(T, c, g); }";
        let support = miniquad::GlslSupport { v330: true, v100: true, ..Default::default() };
        let c = chunk_shader_sources(&support, v, f);
        assert_eq!(c.len(), 3);
        assert!(c[0].0.starts_with("#version 330\n") && c[0].2);
        assert!(c[0].1.contains("textureGrad"));
        assert!(c[1].1.contains("GL_OES_standard_derivatives") && c[1].2);
        assert!(!c[2].2 && c[2].1.contains("texture2D(s, c)"));
        // Her kaynakta tek #version satiri kalir
        for (vs, fs, _) in &c {
            assert_eq!(vs.matches("#version").count(), 1);
            assert_eq!(fs.matches("#version").count(), 1);
        }
    }
}
