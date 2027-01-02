//! Dokulu blok kupleri ve kupleri tek cizimde toplayan `CubeBatch`.
use super::*;

/// Kup yuzlerinin sirasi (`draw_block_cube_faces`): +X, -X, ust, alt, +Z, -Z
pub const CUBE_FACES: usize = 6;

/// Blogun kup yuzlerinin dokulari, `draw_block_cube_faces` sirasiyla. Doku
/// tablosu (blok, dunya yonu) anahtarlidir (0 ust, 1 alt, 2 +X, 3 -X, 4 +Z,
/// 5 -Z; bkz. resource_packs::block_net). Eksik yuz blogun baska bir yuzunu
/// kullanir; hic dokusu yoksa None.
pub fn block_cube_textures(textures: &HashMap<(u8, u8), Texture2D>, id: u8) -> Option<[&Texture2D; CUBE_FACES]> {
    let any = [4u8, 2, 0, 1, 3, 5].iter().find_map(|d| textures.get(&(id, *d)))?;
    let get = |dir: u8| textures.get(&(id, dir)).unwrap_or(any);
    Some([get(2), get(3), get(0), get(1), get(4), get(5)])
}

/// Yuz basina dokulu kup. Sira: +X, -X, ust (+Y), alt (-Y), +Z, -Z.
/// macroquad'in `draw_cube`'u yan yuzlerde v = 0'i ALTA koyar (dokular ters
/// cikar); burada dunya mesh'iyle birebir ayni UV (world/mesh.rs): yan
/// yuzlerde kose sirasi [sag-alt, sag-ust, sol-ust, sol-alt] (disaridan
/// bakana gore), v = 0 USTTE, u = 0 SOLDA; ust ve alt yuzlerde u +X'e, v +Z'ye
/// dogru artar. Boylece blok dokulari (blok, yon) tablosundan aynen konur ve
/// elde / yerde dunyadaki gibi gorunur. Ayni dokuyu kullanan ardisik yuzler
/// tek cizimde gider.
pub fn draw_block_cube_faces(center: Vec3, size: Vec3, textures: [&Texture2D; CUBE_FACES], color: Color) {
    let mut batch = CubeBatch::new();
    batch.block_cube(&Mat4::IDENTITY, center, size, textures, color);
}

/// Kup yuzlerinin koseleri ve UV'leri (`draw_block_cube_faces` sirasi)
pub fn block_cube_corners(center: Vec3, size: Vec3) -> [([Vec3; 4], [[f32; 2]; 4]); CUBE_FACES] {
    let (min, max) = (center - size * 0.5, center + size * 0.5);
    const SIDE_UV: [[f32; 2]; 4] = [[1.0, 1.0], [1.0, 0.0], [0.0, 0.0], [0.0, 1.0]];
    const TOP_UV: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
    const BOTTOM_UV: [[f32; 2]; 4] = [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
    [
        ([vec3(max.x, min.y, min.z), vec3(max.x, max.y, min.z), vec3(max.x, max.y, max.z), vec3(max.x, min.y, max.z)], SIDE_UV),
        ([vec3(min.x, min.y, max.z), vec3(min.x, max.y, max.z), vec3(min.x, max.y, min.z), vec3(min.x, min.y, min.z)], SIDE_UV),
        ([vec3(min.x, max.y, min.z), vec3(min.x, max.y, max.z), vec3(max.x, max.y, max.z), vec3(max.x, max.y, min.z)], TOP_UV),
        ([vec3(min.x, min.y, max.z), vec3(min.x, min.y, min.z), vec3(max.x, min.y, min.z), vec3(max.x, min.y, max.z)], BOTTOM_UV),
        ([vec3(max.x, min.y, max.z), vec3(max.x, max.y, max.z), vec3(min.x, max.y, max.z), vec3(min.x, min.y, max.z)], SIDE_UV),
        ([vec3(min.x, min.y, min.z), vec3(min.x, max.y, min.z), vec3(max.x, max.y, min.z), vec3(max.x, min.y, min.z)], SIDE_UV),
    ]
}

/// Kup biriktirici: yuzler dokularina gore toplanir, koseler CPU'da
/// donusturulur (model matrisi yok). Boylece yerdeki butun esyalar doku
/// basina TEK cizimde gider; eskiden esya / kopya / yuz grubu basina ayri
/// cizim vardi ve macroquad her ayri cizim icin hic geri vermedigi bir GPU
/// tamponu acar (bkz. main.rs MAX_DRAW_VERTICES). Birakilinca (ya da
/// `flush`) cizer.
pub struct CubeBatch {
    /// (doku, koseler, indeksler); None = dokusuz (duz renk)
    parts: Vec<(Option<Texture2D>, Vec<Vertex>, Vec<u16>)>,
}

thread_local! {
    /// Dunyada cizilenlerin (hayvan, oyuncu, esya, mesale...) isik rengi:
    /// biriktiriciye eklenen her kosenin rengiyle carpilir. Arayuzde beyaz.
    pub(super) static LIGHT_TINT: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([1.0, 1.0, 1.0]) };
}

