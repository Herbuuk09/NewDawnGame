//! Sohbet: mesaj gecmisi, yazma kutusu, komutlar ve ekrana cizim.
use super::daytime;
use crate::character::Look;
use crate::theme;
use crate::ui::text_input::{self, drawable_char, TextInput, TextStyle};
use macroquad::prelude::*;

/// Sohbet kapaliyken bir mesajin ekranda tam gorunur kalma suresi (sn)
const VISIBLE_SECS: f64 = 8.0;
/// Ardindan solarak kaybolma suresi (sn)
const FADE_SECS: f64 = 1.5;
/// Gecmiste tutulan en fazla satir
const MAX_LINES: usize = 8;
/// Yazilabilecek en uzun mesaj (karakter)
const MAX_INPUT: usize = 160;

/// Sohbete yazilan komutlar
#[derive(Debug, PartialEq)]
pub enum Command {
    /// /gamemode god
    GodMode,
    /// /gamemode survival
    Survival,
    /// /time set <arg>: Some(saat) ya da gecersiz arguman (None)
    SetTime(Option<f32>),
    /// /tp: koordinata ya da oyuncuya isinlanma (None: gecersiz kullanim)
    Teleport(Option<TpTarget>),
}

/// Isinlanma hedefi
#[derive(Debug, PartialEq)]
pub enum TpTarget {
    /// /tp x y z. Her eksen (goreli mi, deger): "~" ya da "~5" oyuncunun
    /// bulundugu yere gore.
    Pos([(bool, f32); 3]),
    /// /tp <oyuncu adi>
    Player(String),
}

impl TpTarget {
    /// Koordinat hedefini mevcut konuma gore cozer
    pub fn resolve(coords: [(bool, f32); 3], here: [f32; 3]) -> [f32; 3] {
        let mut out = [0.0; 3];
        for i in 0..3 {
            let (rel, v) = coords[i];
            out[i] = if rel { here[i] + v } else { v };
        }
        out
    }
}

/// "12", "-4.5", "~", "~3" -> (goreli mi, deger)
fn parse_coord(arg: &str) -> Option<(bool, f32)> {
    let (rel, rest) = match arg.strip_prefix('~') {
        Some(r) => (true, r),
        None => (false, arg),
    };
    if rel && rest.is_empty() {
        return Some((true, 0.0));
    }
    let v: f32 = rest.replace(',', ".").parse().ok()?;
    (v.is_finite() && v.abs() < 30_000_000.0).then_some((rel, v))
}

fn parse_teleport(message: &str) -> Option<Option<TpTarget>> {
    let mut parts = message.split_whitespace();
    let cmd = parts.next()?.to_lowercase();
    if cmd != "/tp" && cmd != "/teleport" && cmd != "/isinlan" && cmd != "/ışınlan" {
        return None;
    }
    let args: Vec<&str> = parts.collect();
    Some(match args.as_slice() {
        [name] => Some(TpTarget::Player(name.to_string())),
        [x, y, z] => match (parse_coord(x), parse_coord(y), parse_coord(z)) {
            (Some(x), Some(y), Some(z)) => Some(TpTarget::Pos([x, y, z])),
            _ => None,
        },
        _ => None,
    })
}

impl Command {
    pub fn parse(message: &str) -> Option<Command> {
        if message.eq_ignore_ascii_case("/gamemode god") {
            return Some(Command::GodMode);
        }
        if message.eq_ignore_ascii_case("/gamemode survival") {
            return Some(Command::Survival);
        }
        if let Some(tp) = parse_teleport(message) {
            return Some(Command::Teleport(tp));
        }
        daytime::time_command(message).map(|arg| Command::SetTime(daytime::parse_time_arg(arg)))
    }
}

/// Enter'a basilinca sohbetten cikan sey
pub enum Submitted {
    Command(Command),
    /// Komut olmayan normal mesaj
    Message(String),
}

struct Line {
    text: String,
    /// Eklendigi an
    added: f64,
    /// Sistem satiri mi
    system: bool,
    /// Cok oyunculuda yazanin gorunumu: adinin basinda kafasi durur
    look: Option<Look>,
}

