//! "Ozellikler" paneli: secimin ozellik izgarasi. Ustte secimin adi ve
//! arama kutusu; altta mavi baslikli, acilir / kapanir bolumler ve satirlar
//! (solda gri ad, sagda deger: sayi kutusu, surgu, onay kutusu, yazi).
use super::changes::{Category, ChangeTracker};
use super::hierarchy::{section_name, Sel};
use super::icons::{self, Icon};
use super::kit::{self, Input, Out};
use super::models::{short_path, ModelStore};
use super::tips;
use super::tuning::{format_value, TuningState, GROUPS};
use crate::editor::{Mode, TexEditor};
use crate::theme::{self, flat, Style};
use crate::tuning::{Tuning, FIELDS};
use macroquad::prelude::*;

const HEADER_H: f32 = 22.0;

/// Ozellik panelinin istedigi is (Engine uygular)
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    RenameModel(String),
    DeleteModel(String),
    ImportModel,
    OpenModelsFolder,
    /// Doku Editoru'nde ac (bolum, girdi)
    OpenTexture(Mode, Option<usize>),
}

/// Cizim icin gerekenler
pub struct Ctx<'a> {
    pub sel: &'a Sel,
    pub editor: &'a TexEditor,
    pub models: &'a ModelStore,
    pub tuning: &'a mut TuningState,
    pub tracker: &'a ChangeTracker,
    pub active_pack: &'a str,
}

pub struct Props {
    pub search: String,
    pub search_focused: bool,
    /// Kapali bolumler (baslik)
    collapsed: Vec<String>,
    scroll: f32,
    content_h: f32,
    backspace: f32,
}

/// Bir karede izgaranin cizim durumu
struct Grid<'a> {
    body: Rect,
    y: f32,
    label_w: f32,
    input: &'a Input,
    blocked: Input,
    out: &'a mut Out,
    query: String,
    collapsed: &'a mut Vec<String>,
    /// Bolumun basligi aramaya uydu: butun satirlari gorunur
    section_all: bool,
    action: Option<Action>,
}