/// Bundan sonra eklenen kupler bu isikla boyanir (bkz. render::SceneLight::tint)
pub fn set_light_tint(c: Color) {
    LIGHT_TINT.with(|t| t.set([c.r, c.g, c.b]));
}

/// Isik rengini kaldirir (arayuz cizimi oncesi)
pub fn clear_light_tint() {
    LIGHT_TINT.with(|t| t.set([1.0, 1.0, 1.0]));
}

pub(super) fn tinted(c: Color) -> Color {
    let t = LIGHT_TINT.with(|t| t.get());
    Color::new(c.r * t[0], c.g * t[1], c.b * t[2], c.a)
}

impl CubeBatch {
    pub fn new() -> Self {
        CubeBatch { parts: Vec::new() }
    }

    /// Bu dokunun biriktirme kovasi; dolmak uzereyse once cizilir
    fn part(&mut self, texture: Option<&Texture2D>, verts: usize) -> &mut (Option<Texture2D>, Vec<Vertex>, Vec<u16>) {
        let i = match self.parts.iter().position(|p| p.0.as_ref() == texture) {
            Some(i) => i,
            None => {
                self.parts.push((texture.cloned(), Vec::new(), Vec::new()));
                self.parts.len() - 1
            }
        };
        if self.parts[i].1.len() + verts > crate::MAX_DRAW_VERTICES - 64 {
            Self::draw_part(&mut self.parts[i]);
        }
        &mut self.parts[i]
    }

