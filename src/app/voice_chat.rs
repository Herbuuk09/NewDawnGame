//! Sesli sohbetin oyun tarafi: P tusu, mikrofondan kare gonderme, gelen
//! karelerin uzakliga gore sesi. Asil is src/voice/ icinde.
use super::*;
use crate::voice::{distance_gain, MIN_DISTANCE_GAIN};

impl App {
    /// Konusan oyuncunun sesi: bize uzakligina gore (konumu bilinmiyorsa en kisik)
    pub(super) fn voice_gain(&self, id: u64) -> f32 {
        let me = self.game.player.pos;
        self.net
            .remotes
            .get(&id)
            .and_then(|r| r.feet())
            .map_or(MIN_DISTANCE_GAIN, |p| distance_gain(p.distance(me)))
    }

    /// Agdan gelen ses karesi (NetEvent::Voice)
    pub(super) fn receive_voice(&mut self, id: u64, seq: u32, data: &[u8]) {
        let gain = self.voice_gain(id);
        self.voice.receive(id, seq, data, gain, get_time());
    }

    /// Her kare: P ile mikrofon, hoparlor, kazanclar ve giden kareler
    pub(super) fn tick_voice(&mut self) {
        // P: yazi yazilirken (sohbet, envanter) degil; P bir harekete
        // atanmissa o hareket kazanir
        let p_bound = (0..8).any(|a| binding_key(&self.settings, a) == KeyCode::P);
        let can_press = self.state == State::Playing && self.game.in_game && !self.chat.open && !self.game.inventory_open;
        if can_press && is_key_pressed(KeyCode::P) {
            if p_bound {
                // Hareket kazanir; neden acilmadigi bir kez anlatilir
                self.voice.hint_p_bound();
            } else {
                self.voice.toggle_mic();
            }
        }
        if !self.game.in_game {
            self.voice.set_mic(false);
        }
        if self.net.session.is_some() {
            self.voice.ensure_output();
            self.voice.set_volume(self.settings.voice_volume / 100.0);
            let gains: Vec<(u64, f32)> = self.net.remotes.keys().map(|&id| (id, self.voice_gain(id))).collect();
            self.voice.update_speakers(&gains);
        } else {
            self.voice.stop_output();
        }
        // Mikrofon acikken biriken ses her zaman bosaltilir (oturum yoksa atilir)
        let frames = self.voice.poll(self.settings.mic_sensitivity);
        if let Some(session) = self.net.session.as_mut() {
            for (seq, data) in frames {
                session.send_voice(seq, data);
            }
        }
        while let Some(e) = self.voice.take_error() {
            self.chat.push(e);
        }
    }
}
