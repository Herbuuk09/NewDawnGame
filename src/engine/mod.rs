//! NewDawn Engine: oyunun gelistirme araci (kaynak paketi, canli modelleri,
//! oyun degerleri, degisiklikler, 3B sahne, VS Code). Ayni exe;
//! `NewDawnEngine.exe` adiyla ya da `--engine` ile acilinca oyun yerine bu
//! calisir (bkz. main.rs).
//!
//! Yerlesim (oyun motoru editorleri gibi): ustte menu ve simge cubugu; solda
//! Hiyerarsi, ortada belgeler (Sahne, Doku Editoru), sagda Ozellikler,
//! altta Varliklar / Degisiklikler / Cikti; en altta durum cubugu.
//!
//! Engine bir sey kaydedince `engine_link::notify` ile acik oyuna haber
//! verir; oyun degisen seyi yeniden yukler.
//!
//! | Dosya            | Icerik                                              |
//! |------------------|-----------------------------------------------------|
//! | `dock.rs`        | panel yerlesimi, ayiricilar, engine.txt boyutlari   |
//! | `menubar.rs`     | menu cubugu ve acilir listeler                      |
//! | `toolbar.rs`     | simge cubugu                                        |
//! | `statusbar.rs`   | durum cubugu                                        |
//! | `hierarchy.rs`   | Hiyerarsi agaci, secim (Sel)                        |
//! | `properties.rs`  | Ozellikler izgarasi                                 |
//! | `assets.rs`      | Varliklar izgarasi, Cikti                           |
//! | `viewport.rs`    | Sahne: 3B gorunum, gorunum cubugu, eksen simgesi    |
//! | `thumbs.rs`      | varliklarin 3B kucuk resimleri                      |
//! | `icons.rs`       | sekillerle cizilen simgeler                         |
//! | `kit.rs`         | kare girdisi, Out, kucuk duz araclar                |
//! | `view3d.rs`      | 3B kamera ve render hedefi                          |
//! | `models.rs`      | canli modelleri: ice aktar, adlandir, sil           |
//! | `tuning.rs`      | Oyun Degerleri durumu, gruplar, geri al             |
//! | `changes.rs`     | dosya izleyici ve degisiklik kaydi                  |
//! | `changes_tab.rs` | Degisiklikler listesi                               |
//! | `vscode.rs`      | kaynak klasorunu bulma, VS Code'da acma             |
//! | `os.rs`          | secme penceresi, Explorer, oyunu baslatma           |
mod assets;
mod changes;
mod changes_tab;
mod dock;
mod hierarchy;
mod icons;
mod kit;
mod menubar;
mod models;
mod os;
mod properties;
mod statusbar;
mod thumbs;
mod toolbar;
mod tuning;
mod view3d;
mod viewport;
mod vscode;

