//! NewDawn Engine: oyunun gelistirme araci (kaynak paketi, modeller, oyun
//! degerleri, degisiklikler, 3B onizleme, VS Code). Ayni exe;
//! `NewDawnEngine.exe` adiyla ya da `--engine` ile acilinca oyun yerine bu
//! calisir (bkz. main.rs).
//!
//! Engine bir sey kaydedince `engine_link::notify` ile acik oyuna haber
//! verir; oyun degisen seyi yeniden yukler.
//!
//! | Dosya            | Icerik                                              |
//! |------------------|-----------------------------------------------------|
//! | `kit.rs`         | kare girdisi, sekme ciktisi (Out), surgu, pencere   |
//! | `view3d.rs`      | 3B onizleme kamerasi ve render hedefi               |
//! | `models_tab.rs`  | Modeller: liste, ice aktar, adlandir, sil, onizleme |
//! | `tuning_tab.rs`  | Oyun Degerleri formu                                |
//! | `changes.rs`     | dosya izleyici ve degisiklik kaydi                  |
//! | `changes_tab.rs` | Degisiklikler listesi                               |
//! | `preview.rs`     | Onizleme: paket bloklari ve butun canlilar          |
//! | `vscode.rs`      | kaynak klasorunu bulma, VS Code'da acma             |
//! | `os.rs`          | Windows secme penceresi, Explorer, konsolsuz komut  |
mod changes;
mod changes_tab;
mod kit;
mod models_tab;
mod os;
mod preview;
mod tuning_tab;
mod view3d;
mod vscode;

use crate::engine_link::{self, Change};
use crate::resource_packs::{load_pack_textures, pack_index, scan_resource_packs, PackTextures, ResourcePack};
use crate::settings::Settings;
use crate::theme::{self, Style};
use crate::ui::{hit, panel, tooltip, UI_DANGER};
use changes::{Category, ChangeTracker, Source};
use kit::{Input, Out};
use macroquad::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

