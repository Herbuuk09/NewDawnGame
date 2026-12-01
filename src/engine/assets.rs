//! Alt panel: "Varliklar" (canlilar, bloklar, ikonlar, arayuz parcalari
//! kutucuk izgarasi; ust cubukta "Varlik ekle" ve suzgec) ve "Cikti"
//! (Engine'in mesajlari). "Degisiklikler" sekmesi changes_tab.rs'te.
use super::hierarchy::Sel;
use super::icons::{self, Icon};
use super::kit::{self, Input, Out};
use super::models::ModelStore;
use super::thumbs::{Thumb, Thumbs};
use super::tips;
use crate::editor::{Mode, TexEditor};
use crate::theme::{self, flat, Style};
use macroquad::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Model,
    Block,
    Icon,
    Ui,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Model => "Model",
            Kind::Block => "Blok",
            Kind::Icon => "İkon",
            Kind::Ui => "Arayüz",
        }
    }
}

/// Kutucugun sol ustundeki nokta
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Yuklu / paketin kendi dosyasi
    Ok,
    /// Paket bu girdiyi Default'tan aliyor
    Default,
    /// Okunamadi
    Broken,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub kind: Kind,
    pub name: String,
    pub sel: Sel,
    pub status: Status,
    pub thumb: Option<Thumb>,
}

/// Butun varliklar: canlilar, bloklar, ikonlar, arayuz parcalari
pub fn build(models: &ModelStore, editor: &TexEditor) -> Vec<Asset> {
    let mut out: Vec<Asset> = models
        .rows
        .iter()
        .map(|r| Asset {
            kind: Kind::Model,
            name: r.name.clone(),
            sel: Sel::Creature(r.name.clone()),
            status: if r.index.is_some() { Status::Ok } else { Status::Broken },
            thumb: r.index.map(Thumb::Model),
        })
        .collect();
    for (m, kind) in [(Mode::Blocks, Kind::Block), (Mode::Icons, Kind::Icon), (Mode::Ui, Kind::Ui)] {
        for i in 0..editor.entry_count(m) {
            let Some(e) = editor.entry_info(m, i) else {
                continue;
            };
            out.push(Asset {
                kind,
                name: e.name,
                sel: Sel::Entry(m, i),
                status: if e.own { Status::Ok } else { Status::Default },
                thumb: e.block_id.map(Thumb::Block),
            });
        }
    }
    out
}

/// Suzgece uyanlar (ada ya da ture gore)
pub fn filtered<'a>(all: &'a [Asset], filter: &str) -> Vec<&'a Asset> {
    all.iter().filter(|a| kit::matches(filter, &a.name) || kit::matches(filter, a.kind.label())).collect()
}

/// 3B kucuk resmi olanlar (thumbs.rs icin, sirali)
pub fn thumb_list(all: &[Asset]) -> Vec<Thumb> {
    all.iter().filter_map(|a| a.thumb).collect()
}

/// Varlik gorunumunde yapilan
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Select(Sel),
    /// Cift tik: ac
    Open(Sel),
    Import,
}

const TILE_W: f32 = 92.0;
const TILE_H: f32 = 108.0;
const TILE_GAP: f32 = 6.0;
const THUMB: f32 = 62.0;
const BAR_H: f32 = 30.0;

pub struct AssetView {
    pub filter: String,
    pub filter_focused: bool,
    scroll: f32,
    last_click: Option<(Sel, f64)>,
    backspace: f32,
}

impl AssetView {
    pub fn new() -> Self {
        AssetView { filter: String::new(), filter_focused: false, scroll: 0.0, last_click: None, backspace: 0.0 }
    }