use crate::editor::Mode;
use crate::engine_link::{self, Change};
use crate::resource_packs::{load_pack_textures, pack_index, scan_resource_packs, PackTextures, ResourcePack};
use crate::settings::Settings;
use crate::theme::{self, flat, Style};
use changes::{Category, ChangeTracker, Source};
use dock::{DockSizes, Splitter};
use hierarchy::Sel;
use icons::Icon;
use kit::{Input, Out};
use macroquad::prelude::*;
use menubar::{Item, Menu};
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
    pub const TUNING_GROUP_DEFAULTS: &str = "Bu bölümdeki değerleri oyunun varsayılanına getirir. Kaydedene kadar dosya değişmez.";
    pub const TUNING_VALUE: &str = "Tıklayıp sayı yaz, Enter ile uygula";
    pub const TUNING_RESET: &str = "Bu değeri varsayılana getirir";
    pub const TUNING_FILE: &str = "Oyun değerlerinin dosyası (oyun klasöründe).";
    pub const FILTER_ALL: &str = "Bütün değişiklikler.";
    pub const FILTER_PACK: &str = "Yalnızca kaynak paketi dosyaları (ResourcePack).";
    pub const FILTER_MODEL: &str = "Yalnızca canlı modelleri (.bbmodel).";
    pub const FILTER_TUNING: &str = "Yalnızca oyun değerleri dosyası (oyun_ayarlari.json).";
    pub const CHANGES_CLEAR: &str = "Listeyi ve engine_degisiklikler.log dosyasını temizler. Dosyalar değişmez.";
    pub const SOURCE_ENGINE: &str = "Bu değişikliği NewDawn Engine yaptı.";
    pub const SOURCE_EXTERNAL: &str = "Bu değişiklik Engine dışından geldi: oyun içi editör, Blockbench ya da elle düzenleme.";
    pub const PREVIEW_VIEW: &str = "Sürükleyerek döndür, tekerlekle yakınlaştır. Arkada etkin paketin blokları, önde bütün canlılar.";
    pub const PREVIEW_LABELS: &str = "Blok ve canlı adlarını göster / gizle.";
    pub const PREVIEW_RESET: &str = "Kamerayı seçili şeyi görecek şekilde yerleştirir.";
    pub const BLOCK_VIEW: &str = "Sürükleyerek döndür, tekerlekle yakınlaştır. Blok etkin paketin dokularıyla çizilir.";
    pub const VIEW_HITBOX: &str = "Canlının çarpışma kutusunu göster / gizle.";
    pub const VIEW_GRID: &str = "Yer ızgarasını ve eksenleri göster / gizle.";
    pub const PROP_SEARCH: &str = "Özellikleri adına göre süzer.";
    pub const ASSET_FILTER: &str = "Varlıkları adına ya da türüne (Model, Blok, İkon, Arayüz) göre süzer.";
    pub const ASSET_MODEL: &str = "Canlı modeli. Çift tıkla: Sahne'de aç.";
    pub const ASSET_OWN: &str = "Paketin kendi dosyası var. Çift tıkla: Doku Editörü'nde aç.";
    pub const ASSET_DEFAULT: &str = "Paketin kendi dosyası yok, oyunda Default paketinden gelir. Çift tıkla: Doku Editörü'nde aç.";
    pub const BLOCK_ORIENTED: &str = "Yan yüzleri birbirinden farklı bloklar koyulunca ön yüzü oyuncuya döner.";
    pub const ENTRY_OWN: &str = "Paketin bu girdi için kendi dosyası var mı (yoksa Default paketinden gelir).";
    pub const OPEN_TEXTURE: &str = "Doku Editörü belgesinde açar.";
    pub const PACK_READ_ONLY: &str = "Default paketi oyunla gelir ve salt okunurdur; değiştirmek için kopyası oluşturulur.";
    pub const PACK_ACTIVE: &str = "Oyunun şu an kullandığı paket.";
    pub const OUTPUT_CLEAR: &str = "Çıktı listesini temizler.";
    pub const SAVE: &str = "Kaydedilmemiş her şeyi kaydeder: oyun değerleri ve açık doku (Ctrl+S).";
    pub const UNDO: &str = "Geri al (Ctrl+Z): açık belgede ya da oyun değerlerinde son değişiklik.";
    pub const REDO: &str = "Yinele (Ctrl+Y).";
    pub const LAUNCH: &str = "Oyunu ayrı bir pencerede başlatır (aynı oyun klasörüyle). Engine'de kaydedilenleri açık oyun hemen kullanır.";
    pub const SCENE_DOC: &str = "3B sahne: seçili canlı, blok ya da bütün sahne.";
    pub const TEXTURE_DOC: &str = "Doku Editörü: blok, ikon ve arayüz dokularını boya.";
    pub const CLOSE_DOC: &str = "Belgeyi kapat (kaydedilmemiş değişiklikler korunur).";
    pub const CLOSE_PANEL: &str = "Paneli gizle (Görünüm menüsünden geri açılır).";
    pub const VIEW_PANEL: &str = "Paneli göster / gizle.";
    pub const RESET_LAYOUT: &str = "Panel boyutlarını ve görünürlüklerini ilk haline getirir.";
    pub const ABOUT: &str = "Sürüm ve oyun klasörü.";
    pub const QUIT: &str = "Engine'i kapatır; kaydedilmemiş değişiklik varsa sorulur.";

    #[cfg(test)]
    pub fn all() -> Vec<&'static str> {
        vec![
            TAB_PACK, TAB_MODELS, TAB_TUNING, TAB_CHANGES, VSCODE, GAME_FOLDER, MODEL_IMPORT, MODEL_RENAME, MODEL_DELETE,
            MODEL_FOLDER, MODEL_NAME, MODEL_VIEW, MODEL_HITBOX, MODEL_BROKEN, TUNING_SAVE, TUNING_REVERT, TUNING_GROUP_DEFAULTS,
            TUNING_VALUE, TUNING_RESET, TUNING_FILE, FILTER_ALL, FILTER_PACK, FILTER_MODEL, FILTER_TUNING, CHANGES_CLEAR,
            SOURCE_ENGINE, SOURCE_EXTERNAL, PREVIEW_VIEW, PREVIEW_LABELS, PREVIEW_RESET, BLOCK_VIEW, VIEW_HITBOX, VIEW_GRID,
            PROP_SEARCH, ASSET_FILTER, ASSET_MODEL, ASSET_OWN, ASSET_DEFAULT, BLOCK_ORIENTED, ENTRY_OWN, OPEN_TEXTURE,
            PACK_READ_ONLY, PACK_ACTIVE, OUTPUT_CLEAR, SAVE, UNDO, REDO, LAUNCH, SCENE_DOC, TEXTURE_DOC, CLOSE_DOC,
            CLOSE_PANEL, VIEW_PANEL, RESET_LAYOUT, ABOUT, QUIT,
        ]
    }
}

/// Menu / simge cubugu komutu
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Save,
    Undo,
    Redo,
    ImportModel,
    OpenGameFolder,
    OpenModelsFolder,
    OpenVsCode,
    LaunchGame,
    Quit,
    TogglePanel(Panel),
    ShowScene,
    ShowTexture,
    ResetLayout,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Left,
    Right,
    Bottom,
}

/// Ortadaki belge
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doc {
    Scene,
    Texture,
}

/// Alt panelin sekmesi
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bottom {
    Assets,
    Changes,
    Output,
}

const BOTTOM_TABS: [(Bottom, &str); 3] = [(Bottom::Assets, "Varlıklar"), (Bottom::Changes, "Değişiklikler"), (Bottom::Output, "Çıktı")];
/// Belge sekme seridi
const DOC_TABS_H: f32 = 24.0;

/// Engine'in ust penceresi
#[derive(PartialEq, Eq)]
enum Modal {
    None,
    /// Kapatilirken kaydedilmemis oyun degerleri
    QuitTuning,
    About,
}

