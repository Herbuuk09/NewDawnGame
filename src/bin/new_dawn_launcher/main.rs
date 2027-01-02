//! New Dawn Launcher
//!
//! Klasor duzeni (launcher'in bulundugu klasor = oyun dizini):
//!   NewDawnLauncher.exe
//!   launcher.txt                 launcher ayarlari ve hesaplar
//!   versions/<surum>/NewDawn.exe oyunun surumleri
//!   ayarlar.txt, saves/, ResourcePack/, screenshots/  (tum surumler ortak kullanir)
//!
//! Oyun su argumanlarla baslatilir:
//!   --gamedir <klasor> --username <isim> --width <w> --height <h> [--fullscreen] --ram <MB>
//!
//! Gorsel kontrol icin: `--ekran cikti.png [--sayfa hesaplar|ayarlar|surumler|indir|sil]`
//! ekranin resmini yazar ve cikar.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod files;
mod icons;
mod slides;
mod sys;
#[path = "../../theme.rs"]
mod theme;
// Oyunla ortak yazi kutusu (imlec, secim, pano, sag tik menusu)
#[path = "../../ui/text_input.rs"]
mod text_input;
mod ui;
mod update;

use files::{delete_version, is_name_char, root_dir, scan_versions, Config, Version};
use macroquad::prelude::*;
use slides::Slides;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use text_input::{TextInput, TextStyle};
use theme::{version_label, Style};
use ui::{Layout, Ui};

/// Launcher'in kendi surumu (oyun surumunden ayri). Launcher degisince
/// yukseltilir; Release'e NewDawnLauncher-v<surum>.exe olarak yuklenir.
const LAUNCHER_VERSION: &str = "0.5.2";

const MIN_RAM_MB: u32 = 512;
const RAM_STEP_MB: u32 = 256;
const RESOLUTIONS: [(u32, u32); 12] = [
    (854, 480),
    (1024, 576),
    (1024, 768),
    (1280, 720),
    (1280, 1024),
    (1366, 768),
    (1440, 900),
    (1600, 900),
    (1680, 1050),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];

/// Listelerde ayni anda gorunen satir (fazlasi fare tekerlegiyle kayar)
const ACCOUNT_ROWS: usize = 5;
const VERSION_ROWS: usize = 8;
const DOWNLOAD_ROWS: usize = 8;

fn window_conf() -> Conf {
    // Kucuk ekranda (orn. 1366 x 768) da butunuyle gorunsun
    let fit = sys::monitor_size().map_or(1.0, |(w, h)| (w as f32 * 0.94 / 1280.0).min(h as f32 * 0.88 / 720.0).min(1.0));
    Conf {
        window_title: "New Dawn Launcher".to_owned(),
        icon: Some(theme::window_icon()),
        window_width: (1280.0 * fit) as i32,
        window_height: (720.0 * fit) as i32,
        window_resizable: true,
        high_dpi: false,
        ..Default::default()
    }
}

/// Cercevenin ustunde acilan pencere
#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Accounts,
    Settings,
    /// GitHub'daki surumler: istenen surum secilip indirilir
    Download,
}

/// Silme onayi bekleyen (listedeki sirasi)
#[derive(Clone, Copy)]
enum Removal {
    Version(usize),
    Account(usize),
}

struct Launcher {
    root: PathBuf,
    config: Config,
    versions: Vec<Version>,
    selected: usize,
    total_ram: u32,
    max_ram: u32,
    resolutions: Vec<(u32, u32)>,
    slides: Slides,
    panel: Option<Panel>,
    versions_open: bool,
    removal: Option<Removal>,
    /// Hesaplar, surumler ve indirme listesinin kaydirmasi
    scrolls: [usize; 3],
    name_input: TextInput,
    name_focused: bool,
    name_error: Option<String>,
    dragging_ram: bool,
    /// (metin, hata mi, zaman)
    message: Option<(String, bool, f64)>,
    launched_at: Option<f64>,
    remote: Arc<Mutex<update::Remote>>,
    update_state: update::Shared,
    /// `update_state`in bu karedeki hali
    update: update::State,
}