/// Ipuclari (yalnizca farenin ustunde gorunur)
pub mod tips {
    pub const TAB_PACK: &str = "Kaynak paketi: blok, ikon ve arayüz dokularını boya, paket bilgisini düzenle. \
        Kaydedince açık oyun yeni dokuları hemen kullanır.";
    pub const TAB_MODELS: &str = "Blockbench (.bbmodel) modelli canlılar: içe aktar, yeniden adlandır, sil ve 3B önizle. \
        Blockbench'te kaydedilen değişiklikler kendiliğinden yüklenir.";
    pub const TAB_TUNING: &str = "Oyun değerleri: yürüme hızı, zıplama, yerçekimi, açlık, gün süresi... \
        Kaydedince açık oyun yeni değerleri hemen kullanır.";
    pub const TAB_CHANGES: &str = "Paket, model ve oyun değeri dosyalarındaki her değişiklik: ne zaman, ne oldu ve kim yaptı.";
    pub const TAB_PREVIEW: &str = "Etkin paketin blokları ve bütün canlılar tek 3B sahnede. Dosyalar değişince kendiliğinden yenilenir.";
    pub const VSCODE: &str = "Oyunun kaynak kodunu VS Code'da açar. Orada Claude Code eklentisiyle Claude'a oyunda \
        değişiklik yaptırabilirsin. Kaynak klasörü bulunamazsa bir kez seçmen istenir.";
    pub const GAME_FOLDER: &str = "Oyun klasörünü (paketler, modeller, ayar dosyaları) Explorer'da açar.";
    pub const MODEL_IMPORT: &str = "Bilgisayarından bir Blockbench modeli (.bbmodel) seç. Model oyunun models klasörüne \
        kopyalanır ve dosyanın adıyla yeni bir canlı olur (oyunda /summon <ad>).";
    pub const MODEL_RENAME: &str = "Seçili canlının adını (dosya adını) değiştirir. Dünyalardaki eski adlı canlılar görünmez olabilir.";
    pub const MODEL_DELETE: &str = "Seçili canlının model dosyasını siler. Gömülü test_block silinemez.";
    pub const MODEL_FOLDER: &str = "Modellerin durduğu klasörü Explorer'da açar. Buraya konan .bbmodel dosyaları kendiliğinden yüklenir.";
    pub const MODEL_NAME: &str = "Canlının adı: küçük harf, rakam ve alt çizgi. Oyunda bu adla çağrılır.";
    pub const MODEL_VIEW: &str = "Sürükleyerek döndür, tekerlekle yakınlaştır. Yeşil kutu: çarpışma kutusu. Kırmızı ok: canlının önü. \
        Yanındaki küp 1 blok boyundadır.";
    pub const MODEL_HITBOX: &str = "Çarpışma kutusu (genişlik x boy x derinlik, blok): canlının vurulduğu ve çarptığı alan. \
        Modelin boyutundan hesaplanır.";
    pub const MODEL_BROKEN: &str = "Bu dosya okunamadı ya da aynı adlı başka bir model var; oyunda yüklenmez.";
    pub const TUNING_SAVE: &str = "Değerleri oyun_ayarlari.json dosyasına kaydeder (Ctrl+S). Açık oyun hemen kullanır.";
    pub const TUNING_REVERT: &str = "Kaydedilmemiş değişiklikleri bırakır, dosyadaki değerlere döner.";
    pub const TUNING_DEFAULTS: &str = "Bütün değerleri oyunun varsayılanına getirir. Kaydedene kadar dosya değişmez.";
    pub const TUNING_VALUE: &str = "Tıklayıp sayı yaz, Enter ile uygula";
    pub const TUNING_RESET: &str = "Bu değeri varsayılana getirir";
    pub const FILTER_ALL: &str = "Bütün değişiklikler.";
    pub const FILTER_PACK: &str = "Yalnızca kaynak paketi dosyaları (ResourcePack).";
    pub const FILTER_MODEL: &str = "Yalnızca canlı modelleri (.bbmodel).";
    pub const FILTER_TUNING: &str = "Yalnızca oyun değerleri dosyası (oyun_ayarlari.json).";
    pub const CHANGES_CLEAR: &str = "Listeyi ve engine_degisiklikler.log dosyasını temizler. Dosyalar değişmez.";
    pub const SOURCE_ENGINE: &str = "Bu değişikliği NewDawn Engine yaptı.";
    pub const SOURCE_EXTERNAL: &str = "Bu değişiklik Engine dışından geldi: oyun içi editör, Blockbench ya da elle düzenleme.";
    pub const PREVIEW_VIEW: &str = "Sürükleyerek döndür, tekerlekle yakınlaştır. Arkada etkin paketin blokları, önde bütün canlılar.";
    pub const PREVIEW_LABELS: &str = "Blok ve canlı adlarını göster / gizle.";
    pub const PREVIEW_RESET: &str = "Kamerayı bütün sahneyi görecek şekilde yerleştirir.";

