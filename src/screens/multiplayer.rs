//! Cok oyunculu menusu: adres ya da oda koduyla katilma, yeni dunya acip paylasma.
use crate::protocol;
use crate::relay_proto;
use crate::theme;
use crate::ui::{button, centered_text, UI_MUTED};
use macroquad::prelude::*;
use std::net::{SocketAddr, ToSocketAddrs};

pub enum MultiplayerAction {
    None,
    /// Yazilan adrese dogrudan baglan
    Join(SocketAddr),
    /// Oda koduyla relay uzerinden baglan (CGNAT arkasindaki host'a)
    JoinRoom(String),
    /// Adres gecersiz (mesaj)
    InvalidAddress(String),
    /// Suren baglanma girisimini iptal et
    CancelJoin,
    /// Yeni dunya ac ve paylas
    HostNewWorld,
    Back,
}

#[derive(PartialEq, Clone, Copy, Default)]
enum Field {
    #[default]
    None,
    Address,
    Relay,
}

#[derive(Default)]
pub struct MultiplayerMenu {
    address: String,
    editing: Field,
}

fn type_into(text: &mut String, typed: &[char]) {
    let allowed = |c: char| c.is_ascii_alphanumeric() || ".:-[]_/".contains(c);
    let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
    if ctrl && is_key_pressed(KeyCode::V) {
        if let Some(clip) = macroquad::miniquad::window::clipboard_get() {
            for c in clip.trim().chars().filter(|c| allowed(*c)) {
                if text.len() < 100 {
                    text.push(c);
                }
            }
        }
    }
    for c in typed {
        if !ctrl && allowed(*c) && text.len() < 100 {
            text.push(*c);
        }
    }
    if is_key_pressed(KeyCode::Backspace) {
        text.pop();
    }
}

impl MultiplayerMenu {
    /// Adres / oda kodu / relay yazimi. Ctrl+V ile yapistirilabilir.
    /// Relay alani degistiyse true doner (ayar kaydedilsin).
    pub fn handle_typing(&mut self, typed: &[char], relay: &mut String) -> bool {
        match self.editing {
            Field::Address => {
                type_into(&mut self.address, typed);
                false
            }
            Field::Relay => {
                let before = relay.clone();
                type_into(relay, typed);
                *relay != before
            }
            Field::None => false,
        }
    }

    /// Baglanti kuruldu: yazma kutusu kapansin
    pub fn stop_editing(&mut self) {
        self.editing = Field::None;
    }