impl Grid<'_> {
    /// Satir tamamen gorunuyorsa gercek girdi, degilse bos girdi
    fn inp(&self, r: Rect) -> &Input {
        if r.y >= self.body.y - 0.5 && r.y + r.h <= self.body.y + self.body.h + 0.5 {
            self.input
        } else {
            &self.blocked
        }
    }

    fn visible(&self, y: f32, h: f32) -> bool {
        y + h > self.body.y && y < self.body.y + self.body.h
    }

    /// Mavi bolum basligi. Doner: bolum acik ve aramaya uyan satiri var mi.
    fn header(&mut self, title: &str, labels: &[&str]) -> bool {
        let title_match = kit::matches(&self.query, title);
        let any = title_match || labels.iter().any(|l| kit::matches(&self.query, l));
        if !any {
            return false;
        }
        self.section_all = title_match;
        let r = Rect::new(self.body.x + 2.0, self.y + 2.0, self.body.w - 4.0, HEADER_H);
        self.y += HEADER_H + 4.0;
        let searching = !self.query.trim().is_empty();
        let open = searching || !self.collapsed.iter().any(|c| c == title);
        if self.visible(r.y, r.h) {
            let inp = self.inp(r);
            let over = inp.over(r);
            let clicked = over && inp.clicked;
            draw_rectangle(r.x, r.y, r.w, r.h, if over { flat::SECTION_HOVER } else { flat::SECTION });
            icons::arrow(r.x + 10.0, r.y + r.h / 2.0, open, flat::TEXT_BRIGHT);
            kit::text_fit(title, r.x + 22.0, r.y + r.h / 2.0, r.w - 30.0, kit::FS, flat::TEXT_BRIGHT);
            if clicked && !searching {
                if open {
                    self.collapsed.push(title.to_string());
                } else {
                    self.collapsed.retain(|c| c != title);
                }
                return !open;
            }
        }
        open
    }

    /// Satirin cercevesi: adi cizer, deger alanini doner (aramaya uymazsa
    /// ya da gorunmuyorsa None; yine de yer kaplar mi: yalnizca uyarsa)
    fn row(&mut self, label: &str, tip: &str) -> Option<Rect> {
        if !self.section_all && !kit::matches(&self.query, label) {
            return None;
        }
        let rh = kit::ROW_H + 1.0;
        let y = self.y;
        self.y += rh;
        if !self.visible(y, rh) {
            return None;
        }
        let lx = self.body.x + 18.0;
        kit::text_fit(label, lx, y + rh / 2.0, self.label_w - 22.0, kit::FS_SMALL, Color::new(0.80, 0.80, 0.80, 1.0));
        if !tip.is_empty() {
            let lr = Rect::new(self.body.x, y, self.label_w, rh);
            if self.inp(lr).over(lr) {
                self.out.tip = Some(tip.to_string());
            }
        }
        let vx = self.body.x + self.label_w;
        Some(Rect::new(vx, y + 1.0, (self.body.x + self.body.w - 8.0 - vx).max(20.0), rh - 2.0))
    }

    /// Salt okunur yazi
    fn text(&mut self, label: &str, value: &str, tip: &str) {
        let Some(v) = self.row(label, tip) else {
            return;
        };
        draw_rectangle(v.x, v.y, v.w, v.h, Color::new(0.0, 0.0, 0.0, 0.10));
        let fitted = theme::fit_text(value, v.w - 10.0, kit::FS_SMALL);
        kit::text_mid(&fitted, v.x + 5.0, v.y + v.h / 2.0, kit::FS_SMALL, flat::TEXT_BRIGHT);
        // Kirpilan uzun yazi ipucunda tam gorunur
        if fitted != value && self.inp(v).over(v) {
            self.out.tip = Some(value.to_string());
        }
    }

    /// Salt okunur onay kutusu
    fn check(&mut self, label: &str, on: bool, tip: &str) {
        let Some(v) = self.row(label, tip) else {
            return;
        };
        icons::checkbox(v.x + 2.0, v.y + (v.h - 14.0) / 2.0, 14.0, on, false);
    }

    /// Dugme satiri: tiklanan dugmenin sirasi
    fn buttons(&mut self, items: &[(&str, Style, bool, &str)]) -> Option<usize> {
        if !self.query.trim().is_empty() && !self.section_all {
            return None;
        }
        let h = 22.0;
        let y = self.y + 3.0;
        self.y += h + 8.0;
        if !self.visible(y, h) {
            return None;
        }
        let mut x = self.body.x + 18.0;
        let mut picked = None;
        for (i, (label, style, enabled, tip)) in items.iter().enumerate() {
            let w = kit::button_w(label).max(70.0);
            if x + w > self.body.x + self.body.w - 6.0 && i > 0 {
                break;
            }
            let r = Rect::new(x, y, w, h);
            let inp = if r.y + r.h <= self.body.y + self.body.h { self.input } else { &self.blocked };
            if kit::button(label, r, inp, self.out, *style, *enabled, tip) {
                picked = Some(i);
            }
            x += w + 6.0;
        }
        picked
    }

    fn gap(&mut self) {
        self.y += 4.0;
    }
}

impl Props {
    pub fn new() -> Self {
        Props { search: String::new(), search_focused: false, collapsed: Vec::new(), scroll: 0.0, content_h: 0.0, backspace: 0.0 }
    }

    pub fn handle_typing(&mut self, typed: &[char], dt: f32) {
        crate::screens::edit_text(&mut self.search, typed, 40, &mut self.backspace, dt);
        if is_key_pressed(KeyCode::Escape) {
            self.search_focused = false;
        }
    }