#[derive(Default)]
pub struct Chat {
    history: Vec<Line>,
    input: TextInput,
    pub open: bool,
    /// Sohbeti acan "T" harfi yazi kutusuna dusmesin
    opened_this_frame: bool,
    /// Sohbet acikken tiklanarak secilen gecmis mesaji (Ctrl+C kopyalar)
    picked: Option<usize>,
    /// "Kopyalandi" bildirimi (mesaj sirasi, an)
    copied: Option<(usize, f64)>,
}

/// Gecmis kutusunun genisligi ve yazinin kutudaki genisligi (piksel)
const BOX_W: f32 = 620.0;
const TEXT_W: f32 = BOX_W - 20.0;
const LINE_H: f32 = 24.0;
const FONT: f32 = 19.0;
/// Adin basindaki kafa ve yazinin onun kadar kaymasi
const FACE: f32 = 20.0;
const FACE_W: f32 = FACE + 7.0;
/// Yazi kutusunun yuksekligi ve gecmisle arasi
const INPUT_H: f32 = 38.0;
const INPUT_GAP: f32 = 10.0;

/// Uzun satiri kutuya sigacak parcalara boler (kelime kelime; tek kelime
/// sigmazsa harf harf). `measure`: yazinin genisligi.
pub fn wrap_line(line: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in line.split_inclusive(' ') {
        let try_line = format!("{cur}{word}");
        if measure(try_line.trim_end()) <= max_w {
            cur = try_line;
            continue;
        }
        if !cur.is_empty() {
            out.push(cur.trim_end().to_string());
            cur = String::new();
        }
        // Tek basina sigmayan kelime: harf harf
        for c in word.chars() {
            let next = format!("{cur}{c}");
            if measure(next.trim_end()) > max_w && !cur.is_empty() {
                out.push(cur.trim_end().to_string());
                cur = c.to_string();
            } else {
                cur = next;
            }
        }
    }
    if !cur.trim_end().is_empty() || out.is_empty() {
        out.push(cur.trim_end().to_string());
    }
    out
}

impl Chat {
    /// Gecmise satir ekler; en eski satirlar atilir
    pub fn push(&mut self, line: impl Into<String>) {
        self.push_line(line.into(), false, None);
    }

    /// Cok oyunculuda bir oyuncunun yazdigi satir ("ad: yazi")
    pub fn push_player(&mut self, line: impl Into<String>, look: Look) {
        self.push_line(line.into(), false, Some(look));
    }

    /// Sunucunun sistem satiri (olum, katildi / ayrildi): isimsiz, farkli renkte
    pub fn push_system(&mut self, line: impl Into<String>) {
        self.push_line(line.into(), true, None);
    }

    fn push_line(&mut self, text: String, system: bool, look: Option<Look>) {
        self.history.push(Line { text, added: get_time(), system, look });
        if self.history.len() > MAX_LINES {
            let extra = self.history.len() - MAX_LINES;
            self.history.drain(..extra);
        }
    }