impl Launcher {
    fn new(root: PathBuf) -> Launcher {
        let versions = scan_versions(&root);
        let mut config = Config::load(&root);
        let total_ram = sys::total_ram_mb().unwrap_or(8192);
        let max_ram = (total_ram.saturating_sub(1024) / RAM_STEP_MB * RAM_STEP_MB).max(MIN_RAM_MB);
        config.ram_mb = config.ram_mb.clamp(MIN_RAM_MB, max_ram);
        let monitor = sys::monitor_size();
        let fits = |&(w, h): &(u32, u32)| monitor.is_none_or(|(mw, mh)| w <= mw && h <= mh);
        let mut resolutions: Vec<(u32, u32)> = RESOLUTIONS.iter().copied().filter(fits).chain(monitor).chain([config.resolution]).collect();
        resolutions.sort();
        resolutions.dedup();
        let selected = versions.iter().position(|v| v.id == config.version).unwrap_or(0);
        // Ilk acilista once bir hesap acilir
        let first_time = config.accounts.is_empty();
        let launcher = Launcher {
            slides: Slides::new(),
            panel: first_time.then_some(Panel::Accounts),
            name_input: TextInput::new(16).with_filter(|c| is_name_char(c).then_some(c)),
            name_focused: first_time,
            remote: Arc::new(Mutex::new(update::Remote::Loading)),
            update_state: Arc::new(Mutex::new(update::State::Checking)),
            update: update::State::Checking,
            versions_open: false,
            removal: None,
            scrolls: [0; 3],
            name_error: None,
            dragging_ram: false,
            message: None,
            launched_at: None,
            root,
            config,
            versions,
            selected,
            total_ram,
            max_ram,
            resolutions,
        };
        launcher.check_updates();
        launcher
    }

    fn check_updates(&self) {
        update::check(&self.root, self.versions.iter().map(|v| v.id.clone()).collect(), self.update_state.clone());
    }

    fn say(&mut self, text: impl Into<String>, error: bool) {
        self.message = Some((text.into(), error, get_time()));
    }

    fn downloading(&self) -> bool {
        matches!(self.update, update::State::Downloading { .. })
    }

    /// Secili surumu listeyi yeniden okuyarak korur
    fn rescan(&mut self, want: Option<String>) {
        self.versions = scan_versions(&self.root);
        self.selected = want.and_then(|id| self.versions.iter().position(|v| v.id == id)).unwrap_or(0);
    }

    fn current_id(&self) -> Option<String> {
        self.versions.get(self.selected).map(|v| v.id.clone())
    }

    fn open(&mut self, panel: Option<Panel>) {
        self.config.save(&self.root);
        self.panel = panel;
        self.name_error = None;
        self.name_focused = panel == Some(Panel::Accounts);
        self.name_input.clear();
        if panel == Some(Panel::Download) {
            self.scrolls[2] = 0;
            update::load_list(self.remote.clone());
        }
    }

    /// Indirme bittiyse listeyi yeniler. Launcher'in kendisi degistiyse
    /// yenisini acar ve true doner: bu surec kapanmali.
    fn take_update(&mut self) -> bool {
        self.update = self.update_state.lock().unwrap().clone();
        let update::State::Installed { id, game, restart } = self.update.clone() else {
            return false;
        };
        if game {
            self.rescan(Some(id.clone()));
            self.config.version = id.clone();
        }
        self.config.save(&self.root);
        if restart {
            // Yeni launcher ayni yolda durur
            let opened = std::env::current_exe().and_then(|exe| Command::new(exe).current_dir(&self.root).spawn());
            if opened.is_ok() {
                return true;
            }
            self.say("Launcher güncellendi, yeniden açın", false);
        } else {
            self.say(format!("New Dawn {} yüklendi ve seçildi!", version_label(&id)), false);
        }
        // Eski bir surum indirildiyse en son surum hala eksik olabilir: tekrar bak
        self.check_updates();
        self.update = update::State::Checking;
        false
    }

    /// Kutudaki adla kaydolur; olmazsa nedeni kutunun altinda yazar
    fn sign_up(&mut self) -> bool {
        match self.config.sign_up(self.name_input.text()) {
            Ok(()) => {
                self.say(format!("Hoş geldin {}!", self.config.username), false);
                self.open(None);
                true
            }
            Err(e) => {
                self.name_error = Some(e);
                false
            }
        }
    }

    fn play(&mut self) {
        let nameless = self.config.username.is_empty();
        if self.panel == Some(Panel::Accounts) && (nameless || !self.name_input.is_empty()) {
            // Adini yazip Kaydol yerine Oyna'ya basan da kaydolur
            if !self.sign_up() {
                return;
            }
        } else if nameless {
            self.open(Some(Panel::Accounts));
            return;
        }
        if let Err(e) = files::validate_username(&self.config.username) {
            self.open(Some(Panel::Accounts));
            self.name_error = Some(e);
            return;
        }
        let Some(v) = self.versions.get(self.selected) else {
            return;
        };
        self.config.version = v.id.clone();
        self.config.save(&self.root);
        let c = &self.config;
        let mut cmd = Command::new(&v.exe);
        cmd.current_dir(&self.root).arg("--gamedir").arg(&self.root).args(["--username", &c.username]);
        cmd.args(["--width", &c.resolution.0.to_string(), "--height", &c.resolution.1.to_string(), "--ram", &c.ram_mb.to_string()]);
        if c.fullscreen {
            cmd.arg("--fullscreen");
        }
        let label = version_label(&v.id);
        match cmd.spawn() {
            Ok(_) => {
                self.say(format!("New Dawn {label} başlatılıyor..."), false);
                self.launched_at = Some(get_time());
            }
            Err(e) => self.say(format!("Oyun başlatılamadı: {e}"), true),
        }
    }