struct Engine {
    settings: Settings,
    packs: Vec<ResourcePack>,
    pack_idx: usize,
    textures: PackTextures,
    /// Paket dokulari her yuklendiginde artar (kucuk resimler yenilensin)
    pack_gen: u64,
    editor: crate::editor::TexEditor,
    /// Paket disaridan degisti: editor kaydedilmemis degisiklik yokken diskten okusun
    editor_stale: bool,
    models: models::ModelStore,
    tuning: tuning::TuningState,
    tracker: ChangeTracker,
    changes_tab: changes_tab::ChangesTab,
    viewport: viewport::Viewport,
    thumbs: thumbs::Thumbs,
    hierarchy: hierarchy::Hierarchy,
    props: properties::Props,
    asset_view: assets::AssetView,
    output: assets::OutputView,
    log: Vec<assets::LogLine>,
    /// Durum cubugu mesaji: (yazi, bitis zamani, hata mi)
    status: Option<(String, f64, bool)>,
    menubar: menubar::MenuBar,
    dock: DockSizes,
    dragging: Option<Splitter>,
    cursor: Option<Splitter>,
    sel: Sel,
    doc: Doc,
    /// "Doku Editörü" sekmesi acik mi
    tex_open: bool,
    bottom: Bottom,
    /// Kaynak klasoru secme penceresi (VS Code icin)
    source_picker: Option<Receiver<Option<PathBuf>>>,
    modal: Modal,
    running: bool,
}

/// `--engine-shot <dosya.png>`: ~30 kare cizip ekran goruntusunu kaydeder ve kapanir
fn shot_path() -> Option<PathBuf> {
    let mut it = std::env::args().skip_while(|a| a != "--engine-shot");
    it.next()?;
    it.next().map(PathBuf::from)
}

