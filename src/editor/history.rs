//! Geri al / yinele: her degisiklikten ONCEKI tuvalin kopyasi saklanir.
use super::canvas::NetCanvas;

/// En fazla bu kadar adim geri alinir
pub const UNDO_LIMIT: usize = 100;
/// Bellek siniri (N = 64'te bir kopya ~196 KB)
const BYTE_LIMIT: usize = 48 * 1024 * 1024;

#[derive(Default)]
pub struct History {
    undo: Vec<NetCanvas>,
    redo: Vec<NetCanvas>,
}

impl History {
    /// Degisiklikten once cagrilir: `before` geri alinabilir olur, yinele
    /// listesi silinir.
    pub fn push(&mut self, before: NetCanvas) {
        self.redo.clear();
        if self.undo.last() == Some(&before) {
            return;
        }
        self.undo.push(before);
        let mut bytes: usize = self.undo.iter().map(|c| c.px.len()).sum();
        while self.undo.len() > UNDO_LIMIT || (bytes > BYTE_LIMIT && self.undo.len() > 1) {
            bytes -= self.undo.remove(0).px.len();
        }
    }

    /// Son degisikligi geri alir: onceki tuvali dondurur, `current` yinelenebilir olur
    pub fn undo(&mut self, current: &NetCanvas) -> Option<NetCanvas> {
        let prev = self.undo.pop()?;
        self.redo.push(current.clone());
        Some(prev)
    }

    pub fn redo(&mut self, current: &NetCanvas) -> Option<NetCanvas> {
        let next = self.redo.pop()?;
        self.undo.push(current.clone());
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(v: u8) -> NetCanvas {
        let mut c = NetCanvas::new(2);
        c.set(2, 0, [v, v, v, 255]);
        c
    }

    #[test]
    fn undo_redo_walks_back_and_forth() {
        let mut h = History::default();
        assert!(!h.can_undo() && !h.can_redo());
        let mut cur = canvas(0);
        for v in 1..=3 {
            h.push(cur.clone());
            cur = canvas(v);
        }
        // 3 -> 2 -> 1 -> 0
        for want in [2, 1, 0] {
            cur = h.undo(&cur).unwrap();
            assert_eq!(cur, canvas(want));
        }
        assert!(h.undo(&cur).is_none());
        // 0 -> 1 -> 2
        cur = h.redo(&cur).unwrap();
        assert_eq!(cur, canvas(1));
        cur = h.redo(&cur).unwrap();
        assert_eq!(cur, canvas(2));
        // Yeni degisiklik yinele listesini siler
        h.push(cur.clone());
        cur = canvas(9);
        assert!(!h.can_redo());
        assert_eq!(h.undo(&cur), Some(canvas(2)));
    }

    #[test]
    fn limit_drops_oldest_steps() {
        let mut h = History::default();
        for v in 0..(UNDO_LIMIT + 20) {
            h.push(canvas((v % 250) as u8 + 1));
        }
        let mut n = 0;
        let mut cur = canvas(0);
        while let Some(prev) = h.undo(&cur) {
            cur = prev;
            n += 1;
        }
        assert_eq!(n, UNDO_LIMIT);
        h.clear();
        assert!(!h.can_undo() && !h.can_redo());
    }
}