    #[cfg(test)]
    pub fn all() -> Vec<&'static str> {
        vec![
            TAB_PACK, TAB_MODELS, TAB_TUNING, TAB_CHANGES, TAB_PREVIEW, VSCODE, GAME_FOLDER, MODEL_IMPORT, MODEL_RENAME,
            MODEL_DELETE, MODEL_FOLDER, MODEL_NAME, MODEL_VIEW, MODEL_HITBOX, MODEL_BROKEN, TUNING_SAVE, TUNING_REVERT,
            TUNING_DEFAULTS, TUNING_VALUE, TUNING_RESET, FILTER_ALL, FILTER_PACK, FILTER_MODEL, FILTER_TUNING,
            CHANGES_CLEAR, SOURCE_ENGINE, SOURCE_EXTERNAL, PREVIEW_VIEW, PREVIEW_LABELS, PREVIEW_RESET,
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Pack,
    Models,
    Tuning,
    Changes,
    Preview,
}

/// (sekme, ad, ipucu)
const TABS: [(Tab, &str, &str); 5] = [
    (Tab::Pack, "Kaynak Paketi", tips::TAB_PACK),
    (Tab::Models, "Modeller", tips::TAB_MODELS),
    (Tab::Tuning, "Oyun Değerleri", tips::TAB_TUNING),
    (Tab::Changes, "Değişiklikler", tips::TAB_CHANGES),
    (Tab::Preview, "Önizleme", tips::TAB_PREVIEW),
];

const MARGIN: f32 = 12.0;
const SIDEBAR_W: f32 = 230.0;

/// Durum mesaji (kisa sure gorunur)
struct Toast {
    text: String,
    until: f64,
    error: bool,
}

/// Engine'in ust penceresi
#[derive(PartialEq, Eq)]
enum Modal {
    None,
    /// Kapatilirken kaydedilmemis oyun degerleri
    QuitTuning,
}

struct Engine {
    tab: Tab,
    settings: Settings,
    packs: Vec<ResourcePack>,
    pack_idx: usize,
    textures: PackTextures,
    editor: crate::editor::TexEditor,
    /// Paket disaridan degisti: editor bir sonraki acilista diskten okusun
    editor_stale: bool,
    models: models_tab::ModelsTab,
    tuning: tuning_tab::TuningTab,
    tracker: ChangeTracker,
    changes_tab: changes_tab::ChangesTab,
    preview: preview::ScenePreview,
    /// Kaynak klasoru secme penceresi (VS Code icin)
    source_picker: Option<Receiver<Option<PathBuf>>>,
    toast: Option<Toast>,
    modal: Modal,
    running: bool,
}

/// Engine'in ana dongusu
pub async fn run() {
    let settings = Settings::load();
    // Unity benzeri duz gri gorunum ve sade font (yoksa oyunun fontu)
    theme::set_engine_style(true);
    theme::set_font_dir(crate::paths::game_dir().join("fonts"));
    let sans = theme::font_choices().into_iter().any(|(n, _)| n == "Segoe UI");
    theme::set_ui_font(if sans { "Segoe UI" } else { &settings.font });
    // Pencere kapatilinca once kaydedilmemis degisiklik sorulur
    prevent_quit();
    let mut engine = Engine::new(settings).await;
    while engine.running {
        engine.frame().await;
        if !engine.running {
            break;
        }
        next_frame().await;
    }
}

impl Engine {
    async fn new(settings: Settings) -> Engine {
        let packs = scan_resource_packs();
        let pack_idx = pack_index(&packs, &settings.selected_pack);
        let textures = match packs.get(pack_idx) {
            Some(p) => load_pack_textures(p).await,
            None => PackTextures { blocks: HashMap::new(), atlas: crate::render::BlockAtlas::build(&[]) },
        };
        Engine {
            tab: Tab::Pack,
            settings,
            packs,
            pack_idx,
            textures,
            editor: crate::editor::TexEditor::default(),
            editor_stale: false,
            models: models_tab::ModelsTab::new(),
            tuning: tuning_tab::TuningTab::new(),
            tracker: ChangeTracker::new(),
            changes_tab: changes_tab::ChangesTab::new(),
            preview: preview::ScenePreview::new(),
            source_picker: None,
            toast: None,
            modal: Modal::None,
            running: true,
        }
    }

    fn active_pack_folder(&self) -> String {
        self.packs.get(self.pack_idx).map_or_else(|| "Default".to_string(), |p| p.folder.clone())
    }

    /// Paket listesini ve etkin paketin dokularini diskten tazeler. Etkin
    /// paket oyunun ayarindaki secimdir (oyunda degismis olabilir).
    async fn refresh_packs(&mut self) {
        self.settings.selected_pack = Settings::load().selected_pack;
        self.packs = scan_resource_packs();
        self.pack_idx = pack_index(&self.packs, &self.settings.selected_pack);
        if let Some(p) = self.packs.get(self.pack_idx) {
            self.textures = load_pack_textures(p).await;
        }
    }

