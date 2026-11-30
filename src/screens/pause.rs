//! Oyun ici ESC menusu.
use crate::theme;
use crate::ui::{button, centered_text, UI_MUTED};
use macroquad::prelude::*;

pub enum PauseAction {
    None,
    Resume,
    Settings,
    /// Bu dunyayi internete ac (host ol)
    OpenToInternet,
    /// Host adresini panoya kopyala
    CopyAddress,
    MainMenu,
    Quit,
}

/// Menunun altinda gosterilen ag durumu
pub enum NetInfo {
    /// Tek oyunculu
    Offline,
    /// Bu bilgisayar host: internet adresi satiri, ayni ag adresi, oyuncu sayisi
    Host {
        internet: String,
        lan: Option<String>,
        players: usize,
    },
    /// Baska bir sunucuya bagli
    Client,
}

pub fn draw_pause(
    net: &NetInfo,
    status: &str,
    seed: &str,
    mouse: Vec2,
    clicked: bool,
) -> PauseAction {
    let bw = 380.0f32;
    let bh = 56.0f32;
    let gap = 18.0f32;
    let bx = (screen_width() - bw) / 2.0;
    let top = screen_height() / 2.0 - 130.0;
    let y = |i: f32| top + i * (bh + gap);
    draw_rectangle(
        0.0,
        0.0,
        screen_width(),
        screen_height(),
        Color::new(0.0, 0.0, 0.0, 0.6),
    );
    centered_text("MENÜ", top - 40.0, 48, WHITE);

    let mut action = PauseAction::None;
    if button("Oyuna Dön", bx, y(0.0), bw, bh, mouse, clicked) {
        action = PauseAction::Resume;
    } else if button("Ayarlar", bx, y(1.0), bw, bh, mouse, clicked) {
        action = PauseAction::Settings;
    } else if matches!(net, NetInfo::Offline)
        && button("Dünyayı İnternete Aç", bx, y(2.0), bw, bh, mouse, clicked)
    {
        action = PauseAction::OpenToInternet;
    } else if matches!(net, NetInfo::Host { .. })
        && button("Adresi Kopyala", bx, y(2.0), bw, bh, mouse, clicked)
    {
        action = PauseAction::CopyAddress;
    } else if button("Ana Menüye Dön", bx, y(3.0), bw, bh, mouse, clicked) {
        action = PauseAction::MainMenu;
    } else if button("Oyundan Çık", bx, y(4.0), bw, bh, mouse, clicked) {
        action = PauseAction::Quit;
    }

    let mut info_y = y(5.0) + 6.0;
    match net {
        NetInfo::Host {
            internet,
            lan,
            players,
        } => {
            centered_text(internet, info_y, 22, theme::GOLD);
            info_y += 26.0;
            if let Some(lan) = lan {
                centered_text(
                    &format!("Aynı ağ: {}   |   Oyuncu: {}", lan, players),
                    info_y,
                    20,
                    UI_MUTED,
                );
                info_y += 26.0;
            }
        }
        NetInfo::Client => {
            centered_text(
                "Sunucuya bağlı (oyun arkada devam ediyor)",
                info_y,
                20,
                UI_MUTED,
            );
            info_y += 26.0;
        }
        NetInfo::Offline => {}
    }
    if !status.is_empty() {
        centered_text(status, info_y, 18, theme::GOLD);
        info_y += 24.0;
    }
    centered_text(
        &format!("Dünya kodu (seed): {}", seed),
        info_y,
        20,
        UI_MUTED,
    );
    action
}