    pub fn draw(
        &mut self,
        connecting: bool,
        status: &str,
        relay: &str,
        mouse: Vec2,
        clicked: bool,
    ) -> MultiplayerAction {
        let mut action = MultiplayerAction::None;
        let bw = 380.0f32;
        let bh = 56.0f32;
        let bx = (screen_width() - bw) / 2.0;
        let top = screen_height() / 2.0 - 170.0;
        centered_text("ÇOK OYUNCULU", top - 40.0, 48, WHITE);

        // --- Adres / oda kodu ---
        theme::shadow_text("Oda kodu ya da sunucu adresi", bx, top + 18.0, 22.0, UI_MUTED);
        let field_hover =
            mouse.x >= bx && mouse.x <= bx + bw && mouse.y >= top + 28.0 && mouse.y <= top + 76.0;
        theme::draw_field(bx, top + 28.0, bw, 48.0, self.editing == Field::Address, field_hover);
        theme::text(&self.address, bx + 12.0, top + 60.0, 24.0, WHITE);
        if clicked && field_hover {
            self.address.clear();
            self.editing = Field::Address;
        }
        if self.address.is_empty() && self.editing != Field::Address {
            theme::text("ör. K7P-2QX  ya da  85.105.1.2:5000", bx + 12.0, top + 60.0, 18.0, GRAY);
        }

        let join_label = if connecting {
            "Bağlanıyor... (iptal)"
        } else {
            "Dünyaya Katıl"
        };
        if button(join_label, bx, top + 92.0, bw, bh, mouse, clicked) {
            action = if connecting {
                MultiplayerAction::CancelJoin
            } else if let Some(code) = relay_proto::normalize_room_code(&self.address) {
                MultiplayerAction::JoinRoom(code)
            } else {
                match parse_address(&self.address) {
                    Ok(address) => MultiplayerAction::Join(address),
                    Err(error) => MultiplayerAction::InvalidAddress(error),
                }
            };
        } else if !connecting
            && button("Yeni Dünya Aç ve Paylaş", bx, top + 154.0, bw, bh, mouse, clicked)
        {
            action = MultiplayerAction::HostNewWorld;
        } else if button("Geri", bx, top + 216.0, bw, bh, mouse, clicked) {
            action = MultiplayerAction::Back;
        }

        // --- Relay sunucusu (CGNAT) ---
        let ry = top + 300.0;
        theme::shadow_text("Relay sunucusu", bx, ry, 18.0, UI_MUTED);
        let relay_hover =
            mouse.x >= bx && mouse.x <= bx + bw && mouse.y >= ry + 8.0 && mouse.y <= ry + 48.0;
        theme::draw_field(bx, ry + 8.0, bw, 40.0, self.editing == Field::Relay, relay_hover);
        theme::text(relay, bx + 12.0, ry + 35.0, 22.0, WHITE);
        if clicked && relay_hover {
            self.editing = Field::Relay;
        } else if clicked && !field_hover && self.editing == Field::Relay {
            self.editing = Field::None;
        }
        if relay.is_empty() && self.editing != Field::Relay {
            theme::text("boş = kapalı   (ör. 140.238.1.2:5100)", bx + 12.0, ry + 35.0, 17.0, GRAY);
        }

        if !status.is_empty() {
            theme::shadow_text(status, bx - 60.0, ry + 80.0, 20.0, theme::GOLD);
        }
        action
    }
}

/// "85.1.2.3", "85.1.2.3:5000", "[2001:db8::1]:5000", "ornek.playit.gg:12345"
/// gibi adresleri kabul eder (tunel servisleri alan adi verir).
pub fn parse_address(input: &str) -> Result<SocketAddr, String> {
    parse_address_with_port(input, protocol::DEFAULT_PORT)
}

/// Relay sunucusu adresi (port yazilmazsa 5100)
pub fn parse_relay_address(input: &str) -> Result<SocketAddr, String> {
    parse_address_with_port(input, relay_proto::DEFAULT_RELAY_PORT)
        .map_err(|e| format!("Relay sunucusu: {}", e))
}

fn parse_address_with_port(input: &str, default_port: u16) -> Result<SocketAddr, String> {
    let mut value = input.trim();
    for prefix in ["udp://", "http://", "https://"] {
        if let Some(rest) = value.strip_prefix(prefix) {
            value = rest;
        }
    }
    let value = value.trim_end_matches('/');
    if value.is_empty() {
        return Err("Adres boş olamaz".to_string());
    }
    if let Ok(addr) = value.parse::<SocketAddr>() {
        return Ok(addr);
    }
    if let Ok(ip) = value.parse::<std::net::IpAddr>() {
        return Ok(SocketAddr::new(ip, default_port));
    }
    let with_port = if value.contains(':') {
        value.to_string()
    } else {
        format!("{}:{}", value, default_port)
    };
    let resolved: Vec<SocketAddr> = with_port
        .to_socket_addrs()
        .map_err(|_| {
            "Adres bulunamadı (örnek: 85.105.1.2:5000 ya da ornek.playit.gg:12345)".to_string()
        })?
        .collect();
    // Host IPv4 dinliyor: once IPv4 sonucunu tercih et.
    resolved
        .iter()
        .find(|a| a.is_ipv4())
        .or_else(|| resolved.first())
        .copied()
        .ok_or_else(|| "Adres bulunamadı".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_parse() {
        assert_eq!(
            parse_address("85.1.2.3").unwrap().port(),
            protocol::DEFAULT_PORT
        );
        assert_eq!(parse_address("udp://85.1.2.3:7000/").unwrap().port(), 7000);
        assert!(parse_address("[2001:db8::1]:5000").unwrap().is_ipv6());
        assert!(parse_address("   ").is_err());
        assert_eq!(parse_relay_address("85.1.2.3").unwrap().port(), 5100);
    }
}
