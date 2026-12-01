//! Canli modelleri (.bbmodel): satirlar (kayit + dosyalar), ice aktarma
//! (Windows secme penceresi), yeniden adlandirma ve silme pencereleri.
//! Listeleme hiyerarsi / varlik gorunumunde, 3B gorunum viewport.rs'te.
use super::changes::Category;
use super::kit::{self, Input, Out};
use super::os::{self, Pick};
use super::tips;
use crate::engine_link::Change;
use crate::mobs::models;
use crate::theme::{flat, Style};
use macroquad::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

/// Canli adinin en fazla uzunlugu
pub const MAX_NAME: usize = 32;

/// Yazilan harfi ada uygun hale getirir (buyuk harf kuculur, Turkce harf
/// Latin'e doner, bosluk ve tire alt cizgi olur, digerleri atilir)
pub fn name_char(c: char) -> Option<char> {
    let c = match c {
        'ç' | 'Ç' => 'c',
        'ğ' | 'Ğ' => 'g',
        'ı' | 'I' | 'İ' | 'î' | 'Î' => 'i',
        'ö' | 'Ö' => 'o',
        'ş' | 'Ş' => 's',
        'ü' | 'Ü' | 'û' | 'Û' => 'u',
        'â' | 'Â' => 'a',
        ' ' | '-' | '.' | '_' => '_',
        c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
        _ => return None,
    };
    Some(c)
}

/// Dosya adindan guvenli canli adi: kucuk harf, a-z 0-9 _
pub fn sanitize_name(stem: &str) -> String {
    let mut out = String::new();
    for c in stem.chars().filter_map(name_char) {
        if c == '_' && (out.is_empty() || out.ends_with('_')) {
            continue;
        }
        if out.chars().count() >= MAX_NAME {
            break;
        }
        out.push(c);
    }
    let out = out.trim_end_matches('_').to_string();
    if out.is_empty() {
        "model".to_string()
    } else {
        out
    }
}

/// Ad kullanilamazsa nedeni. `taken`: var olan adlar (kucuk harf).
pub fn name_problem(name: &str, taken: &[String]) -> Option<&'static str> {
    if name.is_empty() {
        return Some("Ad boş");
    }
    if name.chars().count() > MAX_NAME || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Some("Geçersiz ad");
    }
    if taken.iter().any(|t| t == name) {
        return Some("Bu adda bir canlı var");
    }
    None
}

/// Listede bir satir
pub struct Row {
    /// Kayittaki sirasi (None: dosya okunamadi / ayni adli baska dosya var)
    pub index: Option<u8>,
    pub name: String,
    /// Kaynak dosya (gomulu test_block icin None)
    pub file: Option<PathBuf>,
    pub tris: usize,
    /// Model kutusu (genislik x, yukseklik y, derinlik z; blok)
    pub size: Vec3,
    /// Carpisma kutusu: (yari genislik, boy)
    pub hitbox: (f32, f32),
}

/// Model klasorlerindeki .bbmodel dosyalari (models::scan ile ayni sira)
fn model_files() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = models::model_dirs()
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("bbmodel")))
        .collect();
    files.sort();
    files
}