/// Engine'in ana dongusu
pub async fn run() {
    let settings = Settings::load();
    // Duz gri gorunum ve sade font (yoksa oyunun fontu)
    theme::set_engine_style(true);
    theme::set_font_dir(crate::paths::game_dir().join("fonts"));
    let sans = theme::font_choices().into_iter().any(|(n, _)| n == "Segoe UI");
    theme::set_ui_font(if sans { "Segoe UI" } else { &settings.font });
    // Pencere kapatilinca once kaydedilmemis degisiklik sorulur
    prevent_quit();
    let shot = shot_path();
    let mut engine = Engine::new(settings).await;
    // Ekran goruntusu icin baslangic secimi: --engine-select ayarlar|degisiklikler|<canli>
    if shot.is_some() {
        let mut it = std::env::args().skip_while(|a| a != "--engine-select");
        it.next();
        if let Some(s) = it.next() {
            engine.sel = match s.as_str() {
                "ayarlar" => Sel::TuningGroup(0),
                "degisiklikler" => Sel::Changes,
                "bloklar" => Sel::Pack(crate::editor::Mode::Blocks),
                name => Sel::Creature(name.to_string()),
            };
        }
    }
    let mut frames = 0u32;
    while engine.running {
        engine.frame().await;
        if !engine.running {
            break;
        }
        frames += 1;
        if let Some(p) = shot.as_ref().filter(|_| frames >= 30) {
            get_screen_data().export_png(&p.to_string_lossy());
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
        let active = packs.get(pack_idx).map_or_else(|| "Default".to_string(), |p| p.folder.clone());
        let mut editor = crate::editor::TexEditor::default();
        editor.open(&active);
        let mut e = Engine {
            settings,
            packs,
            pack_idx,
            textures,
            pack_gen: 1,
            editor,
            editor_stale: false,
            models: models::ModelStore::new(),
            tuning: tuning::TuningState::new(),
            tracker: ChangeTracker::new(),
            changes_tab: changes_tab::ChangesTab::new(),
            viewport: viewport::Viewport::new(),
            thumbs: thumbs::Thumbs::new(),
            hierarchy: hierarchy::Hierarchy::new(),
            props: properties::Props::new(),
            asset_view: assets::AssetView::new(),
            output: assets::OutputView::new(),
            log: Vec::new(),
            status: None,
            menubar: menubar::MenuBar::new(),
            dock: dock::load(),
            dragging: None,
            cursor: None,
            sel: Sel::Creatures,
            doc: Doc::Scene,
            tex_open: false,
            bottom: Bottom::Assets,
            source_picker: None,
            modal: Modal::None,
            running: true,
        };
        e.log_line("NewDawn Engine açıldı", false);
        e
    }

    fn active_pack_folder(&self) -> String {
        self.packs.get(self.pack_idx).map_or_else(|| "Default".to_string(), |p| p.folder.clone())
    }

    fn active_pack_name(&self) -> String {
        self.packs.get(self.pack_idx).map_or_else(|| "Default".to_string(), |p| p.manifest.name.clone())
    }

    /// Paket listesini ve etkin paketin dokularini diskten tazeler. Etkin
    /// paket oyunun ayarindaki secimdir (oyunda degismis olabilir).
    async fn refresh_packs(&mut self) {
        self.settings.selected_pack = Settings::load().selected_pack;
        self.packs = scan_resource_packs();
        self.pack_idx = pack_index(&self.packs, &self.settings.selected_pack);
        if let Some(p) = self.packs.get(self.pack_idx) {
            self.textures = load_pack_textures(p).await;
            self.pack_gen += 1;
        }
    }

    fn log_line(&mut self, text: &str, error: bool) {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let date = crate::saves::format_date(secs);
        let time = date.rsplit(' ').next().unwrap_or("").to_string();
        self.log.push(assets::LogLine { time, text: text.to_string(), error });
        let extra = self.log.len().saturating_sub(assets::MAX_LOG);
        self.log.drain(..extra);
    }

    /// Durum cubugunda mesaj (ve Cikti'ya satir)
    fn say(&mut self, text: impl Into<String>, error: bool) {
        let text = text.into();
        self.log_line(&text, error);
        let secs = if error { 8.0 } else { 5.0 };
        self.status = Some((text, get_time() + secs, error));
    }

    /// Panellerin bildirdiklerini uygular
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
            self.log_line("Kaynak paketi dışarıda değişti, yeniden yüklendi", false);
        }
        if external(Category::Model) {
            crate::mobs::models::reload();
            self.models.refresh();
            engine_link::notify(Change::Models);
            self.log_line("Modeller dışarıda değişti, yeniden yüklendi", false);
        }
        if external(Category::Tuning) {
            self.tuning.reload_from_file();
            self.log_line("Oyun değerleri dosyası dışarıda değişti", false);
        }
    }

    /// Pencere kapatilmak istendi
    fn request_quit(&mut self) {
        if self.editor.has_unsaved() {
            self.open_texture();
            self.editor.confirm_quit();
            return;
        }
        if self.tuning.dirty() {
            self.sel = Sel::Tuning;
            self.modal = Modal::QuitTuning;
            return;
        }
        self.running = false;
    }

    fn open_texture(&mut self) {
        self.tex_open = true;
        self.doc = Doc::Texture;
    }

    /// Hiyerarsiden / varliklardan secim. `open`: cift tik ya da gezinme
    /// (ilgili belge one gelir).
    fn select(&mut self, s: Sel, open: bool) {
        match &s {
            Sel::Pack(m) => {
                self.editor.engine_select(*m, None);
                self.open_texture();
            }
            Sel::Entry(m, i) if open => {
                self.editor.engine_select(*m, Some(*i));
                self.open_texture();
            }
            Sel::Creature(_) | Sel::Creatures if open => self.doc = Doc::Scene,
            Sel::Creatures => self.models.refresh(),
            Sel::Tuning | Sel::TuningGroup(_) if !self.tuning.dirty() => self.tuning.reload_from_file(),
            Sel::Changes => {
                self.bottom = Bottom::Changes;
                self.dock.show_bottom = true;
            }
            _ => {}
        }
        self.sel = s;
    }

    /// Secim gecerli kalsin: editorun kendi bolum sekmesi, silinen canli...
    fn sync_selection(&mut self) {
        if let Some(n) = self.models.select.take() {
            self.sel = Sel::Creature(n);
        }
        match &self.sel {
            Sel::Pack(m) if self.doc == Doc::Texture && *m != self.editor.mode() => self.sel = Sel::Pack(self.editor.mode()),
            Sel::Creature(n) if self.models.row(n).is_none() => self.sel = Sel::Creatures,
            Sel::Entry(m, i) if *i >= self.editor.entry_count(*m) => self.sel = Sel::Pack(*m),
            _ => {}
        }
    }

    fn can_undo(&self) -> bool {
        if self.doc == Doc::Texture && self.tex_open {
            self.editor.can_undo()
        } else {
            self.tuning.can_undo()
        }
    }

    fn can_redo(&self) -> bool {
        if self.doc == Doc::Texture && self.tex_open {
            self.editor.can_redo()
        } else {
            self.tuning.can_redo()
        }
    }

    fn anything_unsaved(&self) -> bool {
        self.tuning.dirty() || self.editor.has_unsaved()
    }

    async fn run_cmd(&mut self, cmd: Cmd, out: &mut Out) {
        match cmd {
            Cmd::Save => {
                if self.tuning.dirty() {
                    self.tuning.save(out);
                }
                if self.editor.has_unsaved() {
                    self.open_texture();
                    let action = self.editor.engine_save();
                    self.apply_editor_action(action, true).await;
                }
            }
            Cmd::Undo => {
                if self.doc == Doc::Texture && self.tex_open {
                    self.editor.engine_undo();
                } else {
                    self.tuning.undo();
                }
            }
            Cmd::Redo => {
                if self.doc == Doc::Texture && self.tex_open {
                    self.editor.engine_redo();
                } else {
                    self.tuning.redo();
                }
            }
            Cmd::ImportModel => self.models.start_import(),
            Cmd::OpenGameFolder => {
                if !os::open_in_explorer(&crate::paths::game_dir()) {
                    out.err("Klasör açılamadı");
                }
            }
            Cmd::OpenModelsFolder => {
                if !os::open_in_explorer(&crate::mobs::models::user_model_dir()) {
                    out.err("Klasör açılamadı");
                }
            }
            Cmd::OpenVsCode => self.open_vscode(),
            Cmd::LaunchGame => match os::launch_game(&crate::paths::game_dir()) {
                Ok(()) => out.ok("Oyun başlatılıyor"),
                Err(e) => out.err(format!("Oyun başlatılamadı: {e}")),
            },
            Cmd::Quit => self.request_quit(),
            Cmd::TogglePanel(p) => {
                match p {
                    Panel::Left => self.dock.show_left = !self.dock.show_left,
                    Panel::Right => self.dock.show_right = !self.dock.show_right,
                    Panel::Bottom => self.dock.show_bottom = !self.dock.show_bottom,
                }
                dock::save(&self.dock);
            }
            Cmd::ShowScene => self.doc = Doc::Scene,
            Cmd::ShowTexture => self.open_texture(),
            Cmd::ResetLayout => {
                self.dock = DockSizes::default();
                dock::save(&self.dock);
            }
            Cmd::About => self.modal = Modal::About,
        }
    }

    fn menus(&self) -> Vec<Menu> {
        let tex = self.doc == Doc::Texture && self.tex_open;
        vec![
            Menu {
                title: "Dosya",
                items: vec![
                    Item::new("Kaydet", "Ctrl+S", Cmd::Save, self.anything_unsaved(), tips::SAVE),
                    Item::sep(),
                    Item::new("Oyun klasörünü aç", "", Cmd::OpenGameFolder, true, tips::GAME_FOLDER),
                    Item::new("Modeller klasörünü aç", "", Cmd::OpenModelsFolder, true, tips::MODEL_FOLDER),
                    Item::sep(),
                    Item::new("Çıkış", "Alt+F4", Cmd::Quit, true, tips::QUIT),
                ],
            },
            Menu {
                title: "Düzen",
                items: vec![
                    Item::new("Geri al", "Ctrl+Z", Cmd::Undo, self.can_undo(), tips::UNDO),
                    Item::new("Yinele", "Ctrl+Y", Cmd::Redo, self.can_redo(), tips::REDO),
                ],
            },
            Menu {
                title: "Görünüm",
                items: vec![
                    Item::check("Hiyerarşi", Cmd::TogglePanel(Panel::Left), self.dock.show_left, tips::VIEW_PANEL),
                    Item::check("Özellikler", Cmd::TogglePanel(Panel::Right), self.dock.show_right, tips::VIEW_PANEL),
                    Item::check("Varlıklar", Cmd::TogglePanel(Panel::Bottom), self.dock.show_bottom, tips::VIEW_PANEL),
                    Item::sep(),
                    Item::check("Sahne", Cmd::ShowScene, !tex, tips::SCENE_DOC),
                    Item::check("Doku Editörü", Cmd::ShowTexture, tex, tips::TEXTURE_DOC),
                    Item::sep(),
                    Item::new("Yerleşimi sıfırla", "", Cmd::ResetLayout, true, tips::RESET_LAYOUT),
                ],
            },
            Menu {
                title: "Araçlar",
                items: vec![
                    Item::new("Model içe aktar...", "", Cmd::ImportModel, !self.models.picking(), tips::MODEL_IMPORT),
                    Item::new("VS Code'da aç", "", Cmd::OpenVsCode, self.source_picker.is_none(), tips::VSCODE),
                    Item::new("Oyunu başlat", "", Cmd::LaunchGame, true, tips::LAUNCH),
                    Item::sep(),
                    Item::new("Modeller klasörünü aç", "", Cmd::OpenModelsFolder, true, tips::MODEL_FOLDER),
                ],
            },
            Menu { title: "Yardım", items: vec![Item::new("Hakkında", "", Cmd::About, true, tips::ABOUT)] },
        ]
    }

    fn tools(&self) -> Vec<toolbar::Tool> {
        vec![
            Some((Icon::Save, Cmd::Save, self.anything_unsaved(), tips::SAVE)),
            None,
            Some((Icon::Undo, Cmd::Undo, self.can_undo(), tips::UNDO)),
            Some((Icon::Redo, Cmd::Redo, self.can_redo(), tips::REDO)),
            None,
            Some((Icon::Import, Cmd::ImportModel, !self.models.picking(), tips::MODEL_IMPORT)),
            Some((Icon::Folder, Cmd::OpenGameFolder, true, tips::GAME_FOLDER)),
            None,
            Some((Icon::Code, Cmd::OpenVsCode, self.source_picker.is_none(), tips::VSCODE)),
            Some((Icon::Play, Cmd::LaunchGame, true, tips::LAUNCH)),
        ]
    }

    /// Kare basi klavye kisayollari (yazi kutusu odakta degilken)
    fn shortcut(&self) -> Option<Cmd> {
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if !ctrl {
            return None;
        }
        // Doku Editoru acikken kendi kisayollarini kullanir (Ctrl+S dahil);
        // burada oyun degerleri kaydedilir
        let tex = self.doc == Doc::Texture && self.tex_open;
        if is_key_pressed(KeyCode::S) {
            if tex {
                return None;
            }
            return Some(Cmd::Save);
        }
        if tex {
            return None;
        }
        if (is_key_pressed(KeyCode::Z) && shift) || is_key_pressed(KeyCode::Y) {
            Some(Cmd::Redo)
        } else if is_key_pressed(KeyCode::Z) {
            Some(Cmd::Undo)
        } else {
            None
        }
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
        let mut out = Out::default();
        self.poll_changes().await;
        self.poll_source_picker();
        self.models.poll_picker(&mut out);
        self.tuning.frame();
        if self.editor_stale && !self.editor.has_unsaved() {
            self.editor.open(&self.active_pack_folder());
            self.editor_stale = false;
        }
        self.sync_selection();

        // Gizli panelin yazi kutusu odakta kalmasin
        if !self.dock.show_right {
            self.props.search_focused = false;
        }
        if !self.dock.show_bottom || self.bottom != Bottom::Assets {
            self.asset_view.filter_focused = false;
        }
        // Yazi: acik pencere > sayi kutusu > arama kutulari > Doku Editoru
        let text_focus = self.tuning.editing.is_some() || self.props.search_focused || self.asset_view.filter_focused;
        if self.models.modal_open() {
            self.models.handle_typing(&input.typed, input.dt);
        } else if self.tuning.editing.is_some() {
            self.tuning.handle_typing(&input.typed, input.dt);
        } else if self.props.search_focused {
            self.props.handle_typing(&input.typed, input.dt);
        } else if self.asset_view.filter_focused {
            self.asset_view.handle_typing(&input.typed, input.dt);
        } else if self.doc == Doc::Texture && self.tex_open {
            self.editor.handle_typing(&input.typed, input.dt);
        }
        let engine_modal = self.modal != Modal::None || self.models.modal_open() || self.changes_tab.confirm_clear;
        self.editor.set_keys_enabled(!text_focus && !engine_modal);
        let mut cmd = None;
        if !text_focus && !engine_modal && !self.editor.modal_open() {
            cmd = self.shortcut();
        }

        // Yerlesim ve ayiricilar
        let (sw, sh) = (screen_width(), screen_height());
        let mut g = dock::compute(&self.dock, sw, sh);
        let menu_open = self.menubar.open.is_some();
        let blocked_all = engine_modal || self.editor.modal_open();
        if let Some(s) = self.dragging {
            if is_mouse_button_down(MouseButton::Left) {
                dock::drag(&mut self.dock, s, input.mouse, sw, sh);
                g = dock::compute(&self.dock, sw, sh);
            } else {
                self.dragging = None;
                dock::save(&self.dock);
            }
        } else if !blocked_all && !menu_open && input.clicked {
            self.dragging = g.splitter_at(input.mouse);
        }
        let hover_split = if blocked_all || menu_open { None } else { self.dragging.or_else(|| g.splitter_at(input.mouse)) };
        self.set_cursor(hover_split);

        let blocked = input.blocked();
        let panels_blocked = blocked_all || menu_open || self.dragging.is_some() || hover_split.is_some();
        let inp: &Input = if panels_blocked { &blocked } else { &input };

        clear_background(flat::DOCK_BG);
        // Ust: menu cubugu (liste en son), simge cubugu
        let menus = self.menus();
        let right = format!("NewDawn Engine  {}", theme::game_version());
        let chrome_inp: &Input = if blocked_all { &blocked } else { &input };
        self.menubar.draw_bar(g.menu, &menus, &right, chrome_inp);
        let tools = self.tools();
        let tool_inp: &Input = if blocked_all || menu_open { &blocked } else { &input };
        if let Some(c) = toolbar::draw(g.toolbar, &tools, tool_inp, &mut out) {
            cmd = Some(c);
        }

        // Varliklar (alt panel ve durum cubugu icin)
        let all_assets = assets::build(&self.models, &self.editor);
        self.thumbs.ensure(&assets::thumb_list(&all_assets), self.pack_gen, &self.textures.blocks);
        let shown = assets::filtered(&all_assets, &self.asset_view.filter);

        // Sol: Hiyerarsi
        if self.dock.show_left && g.left.w > 4.0 {
            let body = kit::panel(g.left, "Hiyerarşi");
            if panel_close(g.left, inp, &mut out) {
                cmd = Some(Cmd::TogglePanel(Panel::Left));
            }
            let names: Vec<String> = self.models.rows.iter().map(|r| r.name.clone()).collect();
            let rows = hierarchy::flatten(&names, self.hierarchy.expanded);
            let dirty = (self.editor.has_unsaved(), self.tuning.dirty());
            match self.hierarchy.draw(body, &rows, &self.sel, dirty, inp, &mut out) {
                Some(hierarchy::Event::Select(s)) => {
                    // Agacta gezinmek ilgili belgeyi one getirir
                    let nav = matches!(s, Sel::Creature(_) | Sel::Pack(_));
                    self.select(s, nav);
                }
                Some(hierarchy::Event::Open(s)) => self.select(s, true),
                None => {}
            }
        }

        // Sag: Ozellikler
        if self.dock.show_right && g.right.w > 4.0 {
            let body = kit::panel(g.right, "Özellikler");
            if panel_close(g.right, inp, &mut out) {
                cmd = Some(Cmd::TogglePanel(Panel::Right));
            }
            let active = self.active_pack_folder();
            let ctx = properties::Ctx {
                sel: &self.sel,
                editor: &self.editor,
                models: &self.models,
                tuning: &mut self.tuning,
                tracker: &self.tracker,
                active_pack: &active,
            };
            if let Some(a) = self.props.draw(body, ctx, inp, &mut out) {
                self.prop_action(a, &mut out);
            }
        }

        // Alt: Varliklar / Degisiklikler / Cikti
        if self.dock.show_bottom && g.bottom.h > 4.0 {
            let title = BOTTOM_TABS.iter().find(|t| t.0 == self.bottom).map_or("", |t| t.1);
            let body = kit::panel(g.bottom, title);
            if panel_close(g.bottom, inp, &mut out) {
                cmd = Some(Cmd::TogglePanel(Panel::Bottom));
            }
            let tabs_h = 22.0;
            let content = Rect::new(body.x, body.y, body.w, (body.h - tabs_h).max(0.0));
            let strip = Rect::new(body.x, body.y + body.h - tabs_h, body.w, tabs_h);
            let labels: Vec<&str> = BOTTOM_TABS.iter().map(|t| t.1).collect();
            let active = BOTTOM_TABS.iter().position(|t| t.0 == self.bottom).unwrap_or(0);
            if let Some(i) = kit::bottom_tabs(strip, &labels, active, inp) {
                self.bottom = BOTTOM_TABS[i].0;
            }
            match self.bottom {
                Bottom::Assets => {
                    let picking = self.models.picking();
                    let ev = self.asset_view.draw(content, &shown, &self.sel, &self.editor, &self.thumbs, picking, inp, &mut out);
                    match ev {
                        Some(assets::Event::Select(s)) => self.select(s, false),
                        Some(assets::Event::Open(s)) => self.select(s, true),
                        Some(assets::Event::Import) => cmd = Some(Cmd::ImportModel),
                        None => {}
                    }
                }
                Bottom::Changes => self.changes_tab.draw(content, inp, &mut out, &self.tracker),
                Bottom::Output => {
                    if self.output.draw(content, &self.log, inp, &mut out) {
                        self.log.clear();
                    }
                }
            }
        }

        // Durum cubugu
        let (msg, err) = match &self.status {
            Some((t, until, e)) if *until > get_time() => (t.clone(), *e),
            _ => ("Hazır".to_string(), false),
        };
        let selected = usize::from(shown.iter().any(|a| a.sel == self.sel));
        let middle = statusbar::count_text(shown.len(), selected);
        statusbar::draw(g.status, &msg, err, &middle, &format!("Paket: {}", self.active_pack_name()));

        // Orta: belgeler (en son: Doku Editoru'nun kendi penceresi ustte kalsin)
        self.draw_documents(g.center, inp, &input, &mut out).await;

        // Ayiricilar (surukleniyorsa / fare ustundeyse vurgulu)
        for (s, r) in [(Splitter::Left, g.split_left), (Splitter::Right, g.split_right), (Splitter::Bottom, g.split_bottom)] {
            if let Some(r) = r.filter(|_| hover_split == Some(s)) {
                draw_rectangle(r.x, r.y, r.w, r.h, flat::SECTION_HOVER);
            }
        }

        // Pencereler
        self.models.draw_modal(&input, &mut out);
        self.changes_tab.draw_confirm(&input, &mut out, &mut self.tracker);
        match self.modal {
            Modal::QuitTuning => self.draw_quit_modal(&input),
            Modal::About => self.draw_about(&input, &mut out),
            Modal::None => {}
        }
        // Acilir menu her seyin ustunde
        if let Some(c) = self.menubar.draw_dropdown(g.menu, &menus, chrome_inp, &mut out) {
            cmd = Some(c);
        }
        if let Some(c) = cmd {
            self.run_cmd(c, &mut out).await;
        }
        let tip = self.apply(out);
        if let Some(t) = tip.filter(|_| self.dragging.is_none()) {
            crate::ui::tooltip(&t, input.mouse);
        }
    }

    /// Belge sekmeleri ve acik belge
    async fn draw_documents(&mut self, r: Rect, inp: &Input, real: &Input, out: &mut Out) {
        if r.w < 8.0 || r.h < DOC_TABS_H + 8.0 {
            return;
        }
        let strip = Rect::new(r.x, r.y, r.w, DOC_TABS_H);
        draw_rectangle(strip.x, strip.y, strip.w, strip.h, flat::DOCK_BG);
        draw_rectangle(strip.x, strip.y + strip.h - 2.0, strip.w, 2.0, flat::DOCK_SELECT);
        let mut x = strip.x;
        let star = if self.editor.has_unsaved() { "*" } else { "" };
        let tex_label = format!("Doku Editörü{star}");
        let mut tabs: Vec<(Doc, String, &str)> = vec![(Doc::Scene, "Sahne".to_string(), tips::SCENE_DOC)];
        if self.tex_open {
            tabs.push((Doc::Texture, tex_label, tips::TEXTURE_DOC));
        }
        let mut close = false;
        for (doc, label, tip) in &tabs {
            let closable = *doc == Doc::Texture;
            let w = theme::text_width(label, kit::FS_SMALL) + if closable { 40.0 } else { 22.0 };
            let tr = Rect::new(x, strip.y + 2.0, w, strip.h - 4.0);
            let active = self.doc == *doc;
            let over = inp.over(tr);
            let bg = if active {
                flat::DOCK_SELECT
            } else if over {
                Color::new(0.30, 0.30, 0.32, 1.0)
            } else {
                flat::DOCK_TITLE
            };
            draw_rectangle(tr.x, tr.y, tr.w, tr.h, bg);
            kit::text_mid(label, tr.x + 10.0, tr.y + tr.h / 2.0, kit::FS_SMALL, if active { flat::TEXT_BRIGHT } else { flat::TEXT });
            let cr = Rect::new(tr.x + tr.w - 20.0, tr.y + 2.0, 16.0, tr.h - 4.0);
            if closable && kit::tool_button(Icon::Close, cr, inp, out, true, false, tips::CLOSE_DOC) {
                close = true;
            } else if over && inp.clicked {
                self.doc = *doc;
            }
            out.tip_if(inp.mouse, Rect::new(tr.x, tr.y, tr.w - 22.0, tr.h), tip);
            x += w + 2.0;
        }
        if close {
            self.tex_open = false;
            self.doc = Doc::Scene;
        }
        let body = Rect::new(r.x, r.y + DOC_TABS_H, r.w, r.h - DOC_TABS_H);
        match self.doc {
            Doc::Scene => {
                let subject = scene_subject(&self.sel, &self.models, &self.editor);
                self.viewport.draw(body, subject, inp, out, &self.textures.blocks);
            }
            Doc::Texture => {
                // Editorun kendi penceresi acikken fareyi gercek girdiden alir
                let ein = if self.editor.modal_open() { real } else { inp };
                self.editor.set_area(Some(body));
                let was_dirty = self.editor.has_unsaved();
                let active = self.active_pack_folder();
                let action = self.editor.draw(&active, ein.mouse, ein.clicked, ein.dt);
                self.apply_editor_action(action, was_dirty).await;
            }
        }
    }

    fn prop_action(&mut self, a: properties::Action, out: &mut Out) {
        match a {
            properties::Action::RenameModel(n) => self.models.start_rename(&n),
            properties::Action::DeleteModel(n) => self.models.start_delete(&n),
            properties::Action::ImportModel => self.models.start_import(),
            properties::Action::OpenModelsFolder => {
                if !os::open_in_explorer(&crate::mobs::models::user_model_dir()) {
                    out.err("Klasör açılamadı");
                }
            }
            properties::Action::OpenTexture(m, i) => {
                self.editor.engine_select(m, i);
                self.open_texture();
            }
        }
    }

    fn set_cursor(&mut self, s: Option<Splitter>) {
        if self.cursor == s {
            return;
        }
        self.cursor = s;
        use macroquad::miniquad::CursorIcon;
        let icon = match s {
            Some(Splitter::Bottom) => CursorIcon::NSResize,
            Some(_) => CursorIcon::EWResize,
            None => CursorIcon::Default,
        };
        macroquad::miniquad::window::set_mouse_cursor(icon);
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
                    self.sel = Sel::Tuning;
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
                self.say("Doku kaydedildi", false);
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
        let body = kit::dialog("Kaydedilmemiş oyun değerleri var", 460.0, 100.0);
        let b = kit::dialog_buttons(body, &["Kaydet", "Kaydetme", "Vazgeç"]);
        let mut out = Out::default();
        if kit::button("Kaydet", b[0], input, &mut out, Style::Primary, true, "") {
            let ok = self.tuning.save(&mut out);
            self.modal = Modal::None;
            if ok {
                self.running = false;
            }
        } else if kit::button("Kaydetme", b[1], input, &mut out, Style::Danger, true, "") {
            self.tuning.discard();
            self.modal = Modal::None;
            self.running = false;
        } else if kit::button("Vazgeç", b[2], input, &mut out, Style::Normal, true, "") || is_key_pressed(KeyCode::Escape) {
            self.modal = Modal::None;
        }
        self.apply(out);
    }

    fn draw_about(&mut self, input: &Input, out: &mut Out) {
        let body = kit::dialog("Hakkında", 460.0, 160.0);
        let x = body.x + 14.0;
        kit::text_mid("NewDawn Engine", x, body.y + 18.0, kit::FS, flat::TEXT_BRIGHT);
        kit::text_mid("NewDawn Engine", x + 1.0, body.y + 18.0, kit::FS, flat::TEXT_BRIGHT);
        let version = theme::game_version();
        kit::text_fit(&format!("Sürüm: {version}"), x, body.y + 42.0, body.w - 28.0, kit::FS_SMALL, flat::TEXT);
        let dir = crate::paths::game_dir().to_string_lossy().to_string();
        kit::text_fit(&format!("Oyun klasörü: {dir}"), x, body.y + 62.0, body.w - 28.0, kit::FS_SMALL, flat::TEXT);
        let b = kit::dialog_buttons(body, &["Tamam"]);
        let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Escape);
        if kit::button("Tamam", b[0], input, out, Style::Primary, true, "") || enter {
            self.modal = Modal::None;
        }
    }
}