    fn remove(&mut self, what: Removal) {
        match what {
            Removal::Account(i) => {
                self.config.remove_account(i);
                self.config.save(&self.root);
            }
            Removal::Version(i) => {
                let Some(v) = self.versions.get(i) else {
                    return;
                };
                let label = version_label(&v.id);
                match delete_version(v) {
                    Ok(kept) => {
                        let note = if kept { " (klasördeki dosyalar korundu)" } else { "" };
                        self.say(format!("New Dawn {label} silindi{note}"), false);
                        self.rescan(self.current_id());
                        self.config.version = self.current_id().unwrap_or_default();
                        self.config.save(&self.root);
                        // Silinen surum GitHub'daki son surumse tekrar "Indir" cikar
                        if !self.downloading() {
                            self.check_updates();
                        }
                    }
                    Err(e) => self.say(e, true),
                }
            }
        }
    }

    /// Butun ekran. Ustteki katman acikken alttakiler tiklanmaz.
    fn draw(&mut self) {
        let mouse: Vec2 = mouse_position().into();
        let (w, h) = (screen_width(), screen_height());
        let l = ui::layout(w, h);
        let all = Ui { k: l.k, mouse, clicked: is_mouse_button_pressed(MouseButton::Left) && !text_input::blocks_mouse(mouse) };
        let (modal, list) = (self.removal.is_some(), self.versions_open);
        let base = all.only_if(!modal && !list);
        // Sag tik menusu acikken ESC yalnizca onu kapatir
        let escape = is_key_pressed(KeyCode::Escape) && !text_input::menu_open();

        theme::draw_backdrop(get_time() as f32);
        self.draw_frame(&l, base);
        self.draw_sidebar(&l, base);
        self.draw_bottom(&l, base);
        match self.panel {
            Some(Panel::Accounts) => self.draw_accounts(&l, base),
            Some(Panel::Settings) => self.draw_settings(&l, base),
            Some(Panel::Download) => self.draw_download(&l, base),
            None => {}
        }
        if self.panel != Some(Panel::Accounts) {
            // Yazilanlar bir sonraki acilan kutuya birikmesin
            while get_char_pressed().is_some() {}
        }
        if list {
            self.draw_versions(&l, all.only_if(!modal));
        }
        if modal {
            self.draw_removal(all);
        } else if escape {
            if self.versions_open {
                self.versions_open = false;
            } else if self.panel.is_some() {
                self.open(None);
            }
        }
        // Yazi kutusunun sag tik menusu her seyin ustunde
        text_input::draw_overlay();
    }

    /// Gorseller ve launcher surumu
    fn draw_frame(&mut self, l: &Layout, ui: Ui) {
        let (f, k) = (l.frame, l.k);
        let b = (4.0 * k).round();
        draw_rectangle(f.x - b, f.y - b, f.w + b * 2.0, f.h + b * 2.0, theme::MAROON);
        let free = self.panel.is_none();
        self.slides.draw(f, k, free.then_some(ui.mouse), ui.clicked);
        if !free {
            draw_rectangle(f.x, f.y, f.w, f.h, Color::new(0.05, 0.03, 0.06, 0.55));
        }
        let version = format!("Launcher v{}", LAUNCHER_VERSION.strip_suffix(".0").unwrap_or(LAUNCHER_VERSION));
        ui.right_text(&version, f.x + f.w - 12.0 * k, f.y + 24.0 * k, 16.0, Color::new(1.0, 1.0, 1.0, 0.85));
    }