    /// Gecmiste satir var mi
    pub fn has_lines(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn open(&mut self) {
        self.open = true;
        self.opened_this_frame = true;
        // Turkce harfler dahil fontun cizebildigi her karakter yazilabilir
        self.input = TextInput::new(MAX_INPUT).with_filter(drawable_char);
    }

    /// Olcum ekran goruntusu: kutu acik, `text` yazili, `word` secili
    pub fn bench_open(&mut self, text: &str, word: &str) {
        self.open();
        self.opened_this_frame = false;
        self.input.set_text(text);
        if let Some(i) = text.find(word) {
            self.input.set_selection(i, i + word.len());
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.input.clear();
    }

    /// Yazilan karakterleri isler. Enter: mesaj / komut doner ve sohbet kapanir.
    /// Esc de sohbeti kapatir. (Kapandiysa true, Submitted)
    pub fn handle_input(&mut self, typed: &[char]) -> (bool, Option<Submitted>) {
        if !self.open {
            return (false, None);
        }
        let mut typed = typed.to_vec();
        if self.opened_this_frame {
            if let Some(i) = typed.iter().position(|c| c.eq_ignore_ascii_case(&'t')) {
                typed.remove(i);
            }
        }
        self.opened_this_frame = false;
        // Secili gecmis mesaji: yazi kutusunda secim yokken Ctrl+C onu kopyalar
        if let Some(i) = self.picked {
            if text_input::cmd_down() && is_key_pressed(KeyCode::C) && !self.input.has_selection() {
                if let Some(line) = self.history.get(i) {
                    text_input::os_clipboard::set(&line.text);
                    self.copied = Some((i, get_time()));
                }
            }
        }
        if !typed.is_empty() {
            self.picked = None;
        }
        let ev = self.input.handle_keys(&typed);
        if is_key_pressed(KeyCode::Escape) {
            self.close();
            return (true, None);
        }
        if ev.submit {
            let message = self.input.text().trim().to_string();
            self.close();
            if message.is_empty() {
                return (true, None);
            }
            let submitted = match Command::parse(&message) {
                Some(cmd) => Submitted::Command(cmd),
                None => Submitted::Message(message),
            };
            return (true, Some(submitted));
        }
        (false, None)
    }

    /// Kapali sohbette mesajin saydamligi (0 = gorunmez)
    fn alpha(&self, added: f64, now: f64) -> f32 {
        if self.open {
            return 1.0;
        }
        let age = now - added;
        if age <= VISIBLE_SECS {
            1.0
        } else {
            (1.0 - (age - VISIBLE_SECS) / FADE_SECS).clamp(0.0, 1.0) as f32
        }
    }

    /// Sohbet acikken tum gecmis; kapaliyken sadece yeni mesajlar
    /// (birkac saniye sonra solarak kaybolur). Acikken yazi kutusu fareyle
    /// de kullanilir (tikla, surukle, sag tik menusu). `bottom`: sohbetin alti.
    pub fn draw(&mut self, bottom: f32) {
        let now = get_time();
        // Gorunen satirlar: uzun mesajlar kutuya sigacak sekilde alt satira
        // kirilir. (yazi, saydamlik, sistem mi, mesajin sirasi, kafa)
        let measure = |s: &str| theme::text_width(s, FONT);
        let mut shown: Vec<(String, f32, bool, usize, Option<Texture2D>)> = Vec::new();
        for (k, line) in self.history.iter().enumerate() {
            let a = self.alpha(line.added, now);
            if a > 0.0 {
                let mut face = line.look.as_ref().map(crate::ui::face_icon);
                let w = if face.is_some() { TEXT_W - FACE_W } else { TEXT_W };
                for part in wrap_line(&line.text, w, &measure) {
                    shown.push((part, a, line.system, k, face.take()));
                }
            }
        }
        if shown.is_empty() && !self.open {
            return;
        }
        let chat_h = 38.0 + shown.len() as f32 * LINE_H;
        let input_y = bottom - INPUT_H;
        let chat_y = input_y - INPUT_GAP - chat_h;
        let box_alpha = if self.open {
            1.0
        } else {
            shown.iter().map(|s| s.1).fold(0.0f32, f32::max)
        };
        draw_rectangle(
            12.0,
            chat_y,
            620.0,
            chat_h,
            Color::new(0.0, 0.0, 0.0, 0.58 * box_alpha),
        );
        // Sohbet acikken: mesaja tikla = sec (Ctrl+C kopyalar), sag tik = kopyala
        let mouse: Vec2 = mouse_position().into();
        let hover = (self.open && !text_input::blocks_mouse(mouse)).then(|| {
            let i = ((mouse.y - (chat_y + 8.0)) / LINE_H).floor();
            (mouse.x >= 12.0 && mouse.x <= 12.0 + BOX_W && i >= 0.0).then(|| shown.get(i as usize).map(|r| r.3)).flatten()
        });
        if let Some(Some(k)) = hover {
            if is_mouse_button_pressed(MouseButton::Left) {
                self.picked = Some(k);
            }
            if is_mouse_button_pressed(MouseButton::Right) {
                if let Some(line) = self.history.get(k) {
                    text_input::os_clipboard::set(&line.text);
                    self.picked = Some(k);
                    self.copied = Some((k, now));
                }
            }
        }
        if !self.open {
            self.picked = None;
        }
        for (i, (line, a, system, k, face)) in shown.iter().enumerate() {
            let ty = chat_y + 24.0 + i as f32 * LINE_H;
            if self.picked == Some(*k) {
                draw_rectangle(14.0, ty - 18.0, BOX_W - 4.0, LINE_H, Color::new(1.0, 0.84, 0.45, 0.22));
            } else if hover == Some(Some(*k)) {
                draw_rectangle(14.0, ty - 18.0, BOX_W - 4.0, LINE_H, Color::new(1.0, 1.0, 1.0, 0.07));
            }
            let line = line.as_str();
            let mut x = 22.0;
            if let Some(face) = face {
                let size = DrawTextureParams { dest_size: Some(Vec2::splat(FACE)), flip_y: true, ..Default::default() };
                draw_texture_ex(face, x, ty - 16.0, Color::new(1.0, 1.0, 1.0, *a), size);
                x += FACE_W;
            }
            theme::text(
                line,
                x + 1.0,
                ty + 1.0,
                19.0,
                Color::new(0.0, 0.0, 0.0, 0.6 * a),
            );
            // Sistem satirlari (olum, katildi / ayrildi) sari: oyuncu sohbetinden ayrilsin
            let color = if *system {
                Color::new(1.0, 0.86, 0.35, *a)
            } else {
                Color::new(1.0, 1.0, 1.0, *a)
            };
            theme::text(line, x, ty, 19.0, color);
        }
        // Kopyalandi bildirimi (kutunun sag ustunde, kisa sure)
        if let Some((_, t)) = self.copied {
            if now - t < 1.2 {
                let s = "Kopyalandı";
                let w = theme::text_width(s, 17.0);
                theme::text(s, 12.0 + BOX_W - w - 8.0, chat_y - 6.0, 17.0, Color::new(1.0, 0.86, 0.35, 1.0));
            } else {
                self.copied = None;
            }
        }
        if self.open {
            draw_rectangle(
                12.0,
                input_y,
                BOX_W,
                INPUT_H,
                // Az saydam, ama gecmisten koyu
                Color::new(0.0, 0.0, 0.0, 0.78),
            );
            let top = input_y;
            theme::text("> ", 22.0, top + 26.0, 21.0, WHITE);
            let left = 22.0 + theme::text_width("> ", 21.0);
            let field = Rect::new(left, top, 632.0 - 10.0 - left, INPUT_H);
            let mut style = TextStyle::game(21.0);
            style.pad_x = 0.0;
            style.baseline = Some(26.0);
            let mouse: Vec2 = mouse_position().into();
            let clicked = is_mouse_button_pressed(MouseButton::Left) && !text_input::blocks_mouse(mouse);
            self.input.ui(field, &style, true, "", mouse, clicked);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_wrap_inside_the_box() {
        let m = |s: &str| s.chars().count() as f32 * 10.0;
        assert_eq!(wrap_line("kisa", 100.0, &m), vec!["kisa"]);
        let parts = wrap_line("bir iki uc dort bes alti yedi", 100.0, &m);
        assert!(parts.len() > 1 && parts.iter().all(|p| m(p) <= 100.0), "{parts:?}");
        assert_eq!(parts.join(" "), "bir iki uc dort bes alti yedi");
        // Tek uzun kelime harf harf bolunur, Turkce harfler bozulmaz
        let parts = wrap_line("çokuzunkelimeçokuzunkelime", 100.0, &m);
        assert!(parts.iter().all(|p| m(p) <= 100.0));
        assert_eq!(parts.concat(), "çokuzunkelimeçokuzunkelime");
    }

    #[test]
    fn commands_parse() {
        assert_eq!(Command::parse("/gamemode god"), Some(Command::GodMode));
        assert_eq!(
            Command::parse("/GAMEMODE Survival"),
            Some(Command::Survival)
        );
        assert_eq!(
            Command::parse("./time set night"),
            Some(Command::SetTime(Some(daytime::NIGHT_HOUR)))
        );
        assert_eq!(
            Command::parse("/time set xyz"),
            Some(Command::SetTime(None))
        );
        assert_eq!(Command::parse("merhaba"), None);
        assert_eq!(
            Command::parse("/tp 10 ~ -3.5"),
            Some(Command::Teleport(Some(TpTarget::Pos([(false, 10.0), (true, 0.0), (false, -3.5)]))))
        );
        assert_eq!(
            Command::parse("/TP Ali"),
            Some(Command::Teleport(Some(TpTarget::Player("Ali".into()))))
        );
        assert_eq!(Command::parse("/tp 1 2"), Some(Command::Teleport(None)));
        assert_eq!(Command::parse("/tp 1 x 2"), Some(Command::Teleport(None)));
        assert_eq!(Command::parse("/tpx 1"), None);
        assert_eq!(TpTarget::resolve([(true, 2.0), (false, 64.0), (true, -1.0)], [10.0, 5.0, 3.0]), [12.0, 64.0, 2.0]);
    }
}