    pub fn draw(&mut self, body: Rect, ctx: Ctx, input: &Input, out: &mut Out) -> Option<Action> {
        // Ust: secimin adi
        let head = Rect::new(body.x, body.y, body.w, 26.0);
        draw_rectangle(head.x, head.y, head.w, head.h, Color::new(0.0, 0.0, 0.0, 0.10));
        let (icon, title) = title_of(&ctx);
        icons::draw(icon, head.x + 7.0, head.y + 5.0, 16.0, flat::TEXT, true);
        let tc = flat::TEXT_BRIGHT;
        let tx = head.x + 30.0;
        let fitted = theme::fit_text(&title, head.w - 40.0, kit::FS);
        // Kalin gorunum: bir piksel kaydirarak iki kez
        kit::text_mid(&fitted, tx, head.y + 13.0, kit::FS, tc);
        kit::text_mid(&fitted, tx + 1.0, head.y + 13.0, kit::FS, tc);
        // Arama kutusu
        let sr = Rect::new(body.x + 6.0, head.y + head.h + 4.0, body.w - 12.0, 22.0);
        if kit::field(sr, &self.search, "Özellik ara", self.search_focused, input) {
            self.search_focused = true;
        } else if input.clicked {
            self.search_focused = false;
        }
        out.tip_if(input.mouse, sr, tips::PROP_SEARCH);

        let area = Rect::new(body.x, sr.y + sr.h + 4.0, body.w, (body.y + body.h - sr.y - sr.h - 4.0).max(0.0));
        self.scroll = kit::wheel_scroll(self.scroll, area, self.content_h, input, kit::ROW_H * 3.0);
        let label_w = (area.w * 0.42).clamp(90.0, 190.0);
        kit::clip(Some(area));
        theme::begin_text_batch();
        let mut g = Grid {
            body: area,
            y: area.y - self.scroll,
            label_w,
            input,
            blocked: input.blocked(),
            out,
            query: self.search.clone(),
            collapsed: &mut self.collapsed,
            section_all: false,
            action: None,
        };
        let start = g.y;
        match ctx.sel.clone() {
            Sel::Tuning => draw_tuning(&mut g, ctx.tuning, None),
            Sel::TuningGroup(i) => draw_tuning(&mut g, ctx.tuning, Some(i)),
            Sel::Creature(name) => draw_creature(&mut g, ctx.models, &name),
            Sel::Creatures => draw_creatures(&mut g, ctx.models),
            Sel::Pack(Mode::Info) | Sel::PackRoot => draw_pack(&mut g, ctx.editor, ctx.active_pack),
            Sel::Pack(m) => {
                let i = ctx.editor.current_entry(m);
                draw_entry(&mut g, ctx.editor, m, i);
            }
            Sel::Entry(m, i) => draw_entry(&mut g, ctx.editor, m, Some(i)),
            Sel::Changes => draw_changes(&mut g, ctx.tracker),
        }
        let end = g.y;
        let action = g.action.take();
        theme::end_text_batch();
        kit::clip(None);
        self.content_h = end - start + 8.0;
        self.scroll = self.scroll.clamp(0.0, (self.content_h - area.h).max(0.0));
        kit::scrollbar(area, self.content_h, self.scroll);
        action
    }
}

fn title_of(ctx: &Ctx) -> (Icon, String) {
    match ctx.sel {
        Sel::Tuning => (Icon::Sliders, "Oyun Değerleri".into()),
        Sel::TuningGroup(g) => (Icon::Sliders, GROUPS.get(*g).map_or("", |x| x.0).into()),
        Sel::Creature(n) => (Icon::Creature, n.clone()),
        Sel::Creatures => (Icon::Folder, "Canlılar".into()),
        Sel::PackRoot | Sel::Pack(Mode::Info) => (Icon::Pack, ctx.editor.pack_summary().name),
        Sel::Pack(m) => {
            let name = ctx.editor.current_entry(*m).and_then(|i| ctx.editor.entry_info(*m, i)).map(|e| e.name);
            (entry_icon(*m), name.unwrap_or_else(|| section_name(*m).to_string()))
        }
        Sel::Entry(m, i) => (entry_icon(*m), ctx.editor.entry_info(*m, *i).map_or_else(String::new, |e| e.name)),
        Sel::Changes => (Icon::List, "Değişiklikler".into()),
    }
}