    fn draw_sidebar(&mut self, l: &Layout, ui: Ui) {
        let (s, k) = (l.side, l.k);
        draw_rectangle(s.x, s.y, s.w, s.h, Color::new(0.10, 0.06, 0.08, 0.88));
        draw_rectangle(s.x + s.w - 4.0 * k, s.y, 4.0 * k, s.h, theme::MAROON);
        let (x, w, h, mid) = (s.x + 12.0 * k, s.w - 28.0 * k, 52.0 * k, s.x + (s.w - 4.0 * k) / 2.0);
        let button = |icon, label, y, panel| {
            let style = if self.panel == Some(panel) { Style::Hero } else { Style::Normal };
            ui.icon_button(icon, label, Rect::new(x, y, w, h), style)
        };
        let accounts = button(icons::PERSON, "Hesaplar", 12.0 * k, Panel::Accounts);
        let settings = button(icons::GEAR, "Ayarlar", s.h - h - 14.0 * k, Panel::Settings);
        if !self.config.username.is_empty() {
            ui.centered(&self.config.username, mid, 88.0 * k, 20.0, theme::GOLD);
        }
        let logo = 196.0 * k;
        let top = s.h * 0.5 - logo * 0.62;
        theme::draw_logo_image(mid, top, logo);
        let px = (3.0 * k).round().max(1.0);
        theme::draw_logo("NEW DAWN", mid, top + logo + 14.0 * k, px);
        for (clicked, panel) in [(accounts, Panel::Accounts), (settings, Panel::Settings)] {
            if clicked {
                self.open((self.panel != Some(panel)).then_some(panel));
            }
        }
    }

    /// Oyna, surum dugmesi, durum yazisi ve guncelleme
    fn draw_bottom(&mut self, l: &Layout, ui: Ui) {
        let (k, r) = (l.k, l.play);
        let (center, radius) = l.knob;
        let on_knob = ui.mouse.distance(center) <= radius;
        let ready = !self.versions.is_empty() && self.launched_at.is_none() && !self.downloading();
        let body = ui.only_if(!on_knob);
        let pressed = body.button("", r, Style::Primary, ready);
        let mid = r.x + (center.x - radius - r.x) / 2.0;
        let tone = if ready { WHITE } else { Color::new(0.80, 0.76, 0.72, 1.0) };
        ui.centered("OYNA", mid, r.y + 37.0 * k, 38.0, tone);
        let id = self.current_id().map_or("Yüklü sürüm yok".to_string(), |id| version_label(&id));
        theme::centered_text(&id, mid, r.y + 54.0 * k, 17.0 * k, theme::MAROON);

        draw_circle(center.x, center.y, radius + 3.0 * k, theme::MAROON);
        draw_circle(center.x, center.y, radius, if on_knob || self.versions_open { theme::ORANGE_HOVER } else { theme::ORANGE_DARK });
        draw_circle_lines(center.x, center.y, radius - 3.0 * k, 2.0 * k, theme::CREAM);
        icons::draw(if self.versions_open { icons::DOWN } else { icons::UP }, center, 19.0 * k, WHITE);
        if on_knob {
            ui::tooltip(&ui, "Sürüm seç");
        }
        if on_knob && ui.clicked {
            self.rescan(self.current_id());
            self.scrolls[1] = 0;
            self.versions_open = true;
        } else if ready && (pressed || self.panel.is_none() && !self.versions_open && self.removal.is_none() && is_key_pressed(KeyCode::Enter)) {
            self.play();
        }
        self.draw_status(l, &ui);
        self.draw_update(l, &ui);
    }

    /// Oyna'nin solunda: son mesaj, yoksa guncelleme denetiminin durumu
    fn draw_status(&self, l: &Layout, ui: &Ui) {
        let (text, color, size) = match (&self.message, &self.update) {
            (Some((text, error, at)), _) if get_time() - at < if *error { 8.0 } else { 4.0 } => (text.as_str(), if *error { ui::BAD } else { ui::GOOD }, 19.0),
            (_, update::State::Checking) => ("Güncellemeler denetleniyor...", ui::FAINT, 16.0),
            (_, update::State::UpToDate) => ("Oyun güncel", ui::GOOD, 16.0),
            (_, update::State::Failed(e)) => (e.as_str(), ui::BAD, 16.0),
            _ => return,
        };
        let lines = ui::wrap(text, l.left.w, |s| ui.width(s, size));
        let step = (size + 4.0) * l.k;
        let y = l.left.y + (l.left.h - step * lines.len() as f32) / 2.0 + step * 0.75;
        for (i, line) in lines.iter().enumerate() {
            ui.text(line, l.left.x, y + i as f32 * step, size, color);
        }
    }

