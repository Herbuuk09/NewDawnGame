//! Hiyerarsi: Kaynak Paketi (bolumler), Canlilar (her model), Oyun Degerleri
//! (gruplar) ve Degisiklikler agaci. Secim orta ve sag paneli belirler.
use super::icons::{self, Icon};
use super::kit::{self, Input, Out};
use super::tips;
use super::tuning::GROUPS;
use crate::editor::Mode;
use crate::theme::flat;
use macroquad::prelude::*;

/// Secili sey (hiyerarsi, varlik gorunumu ve ozellikler ortak kullanir)
#[derive(Clone, Debug, PartialEq)]
pub enum Sel {
    PackRoot,
    /// Kaynak paketinin bolumu (Bloklar, Ikonlar, Arayuz, Paket Bilgisi)
    Pack(Mode),
    /// Bolumdeki bir girdi (varlik gorunumunden)
    Entry(Mode, usize),
    Creatures,
    Creature(String),
    Tuning,
    TuningGroup(usize),
    Changes,
}

impl Sel {
    /// Hiyerarside isaretlenen satir (girdi -> bolumu)
    pub fn tree_row(&self) -> Sel {
        match self {
            Sel::Entry(m, _) => Sel::Pack(*m),
            s => s.clone(),
        }
    }
}

/// Acilir / kapanir dallar
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    Pack = 0,
    Creatures = 1,
    Tuning = 2,
}

/// Kaynak paketi bolumleri: (bolum, ad, simge, ipucu)
pub const PACK_SECTIONS: [(Mode, &str, Icon, &str); 4] = [
    (Mode::Blocks, "Bloklar", Icon::Cube, "Blok dokuları (3 x 4 açınım)."),
    (Mode::Icons, "İkonlar", Icon::Image, "Envanterde ve hızlı erişimde görünen eşya simgeleri."),
    (Mode::Ui, "Arayüz", Icon::Window, "Düğmeler, paneller, yuvalar, kalpler, nişangah..."),
    (Mode::Info, "Paket Bilgisi", Icon::Info, "Paketin adı, yapımcısı, açıklaması ve sürümü (pack.json)."),
];

pub fn section_name(m: Mode) -> &'static str {
    PACK_SECTIONS.iter().find(|s| s.0 == m).map_or("", |s| s.1)
}

/// Agacin gorunen bir satiri
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRow {
    pub sel: Sel,
    pub label: String,
    pub depth: u8,
    /// Dal ise hangisi (ok cizilir)
    pub branch: Option<Branch>,
    pub icon: Icon,
}

fn row(sel: Sel, label: &str, depth: u8, branch: Option<Branch>, icon: Icon) -> TreeRow {
    TreeRow { sel, label: label.to_string(), depth, branch, icon }
}

/// Agaci, acik dallarin cocuklariyla duz listeye cevirir
pub fn flatten(creatures: &[String], expanded: [bool; 3]) -> Vec<TreeRow> {
    let mut out = vec![row(Sel::PackRoot, "Kaynak Paketi", 0, Some(Branch::Pack), Icon::Pack)];
    if expanded[Branch::Pack as usize] {
        for (m, label, icon, _) in PACK_SECTIONS {
            out.push(row(Sel::Pack(m), label, 1, None, icon));
        }
    }
    out.push(row(Sel::Creatures, "Canlılar", 0, Some(Branch::Creatures), Icon::Folder));
    if expanded[Branch::Creatures as usize] {
        for name in creatures {
            out.push(row(Sel::Creature(name.clone()), name, 1, None, Icon::Creature));
        }
    }
    out.push(row(Sel::Tuning, "Oyun Değerleri", 0, Some(Branch::Tuning), Icon::Sliders));
    if expanded[Branch::Tuning as usize] {
        for (g, (title, _)) in GROUPS.iter().enumerate() {
            out.push(row(Sel::TuningGroup(g), title, 1, None, Icon::Sliders));
        }
    }
    out.push(row(Sel::Changes, "Değişiklikler", 0, None, Icon::List));
    out
}

/// Hiyerarside yapilan
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Select(Sel),
    /// Cift tik (yaprakta): ac
    Open(Sel),
}

const INDENT: f32 = 14.0;

pub struct Hierarchy {
    pub expanded: [bool; 3],
    scroll: f32,
    last_click: Option<(Sel, f64)>,
}

impl Hierarchy {
    pub fn new() -> Self {
        Hierarchy { expanded: [true; 3], scroll: 0.0, last_click: None }
    }

