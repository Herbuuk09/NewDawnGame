//! Blockbench (.bbmodel) modelli canlilar.
//!
//! Her .bbmodel dosyasi bir canli turudur; adi dosyanin adidir. Aranan
//! klasorler (oyun klasorune gore): `assets/models/` ve `models/`. Ayrica
//! exe'ye gomulu `test_block` canlisi her zaman vardir.
//!
//! Desteklenen: "cube" (kup) ve "mesh" elemanlari, eleman donmesi (origin
//! etrafinda), dosyaya gomulu ilk doku (PNG). Animasyonlar okunmaz.
//! Olcu: 16 piksel = 1 blok. Modelin tabani yere oturtulur, x / z'de ortalanir.
//! Blockbench'te modelin onu kuzeye (-Z) bakar; oyunda canlinin onu +Z oldugu
//! icin model 180 derece cevrilir.
use macroquad::prelude::*;
use std::sync::{Arc, RwLock};

/// Gomulu test canlisi (kullanicinin ilk modeli)
const TEST_BLOCK: &[u8] = include_bytes!("test_block.bbmodel");
/// Gomulu test canlisinin adi
pub const TEST_BLOCK_NAME: &str = "test_block";
/// En fazla canli turu (ag numarasi u8: CUSTOM_WIRE_BASE + sira)
pub const MAX_MODELS: usize = 200;

/// Dokulu bir ucgen: (konum, uv) x 3. Konum blok cinsinden, model yerel
/// ekseninde (+Z ileri, +Y yukari, taban y = 0).
pub type Tri = [(Vec3, Vec2); 3];

pub struct ModelDef {
    pub name: String,
    pub tris: Vec<Tri>,
    /// Gomulu doku (PNG baytlari); yoksa beyaz cizilir
    pub png: Option<Vec<u8>>,
    /// Model kutusu (blok)
    pub min: Vec3,
    pub max: Vec3,
}

impl ModelDef {
    /// Carpisma kutusunun yari genisligi
    pub fn half_width(&self) -> f32 {
        let w = self.min.x.abs().max(self.max.x.abs()).max(self.min.z.abs()).max(self.max.z.abs());
        w.clamp(0.15, 1.5)
    }

    /// Carpisma kutusunun boyu
    pub fn height(&self) -> f32 {
        (self.max.y - self.min.y).clamp(0.25, 3.0)
    }
}

fn vec3_of(v: &serde_json::Value) -> Option<Vec3> {
    let a = v.as_array()?;
    let f = |i: usize| a.get(i).and_then(|x| x.as_f64()).map(|x| x as f32);
    Some(vec3(f(0)?, f(1)?, f(2)?))
}

/// Blockbench donmesi (derece, X sonra Y sonra Z; origin etrafinda)
fn rotation_of(e: &serde_json::Value) -> Mat4 {
    let r = e.get("rotation").and_then(vec3_of).unwrap_or(Vec3::ZERO);
    let o = e.get("origin").and_then(vec3_of).unwrap_or(Vec3::ZERO);
    Mat4::from_translation(o)
        * Mat4::from_rotation_z(r.z.to_radians())
        * Mat4::from_rotation_y(r.y.to_radians())
        * Mat4::from_rotation_x(r.x.to_radians())
        * Mat4::from_translation(-o)
}

/// Dortgenin koselerini duzlemde aci sirasina dizer (Blockbench mesh'inde
/// koseler karisik sirada olabilir)
fn sort_quad(p: [Vec3; 4], uv: [Vec2; 4]) -> ([Vec3; 4], [Vec2; 4]) {
    let c = (p[0] + p[1] + p[2] + p[3]) / 4.0;
    let mut n = Vec3::ZERO;
    for i in 0..4 {
        n += (p[i] - c).cross(p[(i + 1) % 4] - c);
    }
    if n.length_squared() < 1e-12 {
        n = (p[1] - p[0]).cross(p[2] - p[0]);
    }
    let n = n.normalize_or_zero();
    let u = (p[0] - c).normalize_or_zero();
    let w = n.cross(u);
    let mut idx = [0usize, 1, 2, 3];
    idx.sort_by(|&a, &b| {
        let ang = |i: usize| {
            let d = p[i] - c;
            d.dot(w).atan2(d.dot(u))
        };
        ang(a).partial_cmp(&ang(b)).unwrap_or(std::cmp::Ordering::Equal)
    });
    (idx.map(|i| p[i]), idx.map(|i| uv[i]))
}