    pub fn handle_typing(&mut self, typed: &[char], dt: f32) {
        crate::screens::edit_text(&mut self.filter, typed, 40, &mut self.backspace, dt);
        if is_key_pressed(KeyCode::Escape) {
            self.filter_focused = false;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        body: Rect,
        assets: &[&Asset],
        sel: &Sel,
        editor: &TexEditor,
        thumbs: &Thumbs,
        picking: bool,
        input: &Input,
        out: &mut Out,
    ) -> Option<Event> {
        let mut event = None;
        // Ust cubuk: Varlik ekle, suzgec
        let bar = Rect::new(body.x, body.y, body.w, BAR_H);
        draw_rectangle(bar.x, bar.y + bar.h - 1.0, bar.w, 1.0, flat::DOCK_LINE);
        let add = Rect::new(bar.x + 6.0, bar.y + 4.0, 112.0, 22.0);
        let over_add = !picking && input.over(add);
        if over_add {
            draw_rectangle(add.x, add.y, add.w, add.h, flat::DOCK_HOVER);
        }
        icons::draw(Icon::Plus, add.x + 4.0, add.y + 3.0, 16.0, flat::TEXT_BRIGHT, !picking);
        kit::text_mid("Varlık ekle", add.x + 26.0, add.y + add.h / 2.0, kit::FS_SMALL, if picking { flat::TEXT_MUTED } else { flat::TEXT });
        out.tip_if(input.mouse, add, tips::MODEL_IMPORT);
        if over_add && input.clicked {
            event = Some(Event::Import);
        }
        kit::separator(add.x + add.w + 6.0, bar.y, bar.h);
        let fw = (bar.w - add.w - 40.0).clamp(60.0, 220.0);
        let fr = Rect::new(add.x + add.w + 14.0, bar.y + 4.0, fw, 22.0);
        if kit::field(fr, &self.filter, "Filtre...", self.filter_focused, input) {
            self.filter_focused = true;
        } else if input.clicked {
            self.filter_focused = false;
        }
        out.tip_if(input.mouse, fr, tips::ASSET_FILTER);
        if !self.filter.is_empty() {
            let cr = Rect::new(fr.x + fr.w - 20.0, fr.y + 2.0, 18.0, 18.0);
            if kit::tool_button(Icon::Close, cr, input, out, true, false, "") {
                self.filter.clear();
            }
        }

        // Kutucuklar
        let area = Rect::new(body.x, bar.y + bar.h, body.w, (body.h - bar.h).max(0.0));
        let cols = (((area.w - TILE_GAP) / (TILE_W + TILE_GAP)).floor() as usize).max(1);
        let rows = assets.len().div_ceil(cols);
        let content_h = rows as f32 * (TILE_H + TILE_GAP) + TILE_GAP;
        self.scroll = kit::wheel_scroll(self.scroll, area, content_h, input, TILE_H + TILE_GAP);
        let marked = sel.clone();
        let tile_at = |k: usize| {
            let (c, r) = (k % cols, k / cols);
            Rect::new(
                area.x + TILE_GAP + c as f32 * (TILE_W + TILE_GAP),
                area.y + TILE_GAP + r as f32 * (TILE_H + TILE_GAP) - self.scroll,
                TILE_W,
                TILE_H,
            )
        };
        let visible = |t: &Rect| t.y + t.h > area.y && t.y < area.y + area.h;
        kit::clip(Some(area));
        theme::begin_text_batch();
        // 1) zeminler
        for (k, a) in assets.iter().enumerate() {
            let t = tile_at(k);
            if !visible(&t) {
                continue;
            }
            let over = input.over(t) && input.over(area);
            let selected = a.sel == marked;
            draw_rectangle(t.x, t.y, t.w, t.h, if selected { Color::new(0.20, 0.42, 0.63, 0.45) } else { Color::new(0.0, 0.0, 0.0, 0.14) });
            if over && !selected {
                draw_rectangle(t.x, t.y, t.w, t.h, flat::DOCK_HOVER);
            }
            if selected {
                draw_rectangle_lines(t.x, t.y, t.w, t.h, 1.0, flat::SECTION_HOVER);
            }
            let tb = thumb_rect(t);
            draw_rectangle(tb.x - 1.0, tb.y - 1.0, tb.w + 2.0, tb.h + 2.0, Color::new(0.0, 0.0, 0.0, 0.22));
            let dot = match a.status {
                Status::Ok => flat::STATUS_OK,
                Status::Default => Color::new(0.55, 0.55, 0.55, 1.0),
                Status::Broken => flat::RED_TEXT,
            };
            draw_circle(t.x + 6.0, t.y + 6.0, 2.6, dot);
            if over {
                out.tip = Some(tile_tip(a));
                if input.clicked {
                    let now = get_time();
                    let double = self.last_click.as_ref().is_some_and(|(s, at)| *s == a.sel && now - at < 0.35);
                    self.last_click = Some((a.sel.clone(), now));
                    event = Some(if double { Event::Open(a.sel.clone()) } else { Event::Select(a.sel.clone()) });
                }
            }
        }
        // 2) resimler: once 3B seritler, sonra editorun simge dokulari (az cizim cagrisi)
        let mut fallback: Vec<(usize, Rect)> = Vec::new();
        for (k, a) in assets.iter().enumerate() {
            let t = tile_at(k);
            if !visible(&t) {
                continue;
            }
            let tb = thumb_rect(t);
            let drawn = a.thumb.is_some_and(|th| thumbs.draw(th, tb.x, tb.y, tb.w));
            if !drawn {
                fallback.push((k, tb));
            }
        }
        for mode in [Mode::Blocks, Mode::Icons, Mode::Ui] {
            for (k, tb) in &fallback {
                if let Sel::Entry(m, i) = assets[*k].sel {
                    if m == mode {
                        let pad = if m == Mode::Blocks { 10.0 } else { 6.0 };
                        editor.draw_entry_icon(m, i, tb.x + pad, tb.y + pad, tb.w - 2.0 * pad);
                    }
                }
            }
        }
        for (k, tb) in &fallback {
            if matches!(assets[*k].sel, Sel::Creature(_)) {
                icons::draw(Icon::Creature, tb.x + 15.0, tb.y + 15.0, tb.w - 30.0, flat::TEXT, assets[*k].status != Status::Broken);
            }
        }
        // 3) yazilar: ad / tur (kalin)
        for (k, a) in assets.iter().enumerate() {
            let t = tile_at(k);
            if !visible(&t) {
                continue;
            }
            let cx = t.x + t.w / 2.0;
            let name = theme::fit_text(&a.name, t.w - 6.0, kit::FS_SMALL);
            let base = t.y + 8.0 + THUMB + 16.0;
            theme::centered_text(&name, cx, base, kit::FS_SMALL, flat::TEXT);
            let kind = a.kind.label();
            let kw = theme::text_width(kind, kit::FS_SMALL);
            let kx = (cx - kw / 2.0).round();
            theme::text(kind, kx, base + 15.0, kit::FS_SMALL, flat::TEXT_BRIGHT);
            theme::text(kind, kx + 1.0, base + 15.0, kit::FS_SMALL, flat::TEXT_BRIGHT);
        }
        theme::end_text_batch();
        kit::clip(None);
        kit::scrollbar(area, content_h, self.scroll);
        event
    }
}

fn thumb_rect(t: Rect) -> Rect {
    Rect::new((t.x + (t.w - THUMB) / 2.0).round(), t.y + 8.0, THUMB, THUMB)
}

fn tile_tip(a: &Asset) -> String {
    let state = match (a.kind, a.status) {
        (_, Status::Broken) => tips::MODEL_BROKEN,
        (Kind::Model, _) => tips::ASSET_MODEL,
        (_, Status::Ok) => tips::ASSET_OWN,
        (_, Status::Default) => tips::ASSET_DEFAULT,
    };
    format!("{} ({})\n{}", a.name, a.kind.label(), state)
}

/// Cikti satiri
pub struct LogLine {
    pub time: String,
    pub text: String,
    pub error: bool,
}

/// En fazla tutulan cikti satiri
pub const MAX_LOG: usize = 300;

pub struct OutputView {
    scroll: f32,
    /// Yeni satir gelince en alta kayar
    seen: usize,
}

impl OutputView {
    pub fn new() -> Self {
        OutputView { scroll: 0.0, seen: 0 }
    }