    /// Biriken ucgenler (ekrandaki yerleri icin)
    pub fn triangles(&self) -> impl Iterator<Item = [Vertex; 3]> + '_ {
        self.parts.iter().flat_map(|p| p.2.chunks_exact(3).map(|i| [0, 1, 2].map(|k| p.1[i[k] as usize])))
    }

    fn draw_part(p: &mut (Option<Texture2D>, Vec<Vertex>, Vec<u16>)) {
        if p.2.is_empty() {
            return;
        }
        let mesh = Mesh {
            vertices: std::mem::take(&mut p.1),
            indices: std::mem::take(&mut p.2),
            texture: p.0.clone(),
        };
        draw_mesh(&mesh);
        p.1 = mesh.vertices;
        p.2 = mesh.indices;
        p.1.clear();
        p.2.clear();
    }

    /// Hazir koseli ucgen (koseler dunya ekseninde)
    pub fn tri(&mut self, texture: Option<&Texture2D>, mut v: [Vertex; 3]) {
        let t = LIGHT_TINT.with(|t| t.get());
        if t != [1.0, 1.0, 1.0] {
            for vx in v.iter_mut() {
                for k in 0..3 {
                    vx.color[k] = (vx.color[k] as f32 * t[k]).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        let (_, verts, idx) = self.part(texture, 3);
        let base = verts.len() as u16;
        verts.extend_from_slice(&v);
        idx.extend_from_slice(&[base, base + 1, base + 2]);
    }

    /// Dunyadaki yonune gore golgelenen dortgen
    pub fn shaded_quad(&mut self, texture: Option<&Texture2D>, m: &Mat4, corners: [Vec3; 4], uv: [[f32; 2]; 4]) {
        self.quad(texture, m, corners, uv, shaded(m, corners, WHITE));
    }

    pub(super) fn quad(&mut self, texture: Option<&Texture2D>, m: &Mat4, corners: [Vec3; 4], uv: [[f32; 2]; 4], color: Color) {
        let color = tinted(color);
        let (_, v, i) = self.part(texture, 4);
        let base = v.len() as u16;
        for k in 0..4 {
            v.push(Vertex::new2(m.transform_point3(corners[k]), vec2(uv[k][0], uv[k][1]), color));
        }
        i.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Ayni dokudan cok sayida dortgen (`quad` gibi); renkler isikla carpilmis gelir
    pub(super) fn quads<'a>(&mut self, texture: &Texture2D, m: &Mat4, quads: impl Iterator<Item = (&'a [Vec3; 4], &'a [[f32; 2]; 4], Color)>) {
        let part = self.part(Some(texture), 4);
        for (corners, uv, color) in quads {
            if part.1.len() + 4 > crate::MAX_DRAW_VERTICES - 64 {
                Self::draw_part(part);
            }
            let base = part.1.len() as u16;
            part.1.extend([0, 1, 2, 3].map(|k| Vertex::new2(m.transform_point3(corners[k]), Vec2::from(uv[k]), color)));
            part.2.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
    }

    /// Yuz basina dokulu kup (`draw_block_cube_faces` ile ayni geometri / UV)
    pub fn block_cube(&mut self, m: &Mat4, center: Vec3, size: Vec3, textures: [&Texture2D; CUBE_FACES], color: Color) {
        for (f, (corners, uv)) in block_cube_corners(center, size).into_iter().enumerate() {
            self.quad(Some(textures[f]), m, corners, uv, color);
        }
    }

    /// Dokusuz duz renkli kup (macroquad `draw_cube(.., None, ..)` ile ayni yuzler)
    pub fn color_cube(&mut self, m: &Mat4, center: Vec3, size: Vec3, color: Color) {
        let (min, max) = (center - size * 0.5, center + size * 0.5);
        const UV: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let faces = [
            [vec3(min.x, min.y, max.z), vec3(max.x, min.y, max.z), vec3(max.x, max.y, max.z), vec3(min.x, max.y, max.z)],
            [vec3(min.x, min.y, min.z), vec3(max.x, min.y, min.z), vec3(max.x, max.y, min.z), vec3(min.x, max.y, min.z)],
            [vec3(min.x, max.y, min.z), vec3(min.x, max.y, max.z), vec3(max.x, max.y, max.z), vec3(max.x, max.y, min.z)],
            [vec3(min.x, min.y, min.z), vec3(min.x, min.y, max.z), vec3(max.x, min.y, max.z), vec3(max.x, min.y, min.z)],
            [vec3(max.x, min.y, min.z), vec3(max.x, max.y, min.z), vec3(max.x, max.y, max.z), vec3(max.x, min.y, max.z)],
            [vec3(min.x, min.y, min.z), vec3(min.x, max.y, min.z), vec3(min.x, max.y, max.z), vec3(min.x, min.y, max.z)],
        ];
        for corners in faces {
            self.quad(None, m, corners, UV, color);
        }
    }

    /// Biriken her seyi cizer (dokulara gore, ilk gorulme sirasiyla)
    pub fn flush(&mut self) {
        for p in &mut self.parts {
            Self::draw_part(p);
        }
    }
}

impl Drop for CubeBatch {
    fn drop(&mut self) {
        self.flush();
    }
}