/// .bbmodel dosyasini okur. Bozuksa / bos ise None.
pub fn parse(bytes: &[u8], name: &str) -> Option<ModelDef> {
    let d: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let res = d.get("resolution");
    let rw = res.and_then(|r| r.get("width")).and_then(|v| v.as_f64()).unwrap_or(16.0) as f32;
    let rh = res.and_then(|r| r.get("height")).and_then(|v| v.as_f64()).unwrap_or(16.0) as f32;
    // Ilk dokunun UV olcusu (yoksa proje cozunurlugu)
    let tex = d.get("textures").and_then(|t| t.as_array()).and_then(|t| t.first());
    let uvw = tex.and_then(|t| t.get("uv_width")).and_then(|v| v.as_f64()).map_or(rw, |v| v as f32).max(1.0);
    let uvh = tex.and_then(|t| t.get("uv_height")).and_then(|v| v.as_f64()).map_or(rh, |v| v as f32).max(1.0);
    let png = tex
        .and_then(|t| t.get("source"))
        .and_then(|s| s.as_str())
        .and_then(|s| s.split_once("base64,"))
        .and_then(|(_, b)| crate::protocol::base64_decode(b));
    let to_uv = |u: f32, v: f32| vec2(u / uvw, v / uvh);

    let mut tris: Vec<Tri> = Vec::new();
    let quad = |p: [Vec3; 4], uv: [Vec2; 4], tris: &mut Vec<Tri>| {
        tris.push([(p[0], uv[0]), (p[1], uv[1]), (p[2], uv[2])]);
        tris.push([(p[0], uv[0]), (p[2], uv[2]), (p[3], uv[3])]);
    };
    for e in d.get("elements").and_then(|e| e.as_array())? {
        if e.get("visibility").and_then(|v| v.as_bool()) == Some(false) {
            continue;
        }
        let rot = rotation_of(e);
        let faces = e.get("faces").and_then(|f| f.as_object());
        match e.get("type").and_then(|t| t.as_str()).unwrap_or("cube") {
            "mesh" => {
                let Some(verts) = e.get("vertices").and_then(|v| v.as_object()) else {
                    continue;
                };
                let origin = e.get("origin").and_then(vec3_of).unwrap_or(Vec3::ZERO);
                let pos = |key: &str| verts.get(key).and_then(vec3_of).map(|v| rot.transform_point3(origin + v));
                for f in faces.into_iter().flat_map(|f| f.values()) {
                    let keys: Vec<&str> = f
                        .get("vertices")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().filter_map(|k| k.as_str()).collect())
                        .unwrap_or_default();
                    let uvs = f.get("uv").and_then(|u| u.as_object());
                    let corner = |k: &str| -> Option<(Vec3, Vec2)> {
                        let uv = uvs.and_then(|u| u.get(k)).and_then(|a| a.as_array());
                        let g = |i: usize| uv.and_then(|a| a.get(i)).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                        Some((pos(k)?, to_uv(g(0), g(1))))
                    };
                    let c: Vec<(Vec3, Vec2)> = keys.iter().filter_map(|k| corner(k)).collect();
                    match c.len() {
                        3 => tris.push([c[0], c[1], c[2]]),
                        4 => {
                            let (p, uv) = sort_quad([c[0].0, c[1].0, c[2].0, c[3].0], [c[0].1, c[1].1, c[2].1, c[3].1]);
                            quad(p, uv, &mut tris);
                        }
                        _ => {} // 2 koseli (kenar) yuzler cizilmez
                    }
                }
            }
            _ => {
                let (Some(a), Some(b)) = (e.get("from").and_then(vec3_of), e.get("to").and_then(vec3_of)) else {
                    continue;
                };
                let infl = e.get("inflate").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let (lo, hi) = (a.min(b) - Vec3::splat(infl), a.max(b) + Vec3::splat(infl));
                let p = |x: f32, y: f32, z: f32| rot.transform_point3(vec3(x, y, z));
                // Disaridan bakana gore [sol-ust, sag-ust, sag-alt, sol-alt]
                let corners = |face: &str| -> [Vec3; 4] {
                    match face {
                        "north" => [p(hi.x, hi.y, lo.z), p(lo.x, hi.y, lo.z), p(lo.x, lo.y, lo.z), p(hi.x, lo.y, lo.z)],
                        "south" => [p(lo.x, hi.y, hi.z), p(hi.x, hi.y, hi.z), p(hi.x, lo.y, hi.z), p(lo.x, lo.y, hi.z)],
                        "east" => [p(hi.x, hi.y, hi.z), p(hi.x, hi.y, lo.z), p(hi.x, lo.y, lo.z), p(hi.x, lo.y, hi.z)],
                        "west" => [p(lo.x, hi.y, lo.z), p(lo.x, hi.y, hi.z), p(lo.x, lo.y, hi.z), p(lo.x, lo.y, lo.z)],
                        "up" => [p(lo.x, hi.y, lo.z), p(hi.x, hi.y, lo.z), p(hi.x, hi.y, hi.z), p(lo.x, hi.y, hi.z)],
                        _ => [p(lo.x, lo.y, hi.z), p(hi.x, lo.y, hi.z), p(hi.x, lo.y, lo.z), p(lo.x, lo.y, lo.z)],
                    }
                };
                for (face, f) in faces.into_iter().flat_map(|f| f.iter()) {
                    if f.get("texture").is_some_and(|t| t.is_null()) {
                        continue;
                    }
                    let uv = f.get("uv").and_then(|u| u.as_array());
                    let g = |i: usize| uv.and_then(|a| a.get(i)).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                    let (u0, v0, u1, v1) = (g(0), g(1), g(2), g(3));
                    let mut uvs = [to_uv(u0, v0), to_uv(u1, v0), to_uv(u1, v1), to_uv(u0, v1)];
                    let turns = (f.get("rotation").and_then(|r| r.as_f64()).unwrap_or(0.0) / 90.0).round() as usize % 4;
                    uvs.rotate_right(turns);
                    quad(corners(face), uvs, &mut tris);
                }
            }
        }
    }
    if tris.is_empty() {
        return None;
    }
    // Piksel -> blok, 180 derece cevir (Blockbench onu -Z), tabani yere oturt
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for t in &mut tris {
        for (p, _) in t.iter_mut() {
            *p = vec3(-p.x, p.y, -p.z) / 16.0;
            min = min.min(*p);
            max = max.max(*p);
        }
    }
    let shift = vec3(-(min.x + max.x) / 2.0, -min.y, -(min.z + max.z) / 2.0);
    for t in &mut tris {
        for (p, _) in t.iter_mut() {
            *p += shift;
        }
    }
    Some(ModelDef { name: name.to_string(), tris, png, min: min + shift, max: max + shift })
}

