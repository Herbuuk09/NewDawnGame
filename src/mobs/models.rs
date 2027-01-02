//! Blockbench (.bbmodel) modelleri: canlilar ve oyuncu.
//!
//! Her .bbmodel dosyasi bir modeldir; adi dosyanin adidir. Tek klasor:
//! `<oyun klasoru>/assets/models/`. Exe'ye gomulu model yoktur: oyuncu
//! (`player`), inek (`cow`), koyun (`sheep`) de bu klasordeki dosyalardir;
//! silinen model oyundan gider. Launcher eksik modelleri release'teki
//! modeller.zip'ten yazar.
//!
//! Desteklenen: "cube" (kup) ve "mesh" elemanlari, eleman donmesi (origin
//! etrafinda), gruplar (kemikler: ad, pivot, donme, ic ice), dosyaya gomulu
//! ilk doku (PNG). Animasyonlar okunmaz; kod gruplari ada gore oynatir
//! (`draw_model_posed`).
//! Olcu: 16 birim = 1 blok; model kimligi (File > Project > Model Identifier)
//! `olcek25` ise 25 birim = 1 blok (oyunun kendi canlilari).
//! Modelin tabani yere oturtulur, x / z'de ortalanir.
//! Blockbench'te modelin onu kuzeye (-Z) bakar; oyunda canlinin onu +Z oldugu
//! icin model 180 derece cevrilir.
use crate::character::CubeBatch;
use macroquad::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

/// Oyunun kendi canlilarinin model adlari (dosya adlari)
pub const PLAYER_NAME: &str = "player";
/// Cesetten kalan iskelet: oyuncuyla ayni gruplar
pub const SKELETON_NAME: &str = "skeleton";
/// Dosyasi olmayan kurulumlar icin gomulu kopya
const SKELETON_FILE: &[u8] = include_bytes!("../../assets/models/skeleton.bbmodel");
/// Oyunun kendi modelleri: diskte eski bir surumun dagitilan dosyasi
/// duruyorsa (launcher var olan modele dokunmaz) onun yerine bunlar kullanilir
const CURRENT_MODELS: [(&str, &[u8]); 3] = [
    ("player", include_bytes!("../../assets/models/player.bbmodel")),
    ("cow", include_bytes!("../../assets/models/cow.bbmodel")),
    ("sheep", include_bytes!("../../assets/models/sheep.bbmodel")),
];
/// 0.14.0 - 0.28.0 ile dagitilan, sonra degisen model ve dokular: (uzunluk, FNV-1a)
const OLD_RELEASED: [(usize, u64); 8] = [
    (10990, 0xb07ec7afa367d4fc), // cow.bbmodel
    (19037, 0x938d40f9dd604fac), // player.bbmodel
    (41936, 0x7c2d1da771bdb13a), // player.bbmodel (0.21 - 0.28)
    (6696, 0x356a7d177ca03afc),  // sheep.bbmodel (0.14 - 0.16)
    (8471, 0x3c61a793b97d96d5),  // sheep.bbmodel
    (112, 0x55325dd0d16ac448),   // textures/cow.png
    (146, 0xbb71eb26db1e2f84),   // textures/player.png
    (579, 0x416d855e265a2bbe),   // textures/sheep.png
];
pub const COW_NAME: &str = "cow";
pub const SHEEP_NAME: &str = "sheep";
pub const ZOMBIE_NAME: &str = "zombie";
/// En fazla canli turu (ag numarasi u8: CUSTOM_WIRE_BASE + sira)
pub const MAX_MODELS: usize = 200;
/// Oyuncunun renk maskesi olan ikinci dokunun adi (bkz. builtin::TintMap)
const MASK_TEXTURE: &str = "renk_maskesi";

/// Dokulu bir ucgen: (konum, uv) x 3. Konum blok cinsinden, model yerel
/// ekseninde (+Z ileri, +Y yukari, taban y = 0). Koseler disaridan bakana
/// gore saat yonunun tersine dizilir (normal disari bakar).
pub type Tri = [(Vec3, Vec2); 3];

/// Modelin bir parcasi (Blockbench grubu / kemik)
pub struct Part {
    /// Grubun adi (gruba girmeyen elemanlar: kok parca, ad "")
    pub name: String,
    /// Donme noktasi (blok, model ekseninde)
    pub pivot: Vec3,
    /// Ust parca (sirasi her zaman bu parcadan once)
    pub parent: Option<usize>,
    pub tris: Vec<Tri>,
}