    fn say(&mut self, text: impl Into<String>, error: bool) {
        let secs = if error { 5.0 } else { 3.0 };
        self.toast = Some(Toast { text: text.into(), until: get_time() + secs, error });
    }

    /// Sekmenin bildirdiklerini uygular
    fn apply(&mut self, out: Out) -> Option<String> {
        for c in out.wrote {
            self.tracker.mark_engine(c);
        }
        for n in out.notify {
            engine_link::notify(n);
        }
        if let Some((t, e)) = out.toast {
            self.say(t, e);
        }
        out.tip
    }

    /// Diskteki degisiklikler: disaridan geldiyse ilgili yer yeniden yuklenir
    async fn poll_changes(&mut self) {
        let new = self.tracker.poll();
        if new.is_empty() {
            return;
        }
        let external = |c: Category| new.iter().any(|e| e.category() == Some(c) && e.source == Source::External);
        if external(Category::Pack) {
            self.refresh_packs().await;
            // Editor kaydedilmemis degisiklik yokken diskten yeniden okur
            self.editor_stale = true;
        }
        if external(Category::Model) {
            crate::mobs::models::reload();
            self.models.refresh();
            engine_link::notify(Change::Models);
        }
        if external(Category::Tuning) {
            self.tuning.reload_from_file();
        }
    }

    /// Pencere kapatilmak istendi
    fn request_quit(&mut self) {
        if self.editor.has_unsaved() {
            self.tab = Tab::Pack;
            self.editor.confirm_quit();
            return;
        }
        if self.tuning.dirty() {
            self.tab = Tab::Tuning;
            self.modal = Modal::QuitTuning;
            return;
        }
        self.running = false;
    }

    async fn frame(&mut self) {
        let mut typed = Vec::new();
        while let Some(c) = get_char_pressed() {
            typed.push(c);
        }
        let input = Input {
            mouse: mouse_position().into(),
            clicked: is_mouse_button_pressed(MouseButton::Left),
            typed,
            wheel: mouse_wheel().1,
            dt: get_frame_time().min(0.1),
        };
        if is_quit_requested() {
            self.request_quit();
            if !self.running {
                return;
            }
        }
        self.poll_changes().await;
        self.poll_source_picker();

        clear_background(theme::flat::WINDOW);
        let (sw, sh) = (screen_width(), screen_height());
        let modal = self.modal != Modal::None;
        let blocked = input.blocked();
        let inp = if modal { &blocked } else { &input };
        let mut tip: Option<String> = None;

        // Kenar cubugu
        let side = Rect::new(MARGIN, MARGIN, SIDEBAR_W, sh - 2.0 * MARGIN);
        tip = tip.or(self.draw_sidebar(side, inp));

        // Sekme
        let area = Rect::new(side.x + side.w + MARGIN, MARGIN, sw - side.w - 3.0 * MARGIN, sh - 2.0 * MARGIN);
        let mut out = Out::default();
        match self.tab {
            Tab::Pack => {
                if self.editor_stale && !self.editor.has_unsaved() {
                    self.editor.open(&self.active_pack_folder());
                    self.editor_stale = false;
                }
                self.editor.set_area(Some(area));
                self.editor.handle_typing(&inp.typed, inp.dt);
                let was_dirty = self.editor.has_unsaved();
                let active = self.active_pack_folder();
                let action = self.editor.draw(&active, inp.mouse, inp.clicked, inp.dt);
                self.apply_editor_action(action, was_dirty).await;
            }
            Tab::Models => {
                self.models.handle_typing(&inp.typed, inp.dt);
                self.models.draw(area, inp, &mut out, &self.textures.blocks);
            }
            Tab::Tuning => {
                self.tuning.handle_typing(&inp.typed, inp.dt);
                self.tuning.draw(area, inp, &mut out);
            }
            Tab::Changes => self.changes_tab.draw(area, inp, &mut out, &mut self.tracker),
            Tab::Preview => self.preview.draw(area, inp, &mut out, &self.textures.blocks),
        }
        if let Some(t) = self.apply(out) {
            tip = Some(t);
        }
        if self.modal == Modal::QuitTuning {
            self.draw_quit_modal(&input);
            tip = None;
        }
        self.draw_toast(area);
        if let Some(t) = tip {
            tooltip(&t, input.mouse);
        }
    }