fn entry_icon(m: Mode) -> Icon {
    match m {
        Mode::Blocks => Icon::Cube,
        Mode::Icons => Icon::Image,
        Mode::Ui => Icon::Window,
        Mode::Info => Icon::Info,
    }
}

/// Bolumdeki girdinin tur adi
pub fn kind_name(m: Mode) -> &'static str {
    match m {
        Mode::Blocks => "Blok",
        Mode::Icons => "İkon",
        Mode::Ui => "Arayüz",
        Mode::Info => "Paket",
    }
}

fn draw_tuning(g: &mut Grid, st: &mut TuningState, only: Option<usize>) {
    let def = Tuning::default();
    let mut clicked_value = None;
    for (gi, (title, keys)) in GROUPS.iter().enumerate() {
        if only.is_some_and(|o| o != gi) {
            continue;
        }
        let labels: Vec<&str> = keys.iter().filter_map(|k| super::tuning::field_index(k)).map(|i| FIELDS[i].label).collect();
        if !g.header(title, &labels) {
            continue;
        }
        for key in keys.iter() {
            let Some(i) = super::tuning::field_index(key) else {
                continue;
            };
            let f = &FIELDS[i];
            let v = st.value(i);
            let changed = (v - st.saved_value(i)).abs() > 1e-6;
            let label = if changed { format!("{} *", f.label) } else { f.label.to_string() };
            let Some(vr) = g.row(&label, f.tip) else {
                continue;
            };
            let full = vr.y >= g.body.y - 0.5 && vr.y + vr.h <= g.body.y + g.body.h + 0.5;
            let blocked = g.input.blocked();
            let inp: &Input = if full { g.input } else { &blocked };
            // [surgu] [sayi] [varsayilan]
            let reset_w = 20.0;
            let num_w = 62.0f32.min(vr.w - reset_w - 4.0);
            let slider_w = vr.w - num_w - reset_w - 8.0;
            if slider_w >= 50.0 {
                let sr = Rect::new(vr.x, vr.y, slider_w, vr.h);
                let mut t = (v - f.min) / (f.max - f.min);
                let mut drag = st.dragging == Some(i);
                if kit::slider(sr, &mut t, inp, &mut drag) {
                    st.set(i, f.min + t * (f.max - f.min));
                    st.editing = None;
                }
                if drag {
                    st.dragging = Some(i);
                } else if st.dragging == Some(i) {
                    st.dragging = None;
                }
                g.out.tip_if(inp.mouse, sr, f.tip);
            }
            let nr = Rect::new(vr.x + vr.w - reset_w - 4.0 - num_w, vr.y, num_w, vr.h);
            let editing = st.editing.as_ref().filter(|(k, _)| *k == i).map(|(_, t)| t.clone());
            let shown = editing.clone().unwrap_or_else(|| format_value(v, f));
            if kit::field(nr, &shown, "", editing.is_some(), inp) {
                clicked_value = Some(i);
            }
            if inp.over(nr) {
                g.out.tip = Some(format!("{} ({} - {})", tips::TUNING_VALUE, format_value(f.min, f), format_value(f.max, f)));
            }
            let d = def.value(f.key).unwrap_or(0.0);
            let rr = Rect::new(vr.x + vr.w - reset_w, vr.y + (vr.h - 20.0) / 2.0, reset_w, 20.0);
            let tip = format!("{}: {}", tips::TUNING_RESET, format_value(d, f));
            if kit::tool_button(Icon::Undo, rr, inp, g.out, (v - d).abs() > 1e-6, false, &tip) {
                st.set(i, d);
                st.editing = None;
            }
        }
        let dirty = st.dirty();
        let pick = g.buttons(&[
            ("Kaydet", Style::Primary, dirty, tips::TUNING_SAVE),
            ("Geri al", Style::Normal, dirty, tips::TUNING_REVERT),
            ("Varsayılan", Style::Normal, !st.group_is_default(gi), tips::TUNING_GROUP_DEFAULTS),
        ]);
        match pick {
            Some(0) => {
                st.save(g.out);
            }
            Some(1) => st.discard(),
            Some(2) => st.reset_group(gi),
            _ => {}
        }
        g.gap();
    }
    if g.header("Dosya", &["Dosya", "Durum"]) {
        g.text("Dosya", crate::tuning::FILE_NAME, tips::TUNING_FILE);
        g.text("Durum", if st.dirty() { "Kaydedilmedi" } else { "Kayıtlı" }, "");
    }
    // Sayi kutusuna tiklandi: yazmaya basla; baska yere tiklandi: uygula
    if let Some(i) = clicked_value {
        st.start_edit(i);
    } else if g.input.clicked && st.editing.is_some() {
        st.commit_edit();
    }
}