pub struct ModelDef {
    pub name: String,
    /// Butun ucgenler (durus pozu)
    pub tris: Vec<Tri>,
    /// Parcalar: 0 = kok, sonra gruplar (ust grup alt gruptan once)
    pub parts: Vec<Part>,
    /// Gomulu doku (PNG baytlari); yoksa beyaz cizilir
    pub png: Option<Vec<u8>>,
    /// Model kutusu (blok)
    pub min: Vec3,
    pub max: Vec3,
    /// Okurken x / z'de ortalamak icin eklenen kayma (bkz. `anchor`)
    pub offset: Vec3,
    /// Gorunum renkleriyle boyanabilen doku (dosyada renk maskesi varsa)
    pub tint: Option<super::builtin::TintMap>,
    /// Oyuncunun dosyasi 0.20.0 ve oncesinin 16x16 paletli modeli
    pub old_palette: bool,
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

    /// Ada gore parca
    pub fn part(&self, name: &str) -> Option<usize> {
        self.parts.iter().position(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// x / z ortalamasini geri alir: Blockbench'teki (0, 0, 0) noktasi
    /// varligin konumuna gelir (oyuncu, inek, koyun boyle cizilir).
    pub fn anchor(&self) -> Mat4 {
        Mat4::from_translation(vec3(-self.offset.x, 0.0, -self.offset.z))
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
    rotation_about(r, o)
}

fn rotation_about(r: Vec3, o: Vec3) -> Mat4 {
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

/// Dortgen: koseler disaridan bakana gore saat yonunun tersine
fn quad(p: [Vec3; 4], uv: [Vec2; 4], tris: &mut Vec<Tri>) {
    tris.push([(p[0], uv[0]), (p[1], uv[1]), (p[2], uv[2])]);
    tris.push([(p[0], uv[0]), (p[2], uv[2]), (p[3], uv[3])]);
}

/// Normal `center`dan disari bakmiyorsa cevirir (mesh yuzlerinin yonu belirsiz)
fn faces_out(p: &[Vec3], center: Vec3) -> bool {
    let n = (p[1] - p[0]).cross(p[2] - p[0]);
    let mid = p.iter().copied().sum::<Vec3>() / p.len() as f32;
    n.dot(mid - center) >= 0.0
}

/// Bir elemanin ucgenleri (Blockbench pikseli, `group` donusumu uygulanmis)
fn element_tris(e: &serde_json::Value, group: &Mat4, to_uv: &dyn Fn(f32, f32) -> Vec2, tris: &mut Vec<Tri>) {
    let rot = *group * rotation_of(e);
    let faces = e.get("faces").and_then(|f| f.as_object());
    match e.get("type").and_then(|t| t.as_str()).unwrap_or("cube") {
        "mesh" => {
            let Some(verts) = e.get("vertices").and_then(|v| v.as_object()) else {
                return;
            };
            let origin = e.get("origin").and_then(vec3_of).unwrap_or(Vec3::ZERO);
            let pos = |key: &str| verts.get(key).and_then(vec3_of).map(|v| rot.transform_point3(origin + v));
            let all: Vec<Vec3> = verts.keys().filter_map(|k| pos(k)).collect();
            let center = all.iter().copied().sum::<Vec3>() / all.len().max(1) as f32;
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
                    3 => {
                        if faces_out(&[c[0].0, c[1].0, c[2].0], center) {
                            tris.push([c[0], c[1], c[2]]);
                        } else {
                            tris.push([c[0], c[2], c[1]]);
                        }
                    }
                    4 => {
                        let (mut p, mut uv) = sort_quad([c[0].0, c[1].0, c[2].0, c[3].0], [c[0].1, c[1].1, c[2].1, c[3].1]);
                        if !faces_out(&p, center) {
                            p.reverse();
                            uv.reverse();
                        }
                        quad(p, uv, tris);
                    }
                    _ => {} // 2 koseli (kenar) yuzler cizilmez
                }
            }
        }
        _ => {
            let (Some(a), Some(b)) = (e.get("from").and_then(vec3_of), e.get("to").and_then(vec3_of)) else {
                return;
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
                // Saat yonunun tersine (disaridan): koseler ters sirada
                let mut c = corners(face);
                c.reverse();
                uvs.reverse();
                quad(c, uvs, tris);
            }
        }
    }
}

/// Outliner gezintisi: elemanlari gruplarina dagitir
struct Outline<'a> {
    /// Format 5: gruplar ayri dizide, outliner uuid ile anar
    groups: HashMap<&'a str, &'a serde_json::Value>,
    /// eleman uuid -> (parca, grup donusumu); None = gizli grupta
    owner: HashMap<&'a str, Option<(usize, Mat4)>>,
    /// (ad, pivot (piksel), ust parca)
    parts: Vec<(String, Vec3, Option<usize>)>,
}

impl<'a> Outline<'a> {
    fn walk(&mut self, node: &'a serde_json::Value, parent: usize, rot: Mat4, hidden: bool) {
        if let Some(uuid) = node.as_str() {
            self.owner.entry(uuid).or_insert((!hidden).then_some((parent, rot)));
            return;
        }
        if !node.is_object() {
            return;
        }
        let uuid = node.get("uuid").and_then(|u| u.as_str());
        let g = uuid.and_then(|u| self.groups.get(u).copied());
        let field = |k: &str| node.get(k).or_else(|| g.and_then(|g| g.get(k)));
        let name = field("name").and_then(|n| n.as_str()).unwrap_or("").to_string();
        let origin = field("origin").and_then(vec3_of).unwrap_or(Vec3::ZERO);
        let hidden = hidden || field("visibility").and_then(|v| v.as_bool()) == Some(false);
        let pivot = rot.transform_point3(origin);
        let rot = rot * rotation_about(field("rotation").and_then(vec3_of).unwrap_or(Vec3::ZERO), origin);
        self.parts.push((name, pivot, Some(parent)));
        let me = self.parts.len() - 1;
        for c in field("children").and_then(|c| c.as_array()).into_iter().flatten() {
            self.walk(c, me, rot, hidden);
        }
    }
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
    let embedded = |t: &serde_json::Value| {
        let (_, b) = t.get("source")?.as_str()?.split_once("base64,")?;
        crate::protocol::base64_decode(b)
    };
    let png = tex.and_then(embedded);
    let mask = d
        .get("textures")
        .and_then(|t| t.as_array())
        .into_iter()
        .flatten()
        .skip(1)
        .find(|t| t.get("name").and_then(|n| n.as_str()).is_some_and(|n| n.starts_with(MASK_TEXTURE)))
        .and_then(embedded);
    let decode = |b: &[u8]| Image::from_file_with_format(b, Some(ImageFormat::Png)).ok();
    let tint = match (&png, &mask) {
        (Some(p), Some(m)) => decode(p).zip(decode(m)).and_then(|(p, m)| super::builtin::TintMap::new(&p, &m)),
        _ => None,
    };
    let per_block = if d.get("model_identifier").and_then(|i| i.as_str()) == Some("olcek25") { 25.0 } else { 16.0 };
    let to_uv = |u: f32, v: f32| vec2(u / uvw, v / uvh);