    fn draw_sidebar(&mut self, r: Rect, input: &Input) -> Option<String> {
        panel(r.x, r.y, r.w, r.h);
        let mut tip = None;
        theme::shadow_text("NewDawn", r.x + 20.0, r.y + 44.0, 32.0, theme::GOLD);
        theme::shadow_text("Engine", r.x + 20.0, r.y + 74.0, 24.0, theme::CREAM);
        let (bx, bw, bh) = (r.x + 16.0, r.w - 32.0, 48.0);
        let mut y = r.y + 104.0;
        for (tab, label, t) in TABS {
            let unsaved = match tab {
                Tab::Pack => self.editor.has_unsaved(),
                Tab::Tuning => self.tuning.dirty(),
                _ => false,
            };
            let text = if unsaved { format!("{label} *") } else { label.to_string() };
            if theme::draw_tab_button(&text, bx, y, bw, bh, input.mouse, input.clicked, self.tab == tab) && self.tab != tab {
                self.switch_tab(tab);
            }
            if hit(input.mouse, bx, y, bw, bh) {
                tip = Some(t.to_string());
            }
            y += bh + 10.0;
        }
        // Alt: klasor ve VS Code
        let vy = r.y + r.h - 16.0 - bh;
        let picking = self.source_picker.is_some();
        if theme::draw_button("VS Code'da aç", bx, vy, bw, bh, input.mouse, input.clicked, Style::Primary, !picking) {
            self.open_vscode();
        }
        if hit(input.mouse, bx, vy, bw, bh) {
            tip = Some(tips::VSCODE.to_string());
        }
        let fy = vy - 10.0 - 42.0;
        if theme::draw_button("Oyun klasörü", bx, fy, bw, 42.0, input.mouse, input.clicked, Style::Normal, true)
            && !os::open_in_explorer(&crate::paths::game_dir())
        {
            self.say("Klasör açılamadı", true);
        }
        if hit(input.mouse, bx, fy, bw, 42.0) {
            tip = Some(tips::GAME_FOLDER.to_string());
        }
        tip
    }

    fn switch_tab(&mut self, tab: Tab) {
        self.tab = tab;
        match tab {
            Tab::Tuning if !self.tuning.dirty() => self.tuning.reload_from_file(),
            Tab::Models => self.models.refresh(),
            _ => {}
        }
    }

    async fn apply_editor_action(&mut self, action: crate::editor::EditorAction, was_dirty: bool) {
        use crate::editor::EditorAction;
        match action {
            EditorAction::None | EditorAction::Back => {}
            EditorAction::Quit => {
                // Editor kaydetti ya da birakti; kaydetmis olabilir
                if was_dirty {
                    self.tracker.mark_engine(Category::Pack);
                    engine_link::notify(Change::Pack);
                }
                if self.tuning.dirty() {
                    self.tab = Tab::Tuning;
                    self.modal = Modal::QuitTuning;
                } else {
                    self.running = false;
                }
            }
            EditorAction::PacksChanged => {
                self.tracker.mark_engine(Category::Pack);
                self.refresh_packs().await;
                engine_link::notify(Change::Pack);
            }
            EditorAction::Saved { .. } => {
                self.tracker.mark_engine(Category::Pack);
                self.refresh_packs().await;
                engine_link::notify(Change::Pack);
                self.say("Kaydedildi", false);
            }
            EditorAction::UsePack(folder) => {
                // Oyunun ayarina yazilir: oyun bir sonraki acilista (ve
                // paket yeniden yuklenince) bu paketi kullanir
                let mut s = Settings::load();
                s.selected_pack = folder.clone();
                s.save();
                self.tracker.mark_engine(Category::Pack);
                self.refresh_packs().await;
                engine_link::notify(Change::Pack);
                self.say(format!("Etkin paket: {folder}"), false);
            }
        }
    }