/// Modellerin arandigi klasorler. Engine yeni modeli `models/` icine koyar.
pub fn model_dirs() -> Vec<std::path::PathBuf> {
    let base = crate::paths::game_dir();
    vec![base.join("assets").join("models"), base.join("models")]
}

/// Engine'in yeni model kopyaladigi klasor
pub fn user_model_dir() -> std::path::PathBuf {
    crate::paths::game_dir().join("models")
}

/// Bir .bbmodel dosyasi gomulu test modeliyle ayni mi (tekrar eklenmez)
pub fn is_embedded_test(bytes: &[u8]) -> bool {
    bytes == TEST_BLOCK
}

static REGISTRY: RwLock<Option<Arc<Vec<ModelDef>>>> = RwLock::new(None);
/// Her yeniden yuklemede artar (GPU doku onbellegi tazelensin)
static GENERATION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Modelleri diskten yeniden okur (engine yeni model ekleyince / silince).
/// Ayni adli modeller ayni sirayi korumaz: eski sira numarali canlilar
/// listede yoksa gorunmez.
pub fn reload() {
    let fresh = Arc::new(scan());
    if let Ok(mut r) = REGISTRY.write() {
        *r = Some(fresh);
    }
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Butun canli modelleri (ilk cagrida okunur). Sira sabit: test_block, sonra
/// dosya adina gore. Gomulu modelle ayni icerikli dosya tekrar eklenmez.
pub fn registry() -> Arc<Vec<ModelDef>> {
    if let Some(r) = REGISTRY.read().ok().and_then(|r| r.clone()) {
        return r;
    }
    reload();
    REGISTRY.read().ok().and_then(|r| r.clone()).unwrap_or_default()
}

/// Model dosyalarini tarar ve okur
fn scan() -> Vec<ModelDef> {
    {
        let mut out: Vec<ModelDef> = parse(TEST_BLOCK, TEST_BLOCK_NAME).into_iter().collect();
        let mut files: Vec<std::path::PathBuf> = model_dirs()
            .iter()
            .filter_map(|d| std::fs::read_dir(d).ok())
            .flat_map(|rd| rd.flatten().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("bbmodel")))
            .collect();
        files.sort();
        for path in files {
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            if bytes == TEST_BLOCK {
                continue;
            }
            let name = path.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            if name.is_empty() || out.iter().any(|m| m.name == name) || out.len() >= MAX_MODELS {
                continue;
            }
            match parse(&bytes, &name) {
                Some(m) => out.push(m),
                None => eprintln!("Model okunamadi: {}", path.display()),
            }
        }
        out
    }
}