    /// Oyna'nin saginda: yeni surum varsa indirme dugmesi, inerken cubugu
    fn draw_update(&self, l: &Layout, ui: &Ui) {
        let h = 50.0 * l.k;
        let r = Rect::new(l.right.x, l.right.y + (l.right.h - h) / 2.0, l.right.w, h);
        match &self.update {
            update::State::Available { id, game, launcher } => {
                let label = if game.is_some() { format!("{} çıktı - İNDİR", version_label(id)) } else { "Yeni launcher - İNDİR".to_string() };
                if ui.button(&label, r, Style::Hero, self.launched_at.is_none()) {
                    update::download(&self.root, id.clone(), game.clone(), launcher.clone(), self.update_state.clone());
                }
            }
            update::State::Downloading { label, part, size, .. } => {
                let done = percent(part, *size);
                ui.field(r, false);
                let b = 4.0;
                draw_rectangle(r.x + b, r.y + b, (r.w - b * 2.0) * done as f32 / 100.0, r.h - b * 2.0, ui::FILL);
                let text = if label.is_empty() { "İndirme başlıyor...".to_string() } else { format!("{label}  %{done}") };
                let text = theme::fit_text(&text, r.w - 16.0 * l.k, 18.0 * l.k);
                ui.centered(&text, r.x + r.w / 2.0, r.y + 31.0 * l.k, 18.0, WHITE);
            }
            update::State::Failed(_) if ui.button("Tekrar Dene", r, Style::Normal, true) => self.check_updates(),
            _ => {}
        }
    }

    /// Oyna'nin ustune acilan surum listesi
    fn draw_versions(&mut self, l: &Layout, ui: Ui) {
        let (k, row) = (l.k, 40.0 * l.k);
        let count = self.versions.len();
        let shown = count.clamp(1, VERSION_ROWS);
        let (w, h) = (400.0 * k, row * (shown + 1) as f32 + 12.0 * k);
        let area = Rect::new(l.play.x + l.play.w - w, l.play.y - h - 8.0 * k, w, h);
        theme::draw_panel(area.x, area.y, area.w, area.h);
        let list = Rect::new(area.x + 6.0 * k, area.y + 6.0 * k, w - 12.0 * k, row * shown as f32);
        ui.scroll(list, &mut self.scrolls[1], shown, count);
        let first = self.scrolls[1];
        let mut picked = None;
        for (at, (i, v)) in self.versions.iter().enumerate().skip(first).take(shown).enumerate() {
            let r = Rect::new(list.x, list.y + at as f32 * row, list.w, row);
            let delete = Rect::new(r.x + r.w - 62.0 * k, r.y + 5.0 * k, 54.0 * k, row - 10.0 * k);
            let on_delete = ui.hover(delete);
            ui.row(r, i == self.selected, ui.hover(r) && !on_delete);
            ui.text(&format!("New Dawn {}", version_label(&v.id)), r.x + 12.0 * k, r.y + 27.0 * k, 20.0, WHITE);
            if ui.hover(r) && ui.button("Sil", delete, Style::Danger, !self.downloading()) {
                self.removal = Some(Removal::Version(i));
            } else if ui.hit(r) && !on_delete {
                picked = Some(i);
            }
        }
        ui.scrollbar(list, first, shown, count);
        if count == 0 {
            ui.text("Yüklü sürüm yok", list.x + 12.0 * k, list.y + 27.0 * k, 20.0, GRAY);
        }
        let more = Rect::new(list.x, list.y + list.h, list.w, row);
        draw_line(more.x, more.y, more.x + more.w, more.y, 1.0, Color::new(1.0, 1.0, 1.0, 0.2));
        ui.row(more, false, ui.hover(more));
        ui.text("+ Başka sürüm indir...", more.x + 12.0 * k, more.y + 27.0 * k, 20.0, theme::GOLD);
        if let Some(i) = picked {
            self.selected = i;
            self.config.version = self.versions[i].id.clone();
            self.config.save(&self.root);
        }
        if ui.hit(more) {
            self.open(Some(Panel::Download));
        }
        if ui.clicked && self.removal.is_none() {
            self.versions_open = false;
        }
    }

    /// Panelin disina (cercevenin icine) ya da carpiya basilirsa kapanir
    fn close_if(&mut self, ui: &Ui, l: &Layout, panel: Rect, crossed: bool) {
        if crossed || ui.hit(l.frame) && !ui.hover(panel) {
            self.open(None);
        }
    }