    /// Doner: "Temizle"ye basildi mi
    pub fn draw(&mut self, body: Rect, log: &[LogLine], input: &Input, out: &mut Out) -> bool {
        let bar = Rect::new(body.x, body.y, body.w, BAR_H);
        draw_rectangle(bar.x, bar.y + bar.h - 1.0, bar.w, 1.0, flat::DOCK_LINE);
        let cr = Rect::new(bar.x + 6.0, bar.y + 4.0, 80.0, 22.0);
        let clear = kit::button("Temizle", cr, input, out, Style::Normal, !log.is_empty(), tips::OUTPUT_CLEAR);
        let area = Rect::new(body.x, bar.y + bar.h, body.w, (body.h - bar.h).max(0.0));
        let rh = 19.0;
        let content_h = log.len() as f32 * rh + 8.0;
        if log.len() != self.seen {
            self.seen = log.len();
            self.scroll = (content_h - area.h).max(0.0);
        }
        self.scroll = kit::wheel_scroll(self.scroll, area, content_h, input, rh * 3.0);
        kit::clip(Some(area));
        theme::begin_text_batch();
        for (k, l) in log.iter().enumerate() {
            let y = area.y + 4.0 + k as f32 * rh - self.scroll;
            if y + rh < area.y || y > area.y + area.h {
                continue;
            }
            let mid = y + rh / 2.0;
            kit::text_mid(&l.time, area.x + 8.0, mid, kit::FS_SMALL, flat::TEXT_MUTED);
            let c = if l.error { flat::RED_TEXT } else { flat::TEXT };
            kit::text_fit(&l.text, area.x + 62.0, mid, area.w - 70.0, kit::FS_SMALL, c);
        }
        theme::end_text_batch();
        kit::clip(None);
        kit::scrollbar(area, content_h, self.scroll);
        clear
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(kind: Kind, name: &str) -> Asset {
        Asset { kind, name: name.into(), sel: Sel::Changes, status: Status::Ok, thumb: None }
    }

    #[test]
    fn engine_asset_filter_matches_name_or_kind() {
        let all = vec![asset(Kind::Model, "chicken"), asset(Kind::Block, "Çimen"), asset(Kind::Icon, "Kömür"), asset(Kind::Ui, "Düğme")];
        assert_eq!(filtered(&all, "").len(), 4);
        assert_eq!(filtered(&all, "cimen")[0].name, "Çimen");
        assert_eq!(filtered(&all, "model")[0].name, "chicken");
        assert_eq!(filtered(&all, "ikon").len(), 1);
        assert_eq!(filtered(&all, "arayuz")[0].name, "Düğme");
        assert!(filtered(&all, "zzz").is_empty());
        for k in [Kind::Model, Kind::Block, Kind::Icon, Kind::Ui] {
            assert!(crate::theme::renderable(k.label()));
        }
    }

    #[test]
    fn engine_thumb_list_keeps_order() {
        let mut a = asset(Kind::Model, "a");
        a.thumb = Some(Thumb::Model(0));
        let mut b = asset(Kind::Block, "b");
        b.thumb = Some(Thumb::Block(3));
        let c = asset(Kind::Icon, "c");
        assert_eq!(thumb_list(&[a, c, b]), vec![Thumb::Model(0), Thumb::Block(3)]);
    }
}