fn draw_creature(g: &mut Grid, models: &ModelStore, name: &str) {
    let Some(row) = models.row(name) else {
        return;
    };
    let file = row.file.as_deref().map_or_else(|| "Gömülü (exe içinde)".to_string(), short_path);
    if g.header("Genel", &["Ad", "Dosya", "Üçgen", "Durum"]) {
        g.text("Ad", &row.name, tips::MODEL_NAME);
        g.text("Dosya", &file, "");
        if row.index.is_some() {
            g.text("Üçgen", &row.tris.to_string(), "");
            g.text("Durum", "Yüklü", "");
        } else {
            g.text("Durum", "Okunamadı", tips::MODEL_BROKEN);
        }
    }
    if row.index.is_some() {
        let s = row.size;
        if g.header("Boyut", &["Genişlik", "Yükseklik", "Derinlik", "G x Y x D"]) {
            g.text("Genişlik (X)", &format!("{:.2} blok", s.x), "");
            g.text("Yükseklik (Y)", &format!("{:.2} blok", s.y), "");
            g.text("Derinlik (Z)", &format!("{:.2} blok", s.z), "");
            g.text("G x Y x D", &super::models::fmt_size(s), "");
        }
        let (hw, h) = row.hitbox;
        if g.header("Çarpışma", &["Yarı genişlik", "Boy", "Kutu"]) {
            g.text("Yarı genişlik", &format!("{hw:.2} blok"), tips::MODEL_HITBOX);
            g.text("Boy", &format!("{h:.2} blok"), tips::MODEL_HITBOX);
            g.text("Kutu", &format!("{:.2} x {:.2} x {:.2}", hw * 2.0, h, hw * 2.0), tips::MODEL_HITBOX);
        }
    }
    if g.header("İşlemler", &[]) {
        let editable = models.editable(name);
        let pick = g.buttons(&[
            ("Yeniden adlandır", Style::Normal, editable, tips::MODEL_RENAME),
            ("Sil", Style::Danger, editable, tips::MODEL_DELETE),
            ("Klasörü aç", Style::Normal, true, tips::MODEL_FOLDER),
        ]);
        g.action = match pick {
            Some(0) => Some(Action::RenameModel(name.to_string())),
            Some(1) => Some(Action::DeleteModel(name.to_string())),
            Some(2) => Some(Action::OpenModelsFolder),
            _ => g.action.take(),
        };
    }
}

fn draw_creatures(g: &mut Grid, models: &ModelStore) {
    if g.header("Genel", &["Canlı sayısı", "Okunamayan", "Klasör"]) {
        let ok = models.rows.iter().filter(|r| r.index.is_some()).count();
        let broken = models.rows.len() - ok;
        g.text("Canlı sayısı", &ok.to_string(), "");
        g.text("Okunamayan", &broken.to_string(), tips::MODEL_BROKEN);
        g.text("Klasör", &short_path(&crate::mobs::models::user_model_dir()), tips::MODEL_FOLDER);
    }
    if g.header("İşlemler", &[]) {
        let pick = g.buttons(&[
            ("İçe aktar", Style::Primary, !models.picking(), tips::MODEL_IMPORT),
            ("Klasörü aç", Style::Normal, true, tips::MODEL_FOLDER),
        ]);
        g.action = match pick {
            Some(0) => Some(Action::ImportModel),
            Some(1) => Some(Action::OpenModelsFolder),
            _ => g.action.take(),
        };
    }
}