    // Gruplar (kemikler): parca 0 = kok
    let mut ol = Outline {
        groups: HashMap::new(),
        owner: HashMap::new(),
        parts: vec![(String::new(), Vec3::ZERO, None)],
    };
    for g in d.get("groups").and_then(|g| g.as_array()).into_iter().flatten() {
        if let Some(u) = g.get("uuid").and_then(|u| u.as_str()) {
            ol.groups.insert(u, g);
        }
    }
    for node in d.get("outliner").and_then(|o| o.as_array()).into_iter().flatten() {
        ol.walk(node, 0, Mat4::IDENTITY, false);
    }

    let mut part_tris: Vec<Vec<Tri>> = (0..ol.parts.len()).map(|_| Vec::new()).collect();
    for e in d.get("elements").and_then(|e| e.as_array())? {
        if e.get("visibility").and_then(|v| v.as_bool()) == Some(false) {
            continue;
        }
        let owner = e.get("uuid").and_then(|u| u.as_str()).and_then(|u| ol.owner.get(u).copied());
        let (part, group) = match owner {
            Some(None) => continue, // gizli grupta
            Some(Some(o)) => o,
            None => (0, Mat4::IDENTITY),
        };
        element_tris(e, &group, &to_uv, &mut part_tris[part]);
    }
    if part_tris.iter().all(|t| t.is_empty()) {
        return None;
    }
    // Piksel -> blok, 180 derece cevir (Blockbench onu -Z), tabani yere oturt
    let flip = |p: Vec3| vec3(-p.x, p.y, -p.z) / per_block;
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for (p, _) in part_tris.iter_mut().flatten().flat_map(|t| t.iter_mut()) {
        *p = flip(*p);
        min = min.min(*p);
        max = max.max(*p);
    }
    let shift = vec3(-(min.x + max.x) / 2.0, -min.y, -(min.z + max.z) / 2.0);
    for (p, _) in part_tris.iter_mut().flatten().flat_map(|t| t.iter_mut()) {
        *p += shift;
    }
    let parts: Vec<Part> = ol
        .parts
        .into_iter()
        .zip(part_tris)
        .map(|((name, pivot, parent), tris)| Part { name, pivot: flip(pivot) + shift, parent, tris })
        .collect();
    let tris = parts.iter().flat_map(|p| p.tris.iter().copied()).collect();
    Some(ModelDef {
        name: name.to_string(),
        tris,
        parts,
        png,
        min: min + shift,
        max: max + shift,
        offset: shift,
        tint,
        old_palette: false,
    })
}

/// Modellerin klasoru: `<oyun klasoru>/assets/models`. Butun modeller
/// (oyuncu, inek, koyun dahil) buradadir; exe'ye gomulu model yoktur, silinen
/// model oyundan da gider.
pub fn model_dirs() -> Vec<PathBuf> {
    vec![user_model_dir()]
}

/// Engine'in yeni model kopyaladigi klasor (model_dirs ile ayni)
pub fn user_model_dir() -> PathBuf {
    crate::paths::game_dir().join("assets").join("models")
}

/// Model dokularinin klasoru: `assets/models/textures/`. Buradaki
/// `<model adi>.png` modelin icindeki dokunun yerine gecer.
pub fn texture_dir() -> PathBuf {
    user_model_dir().join("textures")
}

/// Modelin dosya dokusu: (1) textures/<model adi>.png, (2) model dosyasi
/// gomulu doku vermediyse Blockbench'in kaydettigi doku dosyasi
/// (textures/<doku adi>, model dosyasina gore goreli ya da tam yol).
/// UV'ler dokunun boyuna gore oranlandigi icin farkli cozunurluk de olur.
pub fn external_texture(model_file: &std::path::Path, name: &str, bytes: &[u8], has_embedded: bool) -> Option<Vec<u8>> {
    let dir = model_file.parent().map(|d| d.join("textures")).unwrap_or_else(texture_dir);
    if let Ok(png) = std::fs::read(dir.join(format!("{name}.png"))) {
        return Some(png);
    }
    if has_embedded {
        return None;
    }
    let d: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let tex = d.get("textures")?.as_array()?.first()?;
    let field = |k: &str| tex.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(n) = field("name") {
        let n = if n.to_lowercase().ends_with(".png") { n } else { format!("{n}.png") };
        candidates.push(dir.join(&n));
    }
    if let (Some(r), Some(base)) = (field("relative_path"), model_file.parent()) {
        candidates.push(base.join(r));
    }
    if let Some(p) = field("path") {
        candidates.push(PathBuf::from(p));
    }
    candidates.into_iter().find_map(|p| std::fs::read(p).ok())
}

static REGISTRY: RwLock<Option<Arc<Vec<ModelDef>>>> = RwLock::new(None);
/// Her yeniden yuklemede artar (GPU doku onbellegi tazelensin)
static GENERATION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Yukleme sayaci: degisince modellerden uretilen dokular bayattir
pub fn generation() -> u32 {
    GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// Modelleri diskten yeniden okur (engine yeni model ekleyince / silince)
pub fn reload() {
    // Doku klasoru hazir dursun (oyuncu PNG atabilsin)
    #[cfg(not(test))]
    let _ = std::fs::create_dir_all(texture_dir());
    let fresh = Arc::new(scan(&model_dirs()));
    if let Ok(mut r) = REGISTRY.write() {
        *r = Some(fresh);
    }
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Butun modeller (ilk cagrida okunur), dosya adina gore sirali
pub fn registry() -> Arc<Vec<ModelDef>> {
    if let Some(r) = REGISTRY.read().ok().and_then(|r| r.clone()) {
        return r;
    }
    reload();
    REGISTRY.read().ok().and_then(|r| r.clone()).unwrap_or_default()
}

fn stem_of(p: &std::path::Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Oyuncunun dokusu 0.20.0 ve oncesinin 16x16 paleti mi? (o zaman palet
/// gorunum renkleriyle yeniden uretilir). Pikseller karsilastirilir:
/// Blockbench PNG'yi farkli sikistirsa da tanir.
fn is_old_palette(png: &[u8]) -> bool {
    let Ok(img) = Image::from_file_with_format(png, Some(ImageFormat::Png)) else {
        return false;
    };
    let def = super::builtin::palette_rgba(&super::builtin::player_palette(&super::builtin::old_default_look()));
    // Eski modelin paletinde son iki renk (taban, acik sac) bostu (beyaz)
    let mut old = def.clone();
    let (side, cell) = (super::builtin::PALETTE_SIDE as usize, super::builtin::CELL as usize);
    for y in side - cell..side {
        old[(y * side + side - 2 * cell) * 4..(y * side + side) * 4].fill(255);
    }
    img.bytes == def || img.bytes == old
}

/// Dosya eski bir surumle dagitildigi gibi mi (oyuncu degistirmemis)
fn is_old_released(bytes: &[u8]) -> bool {
    let known = OLD_RELEASED.iter().any(|(n, _)| *n == bytes.len());
    known && {
        let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
        OLD_RELEASED.contains(&(bytes.len(), hash))
    }
}

/// Diskteki eski dagitim dosyasinin yerine gecen guncel model. Oyuncu modeli
/// ya da textures/ dokusunu degistirdiyse None: onunki kalir.
fn current_for(path: &std::path::Path, name: &str, bytes: &[u8]) -> Option<&'static [u8]> {
    let current = CURRENT_MODELS.iter().find(|(n, _)| *n == name)?.1;
    let texture = path.with_file_name("textures").join(format!("{name}.png"));
    let own_texture = std::fs::read(texture).is_ok_and(|png| !is_old_released(&png));
    (is_old_released(bytes) && !own_texture).then_some(current)
}

/// Model dosyalarini tarar ve okur (dosya adina gore, ayni ad bir kez)
fn scan(dirs: &[PathBuf]) -> Vec<ModelDef> {
    let mut files: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("bbmodel")))
        .collect();
    // Iskelet ve zombi en sonda: canli numaralari (kayittaki sira) kaymasin
    files.sort_by_key(|p| (matches!(stem_of(p).as_str(), SKELETON_NAME | ZOMBIE_NAME), p.clone()));
    let mut out: Vec<ModelDef> = Vec::new();
    for path in files {
        let name = stem_of(&path);
        if name.is_empty() || out.iter().any(|m| m.name == name) || out.len() >= MAX_MODELS {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if let Some(m) = current_for(&path, &name, &bytes).and_then(|b| parse(b, &name)) {
            out.push(m);
            continue;
        }
        match parse(&bytes, &name) {
            Some(mut m) => {
                // textures/ klasorundeki doku gomulu dokunun yerine gecer
                if let Some(png) = external_texture(&path, &name, &bytes, m.png.is_some()) {
                    m.png = Some(png);
                    m.tint = None;
                }
                if name == PLAYER_NAME {
                    m.old_palette = m.png.as_deref().is_some_and(is_old_palette);
                }
                out.push(m)
            }
            None => eprintln!("Model okunamadi: {}", path.display()),
        }
    }
    if !out.iter().any(|m| m.name == SKELETON_NAME) {
        out.extend(parse(SKELETON_FILE, SKELETON_NAME));
    }
    out
}

/// Listede ada gore sira
pub fn index_in(reg: &[ModelDef], name: &str) -> Option<u8> {
    reg.iter().position(|m| m.name.eq_ignore_ascii_case(name)).map(|i| i as u8)
}

/// Ada gore canli turu (sirasi)
pub fn find(name: &str) -> Option<u8> {
    registry().iter().position(|m| m.name.eq_ignore_ascii_case(name)).map(|i| i as u8)
}

thread_local! {
    /// Modellerin GPU dokulari (ilk cizimde yuklenir)
    static TEXTURES: std::cell::RefCell<(u32, Vec<Option<Texture2D>>)> = const { std::cell::RefCell::new((u32::MAX, Vec::new())) };
}

/// `index`. modelin dosyadaki dokusu (yoksa None: beyaz)
pub fn model_texture(index: u8) -> Option<Texture2D> {
    let generation = GENERATION.load(std::sync::atomic::Ordering::Relaxed);
    TEXTURES.with(|t| {
        let mut t = t.borrow_mut();
        if t.0 != generation {
            let reg = registry();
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
    })
}

/// Parcalarin poz donusumleri (`def.parts` sirasiyla). `pose(ad)` parcanin
/// pivotu etrafinda uygulanan YEREL donusumu verir (yoksa None = durus);
/// alt parcalar ust parcanin donusumunu miras alir.
pub fn pose_parts(def: &ModelDef, root: &Mat4, pose: impl Fn(&str) -> Option<Mat4>) -> Vec<Mat4> {
    let mut mats: Vec<Mat4> = Vec::with_capacity(def.parts.len());
    for p in &def.parts {
        let parent = p.parent.and_then(|i| mats.get(i).copied()).unwrap_or(*root);
        let local = if p.name.is_empty() { None } else { pose(&p.name) };
        mats.push(match local {
            Some(l) => parent * Mat4::from_translation(p.pivot) * l * Mat4::from_translation(-p.pivot),
            None => parent,
        });
    }
    mats
}

/// Isik yonu (gunes: yukaridan, hafif yandan); eski kutu modelleriyle ayni
fn light_dir() -> Vec3 {
    vec3(0.35, 1.0, 0.45).normalize()
}

/// Yuzun golgesi: `n` dunya ekseninde birim normal
pub fn face_shade(n: Vec3, brightness: f32) -> f32 {
    // Alt yuzler biraz daha koyu, ust yuzler parlak
    ((0.55 + 0.45 * n.dot(light_dir()).max(0.0) + n.y.max(0.0) * 0.06) * brightness).min(1.0)
}

/// Parcalari biriktiriciye ekler. `mats[i]` None ise o parca cizilmez.
/// `texture` None ise modelin kendi dokusu.
pub fn add_parts(batch: &mut CubeBatch, index: u8, mats: &[Option<Mat4>], red: f32, brightness: f32, texture: Option<&Texture2D>) {
    add_seen_parts(batch, index, mats, red, brightness, texture, None);
}

/// `add_parts`, `eye`den gorunen yuzleriyle (kapali modelde sonuc aynidir)
pub fn add_seen_parts(
    batch: &mut CubeBatch,
    index: u8,
    mats: &[Option<Mat4>],
    red: f32,
    brightness: f32,
    texture: Option<&Texture2D>,
    eye: Option<Vec3>,
) {
    let reg = registry();
    let Some(def) = reg.get(index as usize) else {
        return;
    };
    let own = if texture.is_none() { model_texture(index) } else { None };
    let texture = texture.or(own.as_ref());
    let red = red.clamp(0.0, 1.0) * 0.6;
    for (part, m) in def.parts.iter().zip(mats) {
        let Some(m) = m else {
            continue;
        };
        for t in &part.tris {
            let p = t.map(|(p, _)| m.transform_point3(p));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            if eye.is_some_and(|eye| n.dot(eye - p[0]) < 0.0) {
                continue;
            }
            let shade = face_shade(n.normalize_or_zero(), brightness);
            let c = Color::new(shade * (1.0 - red) + red, shade * (1.0 - red), shade * (1.0 - red), 1.0);
            batch.tri(texture, [0, 1, 2].map(|k| Vertex::new2(p[k], t[k].1, c)));
        }
    }
}

/// `index`. modeli pozla biriktiriciye ekler; parca donusumlerini dondurur
/// (eldeki esya gibi baglanan seyler icin).
pub fn add_model_posed(
    batch: &mut CubeBatch,
    index: u8,
    root: &Mat4,
    pose: impl Fn(&str) -> Option<Mat4>,
    red: f32,
    brightness: f32,
    texture: Option<&Texture2D>,
) -> Vec<Mat4> {
    let reg = registry();
    let Some(def) = reg.get(index as usize) else {
        return Vec::new();
    };
    let mats = pose_parts(def, root, pose);
    let opt: Vec<Option<Mat4>> = mats.iter().copied().map(Some).collect();
    add_parts(batch, index, &opt, red, brightness, texture);
    mats
}

/// `index`. modeli pozla cizer (bkz. `pose_parts`). `tex_override`: dosyanin
/// dokusu yerine kullanilacak doku.
pub fn draw_model_posed(
    index: u8,
    root: &Mat4,
    pose: impl Fn(&str) -> Option<Mat4>,
    red: f32,
    brightness: f32,
    tex_override: Option<&Texture2D>,
) -> Vec<Mat4> {
    let mut batch = CubeBatch::new();
    add_model_posed(&mut batch, index, root, pose, red, brightness, tex_override)
}

/// `index`. modeli `m` donusumuyle (durus pozunda) cizer. `red`: vurulma kizarmasi.
pub fn draw_model(index: u8, m: &Mat4, red: f32, brightness: f32) {
    draw_model_posed(index, m, |_| None, red, brightness, None);
}

/// `part` parcasi ve alt parcalari: diger parcalar None
pub fn subtree(def: &ModelDef, part: usize, m: Mat4) -> Vec<Option<Mat4>> {
    let in_tree = |mut i: usize| loop {
        if i == part {
            return true;
        }
        match def.parts[i].parent {
            Some(p) => i = p,
            None => return false,
        }
    };
    (0..def.parts.len()).map(|i| in_tree(i).then_some(m)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Depodaki model dosyasi (assets/models)
    fn repo_model(name: &str) -> Vec<u8> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("models").join(format!("{name}.bbmodel"));
        std::fs::read(p).expect("model dosyasi")
    }

    #[test]
    fn repo_model_parses_and_sits_on_ground() {
        let m = parse(&repo_model(PLAYER_NAME), PLAYER_NAME).expect("model okunmali");
        assert!(m.tris.len() > 20);
        assert!(m.png.is_some(), "gomulu doku");
        assert!(m.min.y.abs() < 1e-4, "taban yerde");
        assert!(m.height() > 0.25 && m.half_width() > 0.1);
        assert!(m.tris.iter().flatten().all(|(p, uv)| p.is_finite() && uv.is_finite()));
    }

    /// Oyunun canlilari: 25 birim = 1 blok, hareket eden parcalar yerinde
    #[test]
    fn repo_creatures_have_expected_size_and_bones() {
        let legs4 = ["body", "head", "tail", "ear_left", "leg_fl", "leg_fr", "leg_bl", "leg_br", "shin_fl", "shin_fr", "shin_bl", "shin_br"];
        let bird = ["body", "head", "tail", "leg_left", "leg_right", "wing_left", "wing_right"];
        for (name, height, bones) in [("cow", 1.4, &legs4[..]), ("sheep", 1.2, &legs4[..]), ("chicken", 0.68, &bird[..])] {
            let m = parse(&repo_model(name), name).unwrap();
            assert!((m.height() - height).abs() < 0.01, "{name}: {}", m.height());
            assert!(m.png.is_some() && m.tint.is_none());
            for b in bones {
                assert!(m.part(b).is_some_and(|i| !m.parts[i].tris.is_empty()), "{name}: {b}");
            }
        }
    }

    const FACES: &str = r#""faces":{"north":{"uv":[0,0,16,16],"texture":0},"south":{"uv":[0,0,16,16],"texture":0},"east":{"uv":[0,0,16,16],"texture":0},
            "west":{"uv":[0,0,16,16],"texture":0},"up":{"uv":[0,0,16,16],"texture":0},"down":{"uv":[0,0,16,16],"texture":0}}"#;

    #[test]
    fn cube_element_makes_twelve_outward_triangles() {
        let json = format!(r#"{{"resolution":{{"width":16,"height":16}},"elements":[{{"type":"cube","from":[-8,0,-8],"to":[8,16,8],"origin":[0,0,0],{FACES}}}]}}"#);
        let m = parse(json.as_bytes(), "kup").unwrap();
        assert_eq!(m.tris.len(), 12);
        assert!((m.height() - 1.0).abs() < 1e-5 && (m.half_width() - 0.5).abs() < 1e-5);
        let center = vec3(0.0, 0.5, 0.0);
        for t in &m.tris {
            let p = t.map(|(p, _)| p);
            assert!(faces_out(&p, center), "normal disari bakmali");
        }
        assert!(parse(b"bozuk", "x").is_none());
    }

    /// Iki kupluk model: govde (kok, gruba girmeyen) ve kol grubu (pivot omuzda)
    fn arm_model(format5: bool) -> String {
        let body = format!(r#"{{"uuid":"b","type":"cube","from":[-4,0,-4],"to":[4,16,4],"origin":[0,0,0],{FACES}}}"#);
        let arm = format!(r#"{{"uuid":"a","type":"cube","from":[4,8,-1],"to":[6,16,1],"origin":[0,0,0],{FACES}}}"#);
        let hand = format!(r#"{{"uuid":"h","type":"cube","from":[4,6,-1],"to":[6,8,1],"origin":[0,0,0],{FACES}}}"#);
        let (groups, outliner) = if format5 {
            (
                r#""groups":[{"uuid":"g1","name":"arm","origin":[5,16,0]},{"uuid":"g2","name":"hand","origin":[5,8,0]}],"#,
                r#"["b",{"uuid":"g1","children":["a",{"uuid":"g2","children":["h"]}]}]"#,
            )
        } else {
            (
                "",
                r#"["b",{"uuid":"g1","name":"arm","origin":[5,16,0],"children":["a",{"uuid":"g2","name":"hand","origin":[5,8,0],"children":["h"]}]}]"#,
            )
        };
        format!(r#"{{"resolution":{{"width":16,"height":16}},{groups}"elements":[{body},{arm},{hand}],"outliner":{outliner}}}"#)
    }

    #[test]
    fn groups_become_parts_in_both_formats() {
        for format5 in [false, true] {
            let m = parse(arm_model(format5).as_bytes(), "kol").unwrap();
            let names: Vec<&str> = m.parts.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(names, ["", "arm", "hand"], "format5={format5}");
            assert_eq!(m.parts[0].tris.len(), 12, "gruba girmeyen govde kokte");
            assert_eq!(m.parts[1].tris.len(), 12);
            assert_eq!(m.parts[2].parent, Some(1));
            assert_eq!(m.tris.len(), 36);
            // Pivot: x cevrilir (-5/16), taban yerde, ortalama kaymasi
            let arm = &m.parts[1];
            assert!((arm.pivot - (vec3(-5.0 / 16.0, 1.0, 0.0) + m.offset)).length() < 1e-5, "{:?}", arm.pivot);
        }
    }

    #[test]
    fn posing_rotates_about_pivot_and_children_follow() {
        let m = parse(arm_model(true).as_bytes(), "kol").unwrap();
        let rot = Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let mats = pose_parts(&m, &Mat4::IDENTITY, |n| (n == "arm").then_some(rot));
        let pivot = m.parts[1].pivot;
        // Pivot yerinde kalir, govde hic oynamaz
        assert!((mats[1].transform_point3(pivot) - pivot).length() < 1e-5);
        assert_eq!(mats[0], Mat4::IDENTITY);
        // El (alt parca) kolla birlikte doner: pivotun 1 blok altindaki nokta one gelir
        let below = pivot - vec3(0.0, 1.0, 0.0);
        let moved = mats[2].transform_point3(below);
        assert!((moved - (pivot + vec3(0.0, 0.0, -1.0))).length() < 1e-4 || (moved - (pivot + vec3(0.0, 0.0, 1.0))).length() < 1e-4);
        assert!((moved.y - pivot.y).abs() < 1e-4, "{moved:?}");
        // Elin kendi pozu kolunkine eklenir
        let both = pose_parts(&m, &Mat4::IDENTITY, |n| (n == "arm" || n == "hand").then_some(rot));
        assert!((both[2].transform_point3(m.parts[2].pivot) - mats[2].transform_point3(m.parts[2].pivot)).length() < 1e-5);
    }

    #[test]
    fn hidden_group_skips_its_elements() {
        let json = arm_model(false).replace(r#""name":"hand","#, r#""name":"hand","visibility":false,"#);
        let m = parse(json.as_bytes(), "kol").unwrap();
        assert_eq!(m.tris.len(), 24);
    }

    #[test]
    fn subtree_selects_part_and_children() {
        let m = parse(arm_model(false).as_bytes(), "kol").unwrap();
        let s = subtree(&m, 1, Mat4::IDENTITY);
        assert_eq!(s.iter().map(|x| x.is_some()).collect::<Vec<_>>(), [false, true, true]);
    }

    #[test]
    fn texture_folder_png_replaces_embedded_texture() {
        let dir = std::env::temp_dir().join(format!("nd_tex_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("textures")).unwrap();
        std::fs::write(dir.join("player.bbmodel"), repo_model(PLAYER_NAME)).unwrap();
        let png = crate::editor::png::encode_rgba(2, 2, &[255u8; 16]).unwrap();
        // Dokusuz model + Blockbench'in doku adi: textures/<ad> bulunur
        let plain = arm_model(false).replacen('{', r#"{"textures":[{"name":"kol_doku.png"}],"#, 1);
        std::fs::write(dir.join("kol.bbmodel"), plain).unwrap();
        std::fs::write(dir.join("textures").join("kol_doku.png"), &png).unwrap();
        let reg = scan(std::slice::from_ref(&dir));
        let kol = reg.iter().find(|m| m.name == "kol").unwrap();
        assert_eq!(kol.png.as_deref(), Some(png.as_slice()), "Blockbench doku adi");
        assert!(reg.iter().find(|m| m.name == "player").unwrap().tint.is_some(), "doku yoksa gomulu");
        // textures/player.png gomulu dokunun yerine gecer (oyuncu renkleri artik uygulanmaz)
        std::fs::write(dir.join("textures").join("player.png"), &png).unwrap();
        let reg = scan(std::slice::from_ref(&dir));
        let p = reg.iter().find(|m| m.name == "player").unwrap();
        assert_eq!(p.png.as_deref(), Some(png.as_slice()));
        assert!(p.tint.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_untouched_old_files_are_replaced() {
        assert!(!is_old_released(&vec![0; 10990]), "ayni boy, baska icerik");
        for (name, file) in CURRENT_MODELS {
            assert!(!is_old_released(file) && parse(file, name).is_some(), "{name}");
            assert!(current_for(std::path::Path::new("yok/x.bbmodel"), name, file).is_none());
        }
    }

    #[test]
    fn scan_reads_folder_only_and_deleted_models_are_gone() {
        let dir = std::env::temp_dir().join(format!("nd_models_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("player.bbmodel"), repo_model(PLAYER_NAME)).unwrap();
        std::fs::write(dir.join("cow.bbmodel"), arm_model(false)).unwrap();
        std::fs::write(dir.join("bozuk.bbmodel"), b"bozuk").unwrap();
        let reg = scan(std::slice::from_ref(&dir));
        let names: Vec<&str> = reg.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["cow", "player", "skeleton"], "bozuk dosya atlanir; yalniz iskelet gomulu, en sonda");
        // Ceset pozlari iskelette de ayni gruplari bulur
        for part in ["body", "head", "arm_left", "forearm_right", "leg_left", "shin_right"] {
            assert!(reg[2].part(part).is_some(), "{part}");
        }
        assert!(reg[1].tint.is_some(), "oyuncunun renk maskesi");
        assert!(reg[0].tint.is_none());
        // Silinen model gider
        std::fs::remove_file(dir.join("cow.bbmodel")).unwrap();
        assert_eq!(scan(std::slice::from_ref(&dir)).iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["player", "skeleton"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