    /// Giris yapma (listeden secme) ve kaydolma
    fn draw_accounts(&mut self, l: &Layout, ui: Ui) {
        let (k, row) = (l.k, 48.0 * l.k);
        let count = self.config.accounts.len();
        let shown = count.min(ACCOUNT_ROWS);
        let (r, crossed) = ui.panel(l.frame, "HESAPLAR", 520.0, 212.0 + 48.0 * shown as f32);
        let (x, w, mut y) = (r.x + 28.0 * k, r.w - 56.0 * k, r.y + 70.0 * k);
        let list = Rect::new(x, y, w, row * shown as f32);
        ui.scroll(list, &mut self.scrolls[0], shown, count);
        let mut chosen = None;
        for (at, (i, name)) in self.config.accounts.iter().enumerate().skip(self.scrolls[0]).take(shown).enumerate() {
            let r = Rect::new(x, y + at as f32 * row, w, row);
            let delete = Rect::new(r.x + r.w - 62.0 * k, r.y + 8.0 * k, 54.0 * k, row - 16.0 * k);
            let (active, hover, on_delete) = (self.config.is_active(i), ui.hover(r), ui.hover(delete));
            ui.row(r, active, hover && !on_delete);
            icons::draw(icons::PERSON, vec2(r.x + 26.0 * k, r.y + row / 2.0), 24.0 * k, if active { theme::GOLD } else { ui::SOFT });
            ui.text(name, r.x + 54.0 * k, r.y + 31.0 * k, 22.0, if active { theme::GOLD } else { WHITE });
            if hover {
                if ui.button("Sil", delete, Style::Danger, true) {
                    self.removal = Some(Removal::Account(i));
                }
                if !active {
                    ui.right_text("Giriş Yap", delete.x - 12.0 * k, r.y + 31.0 * k, 19.0, WHITE);
                }
            }
            if active {
                let right = if hover { delete.x - 12.0 * k } else { r.x + r.w - 12.0 * k };
                ui.right_text("Giriş yapıldı", right, r.y + 31.0 * k, 18.0, ui::GOOD);
            }
            if ui.hit(r) && !on_delete {
                chosen = Some(i);
            }
        }
        ui.scrollbar(list, self.scrolls[0], shown, count);
        y += list.h + 18.0 * k;

        ui.text("Yeni hesap", x, y + 14.0 * k, 19.0, ui::SOFT);
        y += 24.0 * k;
        let field = Rect::new(x, y, w - 156.0 * k, 46.0 * k);
        // Cercevenin disi sayilmaz: bu paneli acan tiklama kutuyu birakmasin
        if ui.hit(l.frame) {
            self.name_focused = ui.hover(field);
        }
        ui.field(field, self.name_focused);
        let mut style = TextStyle::game(23.0 * k);
        style.baseline = Some(31.0 * k);
        style.shadow = true;
        style.placeholder = GRAY;
        style.placeholder_size = 23.0 * k;
        style.placeholder_focused = false;
        if self.name_input.ui(field, &style, self.name_focused, "İsim yaz...", ui.mouse, ui.clicked) {
            self.name_focused = true;
        }
        let typed: Vec<char> = std::iter::from_fn(get_char_pressed).collect();
        let writing = self.name_focused && self.removal.is_none() && !self.versions_open;
        if writing && self.name_input.handle_keys(&typed).changed {
            self.name_error = None;
        }
        let sign_up = ui.button("Kaydol", Rect::new(x + w - 144.0 * k, y, 144.0 * k, 46.0 * k), Style::Primary, !self.name_input.is_empty());
        if sign_up || writing && !self.name_input.is_empty() && is_key_pressed(KeyCode::Enter) {
            self.sign_up();
            return;
        }
        if let Some(e) = &self.name_error {
            ui.text(e, x, y + 68.0 * k, 16.0, ui::BAD);
        }
        if let Some(i) = chosen {
            self.config.sign_in(i);
            self.open(None);
            return;
        }
        self.close_if(&ui, l, r, crossed);
    }