fn draw_entry(g: &mut Grid, editor: &TexEditor, m: Mode, i: Option<usize>) {
    let Some(info) = i.and_then(|i| editor.entry_info(m, i)) else {
        return;
    };
    let pack = editor.pack_summary();
    if g.header("Genel", &["Ad", "Tür", "Dosya", "Paket"]) {
        g.text("Ad", &info.name, "");
        g.text("Tür", kind_name(m), "");
        g.text("Dosya", &info.file, "");
        g.text("Paket", &pack.name, "");
    }
    if let Some(id) = info.block_id {
        if g.header("Blok", &["Kimlik", "Yönlü", "Yüz boyu"]) {
            g.text("Kimlik", &id.to_string(), "");
            g.check("Yönlü", crate::resource_packs::is_oriented(id), tips::BLOCK_ORIENTED);
            g.text("Yüz boyu", &format!("{} x {} piksel", info.size.0, info.size.1), "");
        }
    } else if g.header("Resim", &["Boyut"]) {
        g.text("Boyut", &format!("{} x {} piksel", info.size.0, info.size.1), "");
    }
    if g.header("Durum", &["Kendi dosyası"]) {
        g.check("Kendi dosyası", info.own, tips::ENTRY_OWN);
    }
    if g.header("İşlemler", &[]) && g.buttons(&[("Doku Editöründe aç", Style::Primary, true, tips::OPEN_TEXTURE)]) == Some(0) {
        g.action = Some(Action::OpenTexture(m, i));
    }
}

fn draw_pack(g: &mut Grid, editor: &TexEditor, active: &str) {
    let p = editor.pack_summary();
    if g.header("Paket", &["Ad", "Yapımcı", "Açıklama", "Sürüm", "Klasör", "Salt okunur", "Oyunda etkin"]) {
        g.text("Ad", &p.name, "");
        g.text("Yapımcı", &p.author, "");
        g.text("Açıklama", &p.description, "");
        g.text("Sürüm", &p.version, "");
        g.text("Klasör", &format!("ResourcePack/{}", p.folder), "");
        g.check("Salt okunur", p.read_only, tips::PACK_READ_ONLY);
        g.check("Oyunda etkin", p.folder == active, tips::PACK_ACTIVE);
    }
    if g.header("İçerik", &["Bloklar", "İkonlar", "Arayüz parçaları"]) {
        g.text("Bloklar", &editor.entry_count(Mode::Blocks).to_string(), "");
        g.text("İkonlar", &editor.entry_count(Mode::Icons).to_string(), "");
        g.text("Arayüz parçaları", &editor.entry_count(Mode::Ui).to_string(), "");
    }
    if g.header("İşlemler", &[]) && g.buttons(&[("Doku Editöründe aç", Style::Primary, true, tips::OPEN_TEXTURE)]) == Some(0) {
        g.action = Some(Action::OpenTexture(Mode::Info, None));
    }
}

fn draw_changes(g: &mut Grid, tracker: &ChangeTracker) {
    if g.header("Özet", &["Toplam", "Son değişiklik"]) {
        g.text("Toplam", &tracker.entries.len().to_string(), "");
        for c in [Category::Pack, Category::Model, Category::Tuning] {
            let n = tracker.entries.iter().filter(|e| e.category() == Some(c)).count();
            g.text(c.label(), &n.to_string(), "");
        }
        let last = tracker.entries.last().map_or_else(|| "-".to_string(), |e| crate::saves::format_date(e.secs));
        g.text("Son değişiklik", &last, "");
    }
}