fn stem_of(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Kayittan ve dosyalardan satirlar
pub fn build_rows() -> Vec<Row> {
    let reg = models::registry();
    let files = model_files();
    let mut used = vec![false; files.len()];
    let mut rows = Vec::new();
    for (i, m) in reg.iter().enumerate() {
        let file = if i == 0 && m.name == models::TEST_BLOCK_NAME {
            None
        } else {
            files.iter().position(|f| stem_of(f) == m.name).map(|k| {
                used[k] = true;
                files[k].clone()
            })
        };
        rows.push(Row {
            index: Some(i as u8),
            name: m.name.clone(),
            file,
            tris: m.tris.len(),
            size: m.max - m.min,
            hitbox: (m.half_width(), m.height()),
        });
    }
    // Kayda girmeyen dosyalar: okunamayan ya da adi cakisan
    for (k, f) in files.iter().enumerate() {
        if used[k] || std::fs::read(f).is_ok_and(|b| models::is_embedded_test(&b)) {
            continue;
        }
        rows.push(Row { index: None, name: stem_of(f), file: Some(f.clone()), tris: 0, size: Vec3::ZERO, hitbox: (0.0, 0.0) });
    }
    rows
}

/// Dosyanin oyun klasorune gore yolu
pub fn short_path(p: &Path) -> String {
    let base = crate::paths::game_dir();
    p.strip_prefix(&base).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

pub fn fmt_size(v: Vec3) -> String {
    format!("{:.2} x {:.2} x {:.2}", v.x, v.y, v.z)
}

/// Acik kucuk pencere
enum Modal {
    None,
    /// Ice aktarilacak dosya ve verilecek ad
    Import { src: PathBuf, bytes: Vec<u8>, name: String },
    Rename { file: PathBuf, old: String, name: String },
    Delete { file: PathBuf, name: String },
}

pub struct ModelStore {
    pub rows: Vec<Row>,
    picker: Option<Receiver<Option<PathBuf>>>,
    modal: Modal,
    backspace: f32,
    /// Yeni eklenen / adlandirilan canli: Engine secsin
    pub select: Option<String>,
}

impl ModelStore {
    pub fn new() -> Self {
        ModelStore { rows: build_rows(), picker: None, modal: Modal::None, backspace: 0.0, select: None }
    }

    pub fn modal_open(&self) -> bool {
        !matches!(self.modal, Modal::None)
    }

    pub fn picking(&self) -> bool {
        self.picker.is_some()
    }

    pub fn row(&self, name: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.name == name)
    }

    /// Kayit / dosyalar degisti: satirlari yeniden kur
    pub fn refresh(&mut self) {
        self.rows = build_rows();
    }

    fn taken(&self, except: Option<&str>) -> Vec<String> {
        let mut t: Vec<String> = self.rows.iter().map(|r| r.name.clone()).filter(|n| Some(n.as_str()) != except).collect();
        t.extend(model_files().iter().map(|f| stem_of(f)).filter(|n| Some(n.as_str()) != except));
        t
    }

    /// Diske yazildi: kaydi yenile, oyuna bildir
    fn after_write(&mut self, out: &mut Out, select: Option<String>) {
        models::reload();
        self.refresh();
        self.select = select.filter(|s| self.rows.iter().any(|r| &r.name == s));
        out.wrote(Category::Model, Change::Models);
    }

    /// Ice aktar: secme penceresi acilir
    pub fn start_import(&mut self) {
        if self.picker.is_none() {
            self.picker = Some(os::spawn_picker(Pick::Model));
        }
    }

    /// Dosyasi olan (gomulu olmayan) canli
    pub fn editable(&self, name: &str) -> bool {
        self.row(name).is_some_and(|r| r.file.is_some())
    }

    pub fn start_rename(&mut self, name: &str) {
        if let Some(file) = self.row(name).and_then(|r| r.file.clone()) {
            self.modal = Modal::Rename { file, old: name.to_string(), name: name.to_string() };
        }
    }

    pub fn start_delete(&mut self, name: &str) {
        if let Some(file) = self.row(name).and_then(|r| r.file.clone()) {
            self.modal = Modal::Delete { file, name: name.to_string() };
        }
    }

    /// Secme penceresinin sonucu
    pub fn poll_picker(&mut self, out: &mut Out) {
        let Some(rx) = &self.picker else {
            return;
        };
        let Ok(result) = rx.try_recv() else {
            return;
        };
        self.picker = None;
        let Some(src) = result else {
            return;
        };
        let Ok(bytes) = std::fs::read(&src) else {
            out.err("Dosya okunamadı");
            return;
        };
        if models::is_embedded_test(&bytes) {
            out.err("Bu model zaten var (test_block)");
            return;
        }
        let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if models::parse(&bytes, &stem).is_none() {
            out.err("Model okunamadı: geçerli bir .bbmodel değil");
            return;
        }
        if models::registry().len() >= models::MAX_MODELS {
            out.err("En fazla canlı sayısına ulaşıldı");
            return;
        }
        self.modal = Modal::Import { src, bytes, name: sanitize_name(&stem) };
    }

    /// Ad kutusuna yazi
    pub fn handle_typing(&mut self, typed: &[char], dt: f32) {
        let name = match &mut self.modal {
            Modal::Import { name, .. } | Modal::Rename { name, .. } => name,
            _ => return,
        };
        for c in typed.iter().filter_map(|c| name_char(*c)) {
            if name.chars().count() < MAX_NAME {
                name.push(c);
            }
        }
        crate::screens::edit_text(name, &[], MAX_NAME, &mut self.backspace, dt);
    }

    /// Acik pencereyi cizer (yoksa bir sey yapmaz)
    pub fn draw_modal(&mut self, input: &Input, out: &mut Out) {
        let mut m = std::mem::replace(&mut self.modal, Modal::None);
        if !matches!(m, Modal::None) {
            self.draw_window(&mut m, input, out);
        }
        if matches!(self.modal, Modal::None) {
            self.modal = m;
        }
    }

    fn draw_window(&mut self, m: &mut Modal, input: &Input, out: &mut Out) {
        let esc = is_key_pressed(KeyCode::Escape);
        let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
        let field_h = 24.0;
        match m {
            Modal::None => {}
            Modal::Import { src, bytes, name } => {
                let body = kit::dialog("Modeli içe aktar", 460.0, 170.0);
                let file = src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                kit::text_fit(&file, body.x + 12.0, body.y + 18.0, body.w - 24.0, kit::FS_SMALL, flat::TEXT_MUTED);
                let field = Rect::new(body.x + 12.0, body.y + 32.0, body.w - 24.0, field_h);
                kit::text_box(field, name);
                out.tip_if(input.mouse, field, tips::MODEL_NAME);
                let problem = name_problem(name, &self.taken(None));
                if let Some(p) = problem {
                    kit::text_mid(p, body.x + 12.0, field.y + field.h + 14.0, kit::FS_SMALL, flat::RED_TEXT);
                }
                let b = kit::dialog_buttons(body, &["Ekle", "Vazgeç"]);
                let ok = problem.is_none();
                let add = kit::button("Ekle", b[0], input, out, Style::Primary, ok, "") || (ok && enter);
                let cancel = kit::button("Vazgeç", b[1], input, out, Style::Normal, true, "") || esc;
                if add {
                    let dir = models::user_model_dir();
                    let dest = dir.join(format!("{name}.bbmodel"));
                    let res = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&dest, bytes.as_slice()));
                    match res {
                        Ok(()) => {
                            let n = name.clone();
                            out.ok(format!("Model eklendi: {n}"));
                            self.after_write(out, Some(n));
                        }
                        Err(e) => out.err(format!("Kopyalanamadı: {e}")),
                    }
                    *m = Modal::None;
                } else if cancel {
                    *m = Modal::None;
                }
            }
            Modal::Rename { file, old, name } => {
                let body = kit::dialog(&format!("Yeniden adlandır: {old}"), 460.0, 150.0);
                let field = Rect::new(body.x + 12.0, body.y + 14.0, body.w - 24.0, field_h);
                kit::text_box(field, name);
                out.tip_if(input.mouse, field, tips::MODEL_NAME);
                let problem = if name == old { Some("") } else { name_problem(name, &self.taken(Some(old))) };
                if let Some(p) = problem {
                    kit::text_mid(p, body.x + 12.0, field.y + field.h + 14.0, kit::FS_SMALL, flat::RED_TEXT);
                }
                let b = kit::dialog_buttons(body, &["Adlandır", "Vazgeç"]);
                let ok = problem.is_none();
                let go = kit::button("Adlandır", b[0], input, out, Style::Primary, ok, "") || (ok && enter);
                let cancel = kit::button("Vazgeç", b[1], input, out, Style::Normal, true, "") || esc;
                if go {
                    let dest = file.with_file_name(format!("{name}.bbmodel"));
                    match std::fs::rename(file.as_path(), &dest) {
                        Ok(()) => {
                            let n = name.clone();
                            out.ok(format!("Yeni ad: {n}"));
                            self.after_write(out, Some(n));
                        }
                        Err(e) => out.err(format!("Adlandırılamadı: {e}")),
                    }
                    *m = Modal::None;
                } else if cancel {
                    *m = Modal::None;
                }
            }
            Modal::Delete { file, name } => {
                let body = kit::dialog(&format!("{name} silinsin mi?"), 440.0, 120.0);
                kit::text_fit(&short_path(file), body.x + 12.0, body.y + 18.0, body.w - 24.0, kit::FS_SMALL, flat::TEXT_MUTED);
                let b = kit::dialog_buttons(body, &["Sil", "Vazgeç"]);
                let del = kit::button("Sil", b[0], input, out, Style::Danger, true, "");
                let cancel = kit::button("Vazgeç", b[1], input, out, Style::Normal, true, "") || esc;
                if del {
                    match std::fs::remove_file(file.as_path()) {
                        Ok(()) => {
                            out.ok(format!("Silindi: {name}"));
                            self.after_write(out, None);
                        }
                        Err(e) => out.err(format!("Silinemedi: {e}")),
                    }
                    *m = Modal::None;
                } else if cancel {
                    *m = Modal::None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sanitized() {
        assert_eq!(sanitize_name("İnek Modeli"), "inek_modeli");
        assert_eq!(sanitize_name("Çağlar-Şövalye.v2"), "caglar_sovalye_v2");
        assert_eq!(sanitize_name("  __Tavuk__  "), "tavuk");
        assert_eq!(sanitize_name("@@@"), "model");
        assert_eq!(sanitize_name(&"a".repeat(80)).len(), MAX_NAME);
        assert_eq!(name_char('Q'), Some('q'));
        assert_eq!(name_char('/'), None);
    }

    #[test]
    fn name_problems() {
        let taken = vec!["test_block".to_string(), "chicken".to_string()];
        assert_eq!(name_problem("", &taken), Some("Ad boş"));
        assert_eq!(name_problem("chicken", &taken), Some("Bu adda bir canlı var"));
        assert_eq!(name_problem("test_block", &taken), Some("Bu adda bir canlı var"));
        assert_eq!(name_problem("Inek", &taken), Some("Geçersiz ad"));
        assert_eq!(name_problem("inek_2", &taken), None);
        for s in ["Ad boş", "Bu adda bir canlı var", "Geçersiz ad"] {
            assert!(crate::theme::renderable(s));
        }
    }
}