    fn draw_settings(&mut self, l: &Layout, ui: Ui) {
        let k = l.k;
        let (before, was_dragging) = ((self.config.resolution, self.config.fullscreen), self.dragging_ram);
        let (r, crossed) = ui.panel(l.frame, "AYARLAR", 520.0, 388.0);
        let (x, w, mut y) = (r.x + 32.0 * k, r.w - 64.0 * k, r.y + 74.0 * k);

        // ---- RAM ----
        let ram = self.config.ram_mb;
        let amount = if ram.is_multiple_of(1024) { format!("{} GB", ram / 1024) } else { format!("{ram} MB") };
        ui.text("RAM Miktarı", x, y + 16.0 * k, 21.0, ui::SOFT);
        ui.right_text(&amount, x + w, y + 16.0 * k, 21.0, theme::GOLD);
        let track = Rect::new(x, y + 36.0 * k, w, 10.0 * k);
        let reach = Rect::new(x - 8.0 * k, y + 22.0 * k, w + 16.0 * k, 38.0 * k);
        self.dragging_ram = is_mouse_button_down(MouseButton::Left) && (self.dragging_ram || ui.hit(reach));
        let span = (self.max_ram - MIN_RAM_MB).max(1) as f32;
        if self.dragging_ram {
            let raw = MIN_RAM_MB as f32 + ((ui.mouse.x - x) / w).clamp(0.0, 1.0) * span;
            self.config.ram_mb = ((raw / RAM_STEP_MB as f32).round() as u32 * RAM_STEP_MB).clamp(MIN_RAM_MB, self.max_ram);
        }
        let filled = w * (self.config.ram_mb - MIN_RAM_MB) as f32 / span;
        draw_rectangle(track.x, track.y, track.w, track.h, theme::MAROON);
        draw_rectangle(track.x, track.y, filled, track.h, ui::FILL);
        draw_circle(track.x + filled, track.y + track.h / 2.0, 11.0 * k, WHITE);
        let about_ram = ui.hover(reach) && !self.dragging_ram;
        y += 82.0 * k;

        // ---- Cozunurluk ----
        ui.text("Çözünürlük", x, y + 16.0 * k, 21.0, ui::SOFT);
        y += 28.0 * k;
        let at = self.resolutions.iter().position(|&r| r == self.config.resolution).unwrap_or(0);
        let arrow = 48.0 * k;
        let middle = Rect::new(x + arrow + 8.0 * k, y, w - 2.0 * (arrow + 8.0 * k), 46.0 * k);
        ui.field(middle, false);
        let size = format!("{} x {}", self.config.resolution.0, self.config.resolution.1);
        ui.centered(&size, middle.x + middle.w / 2.0, y + 31.0 * k, 22.0, if self.config.fullscreen { GRAY } else { WHITE });
        if ui.button("<", Rect::new(x, y, arrow, 46.0 * k), Style::Normal, at > 0) {
            self.config.resolution = self.resolutions[at - 1];
        }
        if ui.button(">", Rect::new(x + w - arrow, y, arrow, 46.0 * k), Style::Normal, at + 1 < self.resolutions.len()) {
            self.config.resolution = self.resolutions[at + 1];
        }
        y += 64.0 * k;

        // ---- Tam ekran ----
        let line = Rect::new(x, y, w, 30.0 * k);
        let check = Rect::new(x, y, 30.0 * k, 30.0 * k);
        theme::draw_field(check.x, check.y, check.w, check.h, false, ui.hover(line));
        if self.config.fullscreen {
            let b = 8.0 * k;
            draw_rectangle(check.x + b, check.y + b, check.w - b * 2.0, check.h - b * 2.0, theme::GOLD);
        }
        ui.text("Tam ekran başlat", x + 42.0 * k, y + 22.0 * k, 21.0, WHITE);
        if ui.hit(line) {
            self.config.fullscreen = !self.config.fullscreen;
        }
        y += 50.0 * k;

        if ui.button("Oyun Klasörünü Aç", Rect::new(x, y, w, 46.0 * k), Style::Normal, true) {
            if let Err(e) = Command::new("explorer").arg(&self.root).spawn() {
                self.say(format!("Klasör açılamadı: {e}"), true);
            }
        }
        // Pencere bu panel acikken de kapatilabilir: degisen hemen kaydedilir
        if was_dragging && !self.dragging_ram || before != (self.config.resolution, self.config.fullscreen) {
            self.config.save(&self.root);
        }
        if about_ram {
            ui::tooltip(&ui, &format!("Bilgisayarda {} GB var. Az RAM: daha yakın görüş", (self.total_ram + 512) / 1024));
        }
        self.close_if(&ui, l, r, crossed);
    }