    /// "VS Code'da aç": kaynak klasoru bulunursa acar, yoksa sectirir
    fn open_vscode(&mut self) {
        match vscode::source_dir() {
            Some(dir) => self.launch_code(&dir),
            None => self.source_picker = Some(os::spawn_picker(os::Pick::Folder)),
        }
    }

    fn launch_code(&mut self, dir: &std::path::Path) {
        match vscode::open_in_code(dir) {
            Ok(()) => self.say("VS Code açılıyor", false),
            Err(e) => self.say(e, true),
        }
    }

    fn poll_source_picker(&mut self) {
        let Some(rx) = &self.source_picker else {
            return;
        };
        let Ok(result) = rx.try_recv() else {
            return;
        };
        self.source_picker = None;
        let Some(dir) = result else {
            return;
        };
        match vscode::remember_source_dir(&dir) {
            Ok(d) => self.launch_code(&d),
            Err(e) => self.say(e, true),
        }
    }

    fn draw_quit_modal(&mut self, input: &Input) {
        let r = kit::modal_frame("Kaydedilmemiş oyun değerleri var", 600.0, 170.0);
        let bw = (r.w - 48.0 - 24.0) / 3.0;
        let by = r.y + r.h - 64.0;
        let (m, c) = (input.mouse, input.clicked);
        if theme::draw_button("Kaydet", r.x + 24.0, by, bw, 44.0, m, c, Style::Primary, true) {
            let mut out = Out::default();
            let ok = self.tuning.save(&mut out);
            self.apply(out);
            self.modal = Modal::None;
            if ok {
                self.running = false;
            }
        } else if theme::draw_button("Kaydetme", r.x + 36.0 + bw, by, bw, 44.0, m, c, Style::Danger, true) {
            self.tuning.discard();
            self.modal = Modal::None;
            self.running = false;
        } else if theme::draw_button("Vazgeç", r.x + 48.0 + 2.0 * bw, by, bw, 44.0, m, c, Style::Normal, true)
            || is_key_pressed(KeyCode::Escape)
        {
            self.modal = Modal::None;
        }
    }

    fn draw_toast(&mut self, area: Rect) {
        let Some(t) = &self.toast else {
            return;
        };
        let left = t.until - get_time();
        if left <= 0.0 {
            self.toast = None;
            return;
        }
        let size = 22.0;
        let text = theme::fit_text(&t.text, area.w - 80.0, size);
        let w = theme::text_width(&text, size) + 48.0;
        let h = 48.0;
        let x = area.x + (area.w - w) / 2.0;
        let y = area.y + area.h - h - 16.0;
        let a = (left as f32 / 0.3).clamp(0.0, 1.0);
        theme::draw_panel_keyed("tooltip", x, y, w, h);
        let c = if t.error { theme::tone(UI_DANGER) } else { theme::tone(theme::GOLD) };
        theme::shadow_text(&text, x + 24.0, y + h / 2.0 + 8.0, size, Color::new(c.r, c.g, c.b, a));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn engine_tooltips_and_labels_are_renderable() {
        for tip in super::tips::all() {
            assert!(!tip.trim().is_empty());
            assert!(crate::theme::renderable(tip), "fontta olmayan harf: {tip}");
        }
        for (_, label, tip) in super::TABS {
            assert!(crate::theme::renderable(label) && !tip.is_empty(), "{label}");
        }
        for c in super::changes::Category::ALL {
            assert!(crate::theme::renderable(c.label()));
        }
    }
}