/// Sahne'de ne gorunur: secili canli ya da blok, yoksa butun sahne
fn scene_subject<'a>(sel: &Sel, models: &'a models::ModelStore, editor: &crate::editor::TexEditor) -> viewport::Subject<'a> {
    let block = |i: Option<usize>| {
        i.and_then(|i| editor.entry_info(Mode::Blocks, i))
            .and_then(|e| e.block_id.map(|id| viewport::Subject::Block(id, e.name)))
            .unwrap_or(viewport::Subject::Scene)
    };
    match sel {
        Sel::Creature(n) => models.row(n).map_or(viewport::Subject::Scene, viewport::Subject::Model),
        Sel::Entry(Mode::Blocks, i) => block(Some(*i)),
        Sel::Pack(Mode::Blocks) => block(editor.current_entry(Mode::Blocks)),
        _ => viewport::Subject::Scene,
    }
}

/// Panel baslik seridindeki gizle dugmesi
fn panel_close(r: Rect, input: &Input, out: &mut Out) -> bool {
    let cr = Rect::new(r.x + r.w - 20.0, r.y + 3.0, 16.0, dock::TITLE_H - 6.0);
    kit::tool_button(Icon::Close, cr, input, out, true, false, tips::CLOSE_PANEL)
}

#[cfg(test)]
mod tests {
    #[test]
    fn engine_tooltips_and_labels_are_renderable() {
        for tip in super::tips::all() {
            assert!(!tip.trim().is_empty());
            assert!(crate::theme::renderable(tip), "fontta olmayan harf: {tip}");
        }
        for (_, label) in super::BOTTOM_TABS {
            assert!(crate::theme::renderable(label), "{label}");
        }
        for c in super::changes::Category::ALL {
            assert!(crate::theme::renderable(c.label()));
        }
        let words = [
            "Hiyerarşi", "Özellikler", "Sahne", "Doku Editörü", "Özellik ara", "Filtre...", "Varlık ekle", "Hazır", "Dosya", "Düzen",
            "Görünüm", "Araçlar", "Yardım", "Kaydet", "Geri al", "Yinele", "Oyun klasörünü aç", "Modeller klasörünü aç", "Çıkış",
            "Yerleşimi sıfırla", "Model içe aktar...", "VS Code'da aç", "Oyunu başlat", "Hakkında", "Kaydedilmemiş oyun değerleri var",
            "Kaydetme", "Vazgeç", "Tamam", "Okunamadı", "Ön", "1 blok", "Yüklü", "Gömülü (exe içinde)", "Yarı genişlik",
            "Doku Editöründe aç", "Arayüz parçaları", "Kendi dosyası", "Yönlü", "Yüz boyu", "Son değişiklik", "Değişiklik yok",
            "Liste temizlensin mi?", "Temizle", "Tümü", "Sürüm: ", "Oyun klasörü: ", "NewDawn Engine açıldı", "Oyun başlatılıyor",
            "Oyun değerleri kaydedildi", "Doku kaydedildi", "Oyunun exe dosyası bulunamadı", "Genişlik (X)", "Yükseklik (Y)",
            "Derinlik (Z)", "Çarpışma", "İşlemler", "Kaynak Paketi", "Canlılar", "Oyun Değerleri", "Değişiklikler", "Varlıklar", "Çıktı",
        ];
        for w in words {
            assert!(crate::theme::renderable(w), "{w}");
        }
    }
}