    fn draw_download(&mut self, l: &Layout, ui: Ui) {
        let (k, row) = (l.k, 44.0 * l.k);
        let (r, crossed) = ui.panel(l.frame, "SÜRÜM İNDİR", 560.0, 88.0 + 44.0 * DOWNLOAD_ROWS as f32);
        let list = Rect::new(r.x + 24.0 * k, r.y + 66.0 * k, r.w - 48.0 * k, row * DOWNLOAD_ROWS as f32);
        let (cx, cy) = (r.x + r.w / 2.0, list.y + 80.0 * k);
        let remote = self.remote.lock().unwrap().clone();
        match remote {
            update::Remote::Loading => ui.centered("Sürümler yükleniyor...", cx, cy, 20.0, GRAY),
            update::Remote::Failed(e) => {
                ui.centered(&e, cx, cy, 18.0, ui::BAD);
                if ui.button("Tekrar Dene", Rect::new(cx - 95.0 * k, cy + 26.0 * k, 190.0 * k, 46.0 * k), Style::Normal, true) {
                    update::load_list(self.remote.clone());
                }
            }
            update::Remote::Ready(releases) if releases.is_empty() => ui.centered("GitHub'da sürüm yok", cx, cy, 20.0, GRAY),
            update::Remote::Ready(releases) => {
                ui.scroll(list, &mut self.scrolls[2], DOWNLOAD_ROWS, releases.len());
                let first = self.scrolls[2];
                for (at, rel) in releases.iter().skip(first).take(DOWNLOAD_ROWS).enumerate() {
                    let r = Rect::new(list.x, list.y + at as f32 * row, list.w, row);
                    ui.row(r, (first + at) % 2 == 1, false);
                    let base = r.y + 29.0 * k;
                    ui.text(&format!("New Dawn {}", version_label(&rel.id)), r.x + 12.0 * k, base, 20.0, WHITE);
                    let right = r.x + r.w - 10.0 * k;
                    match &self.update {
                        update::State::Downloading { id, part, size, .. } if *id == rel.id => {
                            ui.right_text(&format!("%{}", percent(part, *size)), right, base, 20.0, theme::GOLD);
                        }
                        _ if self.versions.iter().any(|v| v.id == rel.id) => ui.right_text("Yüklü", right, base, 19.0, ui::GOOD),
                        _ => {
                            let button = Rect::new(r.x + r.w - 100.0 * k, r.y + 5.0 * k, 94.0 * k, row - 10.0 * k);
                            let style = if first + at == 0 { Style::Hero } else { Style::Normal };
                            if ui.button("İndir", button, style, !self.downloading()) {
                                update::download(&self.root, rel.id.clone(), Some(rel.game.clone()), None, self.update_state.clone());
                            }
                        }
                    }
                }
                ui.scrollbar(list, first, DOWNLOAD_ROWS, releases.len());
            }
        }
        self.close_if(&ui, l, r, crossed);
    }

    /// Silme onayi: butun ekranin ustunde
    fn draw_removal(&mut self, ui: Ui) {
        let Some(what) = self.removal else {
            return;
        };
        let (title, note) = match what {
            Removal::Version(i) => (self.versions.get(i).map(|v| format!("New Dawn {} silinsin mi?", version_label(&v.id))), "Dünyalar ve ayarlar silinmez."),
            Removal::Account(i) => (self.config.accounts.get(i).map(|n| format!("{n} hesabı silinsin mi?")), "Dünyalardaki kaydı silinmez."),
        };
        let Some(title) = title else {
            self.removal = None;
            return;
        };
        let (k, w, h) = (ui.k, screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.6));
        let r = Rect::new(w / 2.0 - 250.0 * k, h / 2.0 - 88.0 * k, 500.0 * k, 176.0 * k);
        theme::draw_panel(r.x, r.y, r.w, r.h);
        ui.centered(&title, w / 2.0, r.y + 46.0 * k, 24.0, WHITE);
        ui.centered(note, w / 2.0, r.y + 76.0 * k, 18.0, ui::SOFT);
        let (bw, by) = ((r.w - 72.0 * k) / 2.0, r.y + r.h - 72.0 * k);
        let yes = ui.button("Sil", Rect::new(r.x + 24.0 * k, by, bw, 50.0 * k), Style::Danger, true);
        let no = ui.button("Vazgeç", Rect::new(r.x + 48.0 * k + bw, by, bw, 50.0 * k), Style::Normal, true);
        if yes {
            self.remove(what);
        }
        if yes || no || is_key_pressed(KeyCode::Escape) {
            self.removal = None;
        }
    }

    /// `--sayfa`: resmi alinacak ekrani acar
    fn show_page(&mut self, page: &str) {
        match page {
            "hesaplar" => self.open(Some(Panel::Accounts)),
            "ayarlar" => self.open(Some(Panel::Settings)),
            "indir" => self.open(Some(Panel::Download)),
            "surumler" => self.versions_open = true,
            "sil" => self.removal = Some(Removal::Version(0)),
            _ => {}
        }
    }
}

/// Inen dosyanin yuzde kaci geldi
fn percent(part: &std::path::Path, size: u64) -> u64 {
    let got = std::fs::metadata(part).map_or(0, |m| m.len());
    (got * 100).checked_div(size).unwrap_or(0).min(100)
}

#[macroquad::main(window_conf)]
async fn main() {
    update::cleanup_old_launcher();
    let mut launcher = Launcher::new(root_dir());
    let args: Vec<String> = std::env::args().collect();
    let value = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1));
    let shot = value("--ekran");
    if let Some(page) = value("--sayfa") {
        launcher.show_page(page);
    }
    loop {
        if launcher.take_update() {
            break;
        }
        launcher.draw();
        if let Some(path) = shot.filter(|_| get_time() > 4.0) {
            get_screen_data().export_png(path);
            break;
        }
        // Oyun basladiysa launcher kisa sure sonra kapanir
        if launcher.launched_at.is_some_and(|at| get_time() - at > 1.2) {
            break;
        }
        next_frame().await;
    }
}
