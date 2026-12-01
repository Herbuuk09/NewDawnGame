//! Modeller sekmesi: canli modelleri (.bbmodel) listeler, ice aktarir,
//! yeniden adlandirir, siler ve secileni 3B onizler (yer izgarasi, 1 blokluk
//! olcu kupu, carpisma kutusu, on yonu oku).
use super::changes::Category;
use super::kit::{self, Input, Out};
use super::os::{self, Pick};
use super::tips;
use super::view3d::{self, Orbit};
use crate::engine_link::Change;
use crate::mobs::models;
use crate::theme::{self, Style};
use crate::ui::{hit, panel, UI_ACCENT, UI_DANGER, UI_MUTED};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

/// Canli adinin en fazla uzunlugu
pub const MAX_NAME: usize = 32;
const ROW_H: f32 = 44.0;
/// Onizlemenin render hedefi yuvasi
const VIEW_SLOT: usize = 0;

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
fn build_rows() -> Vec<Row> {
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
fn short_path(p: &Path) -> String {
    let base = crate::paths::game_dir();
    p.strip_prefix(&base).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

fn fmt_size(v: Vec3) -> String {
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

pub struct ModelsTab {
    rows: Vec<Row>,
    selected: String,
    scroll: usize,
    orbit: Orbit,
    /// Orbit hangi model icin ayarlandi (secim degisince kamera yeniden oturur)
    orbit_for: String,
    picker: Option<Receiver<Option<PathBuf>>>,
    modal: Modal,
    backspace: f32,
}

impl ModelsTab {
    pub fn new() -> Self {
        let rows = build_rows();
        let selected = rows.first().map(|r| r.name.clone()).unwrap_or_default();
        ModelsTab {
            rows,
            selected,
            scroll: 0,
            orbit: Orbit::new(4.0, Vec3::ZERO),
            orbit_for: String::new(),
            picker: None,
            modal: Modal::None,
            backspace: 0.0,
        }
    }

    pub fn modal_open(&self) -> bool {
        !matches!(self.modal, Modal::None)
    }

    /// Kayit / dosyalar degisti: satirlari yeniden kur (secim korunur)
    pub fn refresh(&mut self) {
        self.rows = build_rows();
        if !self.rows.iter().any(|r| r.name == self.selected) {
            self.selected = self.rows.first().map(|r| r.name.clone()).unwrap_or_default();
        }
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
        if let Some(s) = select {
            if self.rows.iter().any(|r| r.name == s) {
                self.selected = s;
            }
        }
        out.wrote(Category::Model, Change::Models);
    }

    /// Secme penceresinin sonucu
    fn poll_picker(&mut self, out: &mut Out) {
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

    pub fn draw(&mut self, area: Rect, input: &Input, out: &mut Out, textures: &HashMap<(u8, u8), Texture2D>) {
        self.poll_picker(out);
        let modal = self.modal_open();
        let blocked;
        let inp = if modal {
            blocked = input.blocked();
            &blocked
        } else {
            input
        };
        // Ust cubuk
        let top = Rect::new(area.x, area.y, area.w, 64.0);
        panel(top.x, top.y, top.w, top.h);
        theme::shadow_text("Modeller", top.x + 18.0, top.y + 42.0, 30.0, theme::GOLD);
        let (bh, by) = (40.0, top.y + 11.0);
        let mut bx = top.x + top.w - 14.0;
        let sel = self.rows.iter().position(|r| r.name == self.selected);
        let sel_file = sel.and_then(|i| self.rows[i].file.clone());
        let mut place = |w: f32| {
            bx -= w;
            let r = Rect::new(bx, by, w, bh);
            bx -= 10.0;
            r
        };
        let r = place(150.0);
        if kit::button("Klasörü aç", r, inp, out, Style::Normal, true, tips::MODEL_FOLDER) {
            let dir = models::user_model_dir();
            if !os::open_in_explorer(&dir) {
                out.err("Klasör açılamadı");
            }
        }
        let r = place(90.0);
        if kit::button("Sil", r, inp, out, Style::Danger, sel_file.is_some(), tips::MODEL_DELETE) {
            if let (Some(file), Some(i)) = (sel_file.clone(), sel) {
                self.modal = Modal::Delete { file, name: self.rows[i].name.clone() };
            }
        }
        let r = place(200.0);
        if kit::button("Yeniden adlandır", r, inp, out, Style::Normal, sel_file.is_some(), tips::MODEL_RENAME) {
            if let (Some(file), Some(i)) = (sel_file.clone(), sel) {
                let old = self.rows[i].name.clone();
                self.modal = Modal::Rename { file, name: old.clone(), old };
            }
        }
        let r = place(150.0);
        if kit::button("İçe aktar", r, inp, out, Style::Primary, self.picker.is_none(), tips::MODEL_IMPORT) {
            self.picker = Some(os::spawn_picker(Pick::Model));
        }

        // Liste (sol) ve onizleme (sag)
        let y0 = top.y + top.h + 12.0;
        let h = area.y + area.h - y0;
        let list_w = (area.w * 0.42).clamp(300.0, 560.0);
        let list = Rect::new(area.x, y0, list_w, h);
        let view = Rect::new(area.x + list_w + 12.0, y0, area.w - list_w - 12.0, h);
        self.draw_list(list, inp, out);
        self.draw_view(view, inp, out, textures);

        let mut m = std::mem::replace(&mut self.modal, Modal::None);
        if !matches!(m, Modal::None) {
            self.draw_modal(&mut m, input, out);
        }
        if matches!(self.modal, Modal::None) {
            self.modal = m;
        }
    }

    fn draw_list(&mut self, r: Rect, input: &Input, out: &mut Out) {
        panel(r.x, r.y, r.w, r.h);
        let inner = Rect::new(r.x + 12.0, r.y + 12.0, r.w - 24.0, r.h - 24.0);
        // Sutun basliklari
        let cols = [inner.x + 8.0, inner.x + inner.w * 0.50, inner.x + inner.w * 0.70];
        kit::muted("Ad", cols[0], inner.y + 18.0, 200.0, 18.0);
        kit::muted("Üçgen", cols[1], inner.y + 18.0, 100.0, 18.0);
        kit::muted("Boyut (blok)", cols[2], inner.y + 18.0, inner.w * 0.3, 18.0);
        let ly = inner.y + 30.0;
        let lh = inner.h - 30.0;
        let visible = ((lh / ROW_H).floor() as usize).max(1);
        let max_scroll = self.rows.len().saturating_sub(visible);
        if hit(input.mouse, r.x, r.y, r.w, r.h) && input.wheel != 0.0 {
            self.scroll = if input.wheel > 0.0 { self.scroll.saturating_sub(1) } else { self.scroll + 1 };
        }
        self.scroll = self.scroll.min(max_scroll);
        theme::begin_text_batch();
        for (k, row) in self.rows.iter().enumerate().skip(self.scroll).take(visible) {
            let y = ly + (k - self.scroll) as f32 * ROW_H;
            let rr = Rect::new(inner.x, y, inner.w, ROW_H - 4.0);
            let over = hit(input.mouse, rr.x, rr.y, rr.w, rr.h);
            let selected = row.name == self.selected;
            let bg = if selected {
                theme::tone(Color::new(1.0, 0.84, 0.45, 0.22))
            } else if over {
                theme::tone(Color::new(1.0, 1.0, 1.0, 0.07))
            } else {
                theme::tone(Color::new(0.0, 0.0, 0.0, 0.18))
            };
            draw_rectangle(rr.x, rr.y, rr.w, rr.h, bg);
            if selected {
                draw_rectangle_lines(rr.x, rr.y, rr.w, rr.h, 2.0, theme::tone(UI_ACCENT));
            }
            let base = y + ROW_H / 2.0 + 5.0;
            let name_c = if row.index.is_none() { theme::tone(UI_DANGER) } else { WHITE };
            theme::text(&theme::fit_text(&row.name, cols[1] - cols[0] - 10.0, 20.0), cols[0], base, 20.0, name_c);
            if row.index.is_some() {
                theme::text(&row.tris.to_string(), cols[1], base, 20.0, theme::CREAM);
                let s = fmt_size(row.size);
                theme::text(&theme::fit_text(&s, inner.x + inner.w - cols[2], 18.0), cols[2], base, 18.0, theme::CREAM);
            } else {
                theme::text("Okunamadı", cols[1], base, 20.0, UI_DANGER);
            }
            if over {
                let src = row.file.as_deref().map_or_else(|| "Gömülü (exe içinde)".to_string(), short_path);
                out.tip = Some(if row.index.is_some() {
                    format!("{}: {}", row.name, src)
                } else {
                    format!("{}: {}. {}", row.name, src, tips::MODEL_BROKEN)
                });
                if input.clicked {
                    self.selected = row.name.clone();
                }
            }
        }
        theme::end_text_batch();
        if self.rows.len() > visible {
            let bar_h = lh * visible as f32 / self.rows.len() as f32;
            let t = self.scroll as f32 / max_scroll.max(1) as f32;
            draw_rectangle(r.x + r.w - 9.0, ly + (lh - bar_h) * t, 4.0, bar_h, theme::tone(Color::new(1.0, 0.85, 0.6, 0.4)));
        }
    }

    fn draw_view(&mut self, r: Rect, input: &Input, out: &mut Out, textures: &HashMap<(u8, u8), Texture2D>) {
        panel(r.x, r.y, r.w, r.h);
        let info_h = 120.0;
        let vr = Rect::new(r.x + 12.0, r.y + 12.0, r.w - 24.0, (r.h - 36.0 - info_h).max(60.0));
        let Some(row) = self.rows.iter().find(|x| x.name == self.selected) else {
            return;
        };
        let Some(index) = row.index else {
            kit::muted("Okunamadı", vr.x + 12.0, vr.y + 30.0, vr.w - 24.0, 22.0);
            return;
        };
        let (hw, height) = row.hitbox;
        let size = row.size;
        // Secim degisti: kamera modele oturur
        if self.orbit_for != row.name {
            let extent = size.max_element().max(1.0) + hw;
            self.orbit = Orbit::new(extent * 2.2 + 1.5, vec3(0.0, size.y * 0.5, 0.0));
            self.orbit.max_dist = (extent * 8.0).max(20.0);
            self.orbit_for = row.name.clone();
        }
        self.orbit.handle(vr, input);
        out.tip_if(input.mouse, vr, tips::MODEL_VIEW);
        let cube_x = size.x.max(2.0 * hw) * 0.5 + 1.2;
        let grid = (size.max_element().ceil() as i32 + 3).clamp(3, 30);
        let ref_tex = crate::character::block_cube_textures(textures, crate::blocks::GRASS);
        let m = view3d::render(VIEW_SLOT, vr, &self.orbit, theme::flat::SCENE, || {
            view3d::ground_grid(grid);
            models::draw_model(index, &Mat4::IDENTITY, 0.0, 1.0);
            // 1 blokluk olcu kupu
            let c = vec3(cube_x + 0.5, 0.5, 0.0);
            if let Some(t) = ref_tex {
                crate::character::draw_block_cube_faces(c, Vec3::ONE, t, WHITE);
            } else {
                draw_cube(c, Vec3::ONE, None, theme::tone(Color::new(0.5, 0.5, 0.5, 1.0)));
            }
            draw_cube_wires(c, Vec3::splat(1.003), theme::tone(Color::new(1.0, 0.9, 0.6, 0.5)));
            // Carpisma kutusu
            draw_cube_wires(vec3(0.0, height / 2.0, 0.0), vec3(hw * 2.0, height, hw * 2.0), theme::tone(Color::new(0.35, 0.95, 0.45, 0.9)));
            // On yonu (+Z)
            let z0 = size.z * 0.5 + 0.1;
            view3d::arrow(vec3(0.0, 0.03, z0), vec3(0.0, 0.03, z0 + 1.0), theme::tone(Color::new(1.0, 0.35, 0.3, 1.0)));
        });
        // Etiketler
        let z0 = size.z * 0.5 + 0.1;
        if let Some(p) = view3d::project(&m, vec3(0.0, 0.03, z0 + 1.25), vr) {
            if hit(p, vr.x, vr.y, vr.w, vr.h) {
                theme::centered_shadow_text("Ön", p.x, p.y + 6.0, 18.0, Color::new(1.0, 0.55, 0.5, 1.0));
            }
        }
        if let Some(p) = view3d::project(&m, vec3(cube_x + 0.5, 1.25, 0.0), vr) {
            if hit(p, vr.x, vr.y, vr.w, vr.h) {
                theme::centered_shadow_text("1 blok", p.x, p.y, 16.0, theme::CREAM);
            }
        }
        // Bilgiler
        let iy = vr.y + vr.h + 30.0;
        let col_w = (r.w - 48.0) / 2.0;
        let lines = [
            ("Ad", row.name.clone()),
            ("Dosya", row.file.as_deref().map_or_else(|| "Gömülü".to_string(), short_path)),
            ("Üçgen", row.tris.to_string()),
            ("Boyut (G x Y x D)", fmt_size(size)),
            ("Çarpışma kutusu", format!("{:.2} x {:.2} x {:.2}", hw * 2.0, height, hw * 2.0)),
        ];
        theme::begin_text_batch();
        for (k, (label, value)) in lines.iter().enumerate() {
            let (cx, cy) = if k < 3 { (r.x + 24.0, iy + k as f32 * 28.0) } else { (r.x + 24.0 + col_w, iy + (k - 3) as f32 * 28.0) };
            let lw = theme::text_width(label, 18.0) + 10.0;
            theme::text(label, cx, cy, 18.0, UI_MUTED);
            theme::text(&theme::fit_text(value, col_w - lw - 10.0, 20.0), cx + lw, cy, 20.0, WHITE);
        }
        theme::end_text_batch();
        let hit_r = Rect::new(r.x + 24.0 + col_w, iy + 28.0 - 20.0, col_w, 26.0);
        out.tip_if(input.mouse, hit_r, tips::MODEL_HITBOX);
    }

    fn draw_modal(&mut self, m: &mut Modal, input: &Input, out: &mut Out) {
        let mouse = input.mouse;
        let clicked = input.clicked;
        let esc = is_key_pressed(KeyCode::Escape);
        let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
        match m {
            Modal::None => {}
            Modal::Import { src, bytes, name } => {
                let r = kit::modal_frame("Modeli içe aktar", 620.0, 250.0);
                let file = src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                kit::muted(&file, r.x + 24.0, r.y + 80.0, r.w - 48.0, 18.0);
                let field = Rect::new(r.x + 24.0, r.y + 96.0, r.w - 48.0, 46.0);
                kit::text_box(field, name);
                out.tip_if(mouse, field, tips::MODEL_NAME);
                let problem = name_problem(name, &self.taken(None));
                if let Some(p) = problem {
                    theme::text(p, r.x + 24.0, r.y + 166.0, 18.0, UI_DANGER);
                }
                let bw = (r.w - 60.0) / 2.0;
                let by = r.y + r.h - 64.0;
                let ok = problem.is_none();
                let add = theme::draw_button("Ekle", r.x + 24.0, by, bw, 44.0, mouse, clicked, Style::Primary, ok) || (ok && enter);
                let cancel = theme::draw_button("Vazgeç", r.x + 36.0 + bw, by, bw, 44.0, mouse, clicked, Style::Normal, true) || esc;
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
                let r = kit::modal_frame(&format!("Yeniden adlandır: {old}"), 620.0, 230.0);
                let field = Rect::new(r.x + 24.0, r.y + 76.0, r.w - 48.0, 46.0);
                kit::text_box(field, name);
                out.tip_if(mouse, field, tips::MODEL_NAME);
                let problem = if name == old { Some("") } else { name_problem(name, &self.taken(Some(old))) };
                if let Some(p) = problem {
                    theme::text(p, r.x + 24.0, r.y + 146.0, 18.0, UI_DANGER);
                }
                let bw = (r.w - 60.0) / 2.0;
                let by = r.y + r.h - 64.0;
                let ok = problem.is_none();
                let go = theme::draw_button("Adlandır", r.x + 24.0, by, bw, 44.0, mouse, clicked, Style::Primary, ok) || (ok && enter);
                let cancel = theme::draw_button("Vazgeç", r.x + 36.0 + bw, by, bw, 44.0, mouse, clicked, Style::Normal, true) || esc;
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
                let r = kit::modal_frame(&format!("{name} silinsin mi?"), 560.0, 190.0);
                kit::muted(&short_path(file), r.x + 24.0, r.y + 90.0, r.w - 48.0, 18.0);
                let bw = (r.w - 60.0) / 2.0;
                let by = r.y + r.h - 64.0;
                let del = theme::draw_button("Sil", r.x + 24.0, by, bw, 44.0, mouse, clicked, Style::Danger, true);
                let cancel = theme::draw_button("Vazgeç", r.x + 36.0 + bw, by, bw, 44.0, mouse, clicked, Style::Normal, true) || esc;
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