/// Ada gore canli turu (sirasi)
pub fn find(name: &str) -> Option<u8> {
    registry().iter().position(|m| m.name.eq_ignore_ascii_case(name)).map(|i| i as u8)
}

thread_local! {
    /// Modellerin GPU dokulari (ilk cizimde yuklenir)
    static TEXTURES: std::cell::RefCell<(u32, Vec<Option<Texture2D>>)> = const { std::cell::RefCell::new((u32::MAX, Vec::new())) };
}

/// `index`. modeli `m` donusumuyle cizer. `tint`: isik ve vurulma kizarmasi.
pub fn draw_model(index: u8, m: &Mat4, red: f32, brightness: f32) {
    let reg = registry();
    let Some(def) = reg.get(index as usize) else {
        return;
    };
    let generation = GENERATION.load(std::sync::atomic::Ordering::Relaxed);
    let texture = TEXTURES.with(|t| {
        let mut t = t.borrow_mut();
        if t.0 != generation || t.1.len() != reg.len() {
            t.0 = generation;
            t.1 = reg
                .iter()
                .map(|d| {
                    let img = d.png.as_ref().and_then(|b| Image::from_file_with_format(b, Some(ImageFormat::Png)).ok())?;
                    let tex = Texture2D::from_image(&img);
                    tex.set_filter(FilterMode::Nearest);
                    Some(tex)
                })
                .collect();
        }
        t.1.get(index as usize).cloned().flatten()
    });
    let l = vec3(0.4, 1.0, 0.3).normalize();
    let red = red.clamp(0.0, 1.0) * 0.6;
    let mut vertices = Vec::with_capacity(def.tris.len() * 3);
    let mut indices: Vec<u16> = Vec::with_capacity(def.tris.len() * 3);
    let flush = |vertices: &mut Vec<Vertex>, indices: &mut Vec<u16>| {
        if indices.is_empty() {
            return;
        }
        draw_mesh(&Mesh {
            vertices: std::mem::take(vertices),
            indices: std::mem::take(indices),
            texture: texture.clone(),
        });
    };
    for t in &def.tris {
        if vertices.len() + 3 > crate::MAX_DRAW_VERTICES - 64 {
            flush(&mut vertices, &mut indices);
        }
        let p = t.map(|(p, _)| m.transform_point3(p));
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        // Iki yuzlu cizilir: isik normalin yonunden bagimsiz
        let shade = (0.6 + 0.4 * n.dot(l).abs()) * brightness;
        let c = Color::new(shade.min(1.0) * (1.0 - red) + red, shade.min(1.0) * (1.0 - red), shade.min(1.0) * (1.0 - red), 1.0);
        let base = vertices.len() as u16;
        for (k, (_, uv)) in t.iter().enumerate() {
            vertices.push(Vertex::new2(p[k], *uv, c));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    flush(&mut vertices, &mut indices);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_block_model_parses_and_sits_on_ground() {
        let m = parse(TEST_BLOCK, TEST_BLOCK_NAME).expect("gomulu model okunmali");
        assert!(m.tris.len() > 20);
        assert!(m.png.is_some(), "gomulu doku");
        assert!(m.min.y.abs() < 1e-4, "taban yerde");
        assert!(m.height() > 0.25 && m.half_width() > 0.1);
        assert!(m.tris.iter().flatten().all(|(p, uv)| p.is_finite() && uv.is_finite()));
    }

    #[test]
    fn cube_element_makes_twelve_triangles() {
        let json = br#"{"resolution":{"width":16,"height":16},"elements":[{"type":"cube","from":[-8,0,-8],"to":[8,16,8],"origin":[0,0,0],
            "faces":{"north":{"uv":[0,0,16,16],"texture":0},"south":{"uv":[0,0,16,16],"texture":0},"east":{"uv":[0,0,16,16],"texture":0},
            "west":{"uv":[0,0,16,16],"texture":0},"up":{"uv":[0,0,16,16],"texture":0},"down":{"uv":[0,0,16,16],"texture":0}}}]}"#;
        let m = parse(json, "kup").unwrap();
        assert_eq!(m.tris.len(), 12);
        assert!((m.height() - 1.0).abs() < 1e-5 && (m.half_width() - 0.5).abs() < 1e-5);
        assert!(parse(b"bozuk", "x").is_none());
    }
}