    /// `dirty`: (paket kaydedilmedi, oyun degerleri kaydedilmedi)
    pub fn draw(&mut self, body: Rect, rows: &[TreeRow], sel: &Sel, dirty: (bool, bool), input: &Input, out: &mut Out) -> Option<Event> {
        let rh = kit::ROW_H - 2.0;
        let content_h = rows.len() as f32 * rh + 6.0;
        self.scroll = kit::wheel_scroll(self.scroll, body, content_h, input, rh * 3.0);
        let marked = sel.tree_row();
        let mut event = None;
        kit::clip(Some(body));
        crate::theme::begin_text_batch();
        for (k, r) in rows.iter().enumerate() {
            let y = body.y + 3.0 + k as f32 * rh - self.scroll;
            if y + rh < body.y || y > body.y + body.h {
                continue;
            }
            let rr = Rect::new(body.x, y, body.w, rh);
            let over = input.over(rr) && input.over(body);
            if r.sel == marked {
                draw_rectangle(rr.x, rr.y, rr.w, rr.h, flat::DOCK_SELECT);
            } else if over {
                draw_rectangle(rr.x, rr.y, rr.w, rr.h, flat::DOCK_HOVER);
            }
            let ax = body.x + 8.0 + r.depth as f32 * INDENT;
            let mid = y + rh / 2.0;
            let open = r.branch.is_some_and(|b| self.expanded[b as usize]);
            if r.branch.is_some() {
                icons::arrow(ax, mid, open, flat::TEXT_MUTED);
            }
            let ix = ax + 8.0;
            icons::draw(r.icon, ix, (mid - 7.0).round(), 14.0, flat::TEXT, true);
            let star = match r.sel {
                Sel::PackRoot if dirty.0 => " *",
                Sel::Tuning if dirty.1 => " *",
                _ => "",
            };
            let label = format!("{}{star}", r.label);
            let c = if r.sel == marked { flat::TEXT_BRIGHT } else { flat::TEXT };
            kit::text_fit(&label, ix + 19.0, mid, body.x + body.w - ix - 24.0, kit::FS, c);
            if over {
                if let Some(t) = tip_for(&r.sel) {
                    out.tip = Some(t.to_string());
                }
            }
            if over && input.clicked {
                let on_arrow = r.branch.is_some() && input.mouse.x < ax + 6.0;
                let now = get_time();
                let double = self.last_click.as_ref().is_some_and(|(s, t)| *s == r.sel && now - t < 0.35);
                self.last_click = Some((r.sel.clone(), now));
                if let Some(b) = r.branch.filter(|_| on_arrow || double) {
                    self.expanded[b as usize] = !self.expanded[b as usize];
                }
                if !on_arrow {
                    event = Some(if double && r.branch.is_none() { Event::Open(r.sel.clone()) } else { Event::Select(r.sel.clone()) });
                }
            }
        }
        crate::theme::end_text_batch();
        kit::clip(None);
        kit::scrollbar(body, content_h, self.scroll);
        event
    }
}

fn tip_for(s: &Sel) -> Option<&'static str> {
    Some(match s {
        Sel::PackRoot => tips::TAB_PACK,
        Sel::Pack(m) => PACK_SECTIONS.iter().find(|p| p.0 == *m).map_or("", |p| p.3),
        Sel::Creatures => tips::TAB_MODELS,
        Sel::Tuning => tips::TAB_TUNING,
        Sel::Changes => tips::TAB_CHANGES,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_tree_flattens_open_branches() {
        let names = vec!["test_block".to_string(), "chicken".to_string()];
        let all = flatten(&names, [true; 3]);
        assert_eq!(all.len(), 1 + 4 + 1 + 2 + 1 + GROUPS.len() + 1);
        assert_eq!(all[0].sel, Sel::PackRoot);
        assert_eq!(all[1].sel, Sel::Pack(Mode::Blocks));
        assert!(all.iter().any(|r| r.sel == Sel::Creature("chicken".into()) && r.depth == 1));
        assert_eq!(all.last().unwrap().sel, Sel::Changes);
        let closed = flatten(&names, [false; 3]);
        assert_eq!(closed.iter().map(|r| r.sel.clone()).collect::<Vec<_>>(), vec![Sel::PackRoot, Sel::Creatures, Sel::Tuning, Sel::Changes]);
        assert!(closed.iter().all(|r| r.depth == 0));
        let only_tuning = flatten(&names, [false, false, true]);
        assert_eq!(only_tuning.len(), 4 + GROUPS.len());
        for r in &all {
            assert!(crate::theme::renderable(&r.label), "{}", r.label);
        }
        for (_, label, _, tip) in PACK_SECTIONS {
            assert!(crate::theme::renderable(label) && crate::theme::renderable(tip));
        }
    }

    #[test]
    fn engine_entry_selection_marks_its_section() {
        assert_eq!(Sel::Entry(Mode::Icons, 3).tree_row(), Sel::Pack(Mode::Icons));
        assert_eq!(Sel::Creature("a".into()).tree_row(), Sel::Creature("a".into()));
        assert_eq!(section_name(Mode::Ui), "Arayüz");
    }
}
