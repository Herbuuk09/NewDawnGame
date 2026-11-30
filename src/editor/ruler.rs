//! Cetvel cizgileri: acinimin ust ve sol kenarindaki olcek. Her piksel kisa
//! cizgi, her 4 ve 8 piksel daha uzun, hucre sinirlari (0, N, 2N ...) en
//! uzun ve numarali. Acinim cetvelin sifir noktasina dayalidir.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TickKind {
    Pixel,
    Four,
    Eight,
    Cell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    /// Cetvel uzerindeki piksel (0..=uzunluk)
    pub pos: u32,
    pub kind: TickKind,
    /// Hucre sinirlarinda yazilan sayi
    pub label: Option<u32>,
}

/// 0'dan `len`e (dahil) butun cizgiler; `cell` hucre boyu
pub fn ticks(len: u32, cell: u32) -> Vec<Tick> {
    let cell = cell.max(1);
    (0..=len)
        .map(|pos| {
            let kind = if pos % cell == 0 {
                TickKind::Cell
            } else if pos % 8 == 0 {
                TickKind::Eight
            } else if pos % 4 == 0 {
                TickKind::Four
            } else {
                TickKind::Pixel
            };
            Tick { pos, kind, label: (kind == TickKind::Cell).then_some(pos) }
        })
        .collect()
}

/// Cizginin boyu (cetvel kalinligina oran)
pub fn tick_length(kind: TickKind) -> f32 {
    match kind {
        TickKind::Pixel => 0.22,
        TickKind::Four => 0.40,
        TickKind::Eight => 0.58,
        TickKind::Cell => 1.0,
    }
}

/// Bu yakinlastirmada (bir pikselin ekrandaki boyu) cizgi cizilsin mi:
/// sik cizgiler birbirine yapismasin
pub fn tick_visible(kind: TickKind, px_size: f32) -> bool {
    match kind {
        TickKind::Pixel => px_size >= 4.0,
        TickKind::Four => px_size * 4.0 >= 6.0,
        TickKind::Eight => px_size * 8.0 >= 6.0,
        TickKind::Cell => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_mark_pixels_fours_eights_and_cells() {
        let t = ticks(48, 16);
        assert_eq!(t.len(), 49);
        assert!(t.iter().enumerate().all(|(i, k)| k.pos == i as u32));
        let kind = |p: usize| t[p].kind;
        assert_eq!(kind(0), TickKind::Cell);
        assert_eq!(kind(1), TickKind::Pixel);
        assert_eq!(kind(4), TickKind::Four);
        assert_eq!(kind(8), TickKind::Eight);
        assert_eq!(kind(12), TickKind::Four);
        assert_eq!(kind(16), TickKind::Cell);
        assert_eq!(kind(24), TickKind::Eight);
        assert_eq!(kind(48), TickKind::Cell);
        let labels: Vec<u32> = t.iter().filter_map(|k| k.label).collect();
        assert_eq!(labels, vec![0, 16, 32, 48]);
        // Sol cetvel: 4 hucre
        let left: Vec<u32> = ticks(64, 16).iter().filter_map(|k| k.label).collect();
        assert_eq!(left, vec![0, 16, 32, 48, 64]);
        // Hucre siniri her zaman en guclu cizgi
        assert!(TickKind::Cell > TickKind::Eight && TickKind::Eight > TickKind::Four && TickKind::Four > TickKind::Pixel);
        assert!(tick_length(TickKind::Cell) > tick_length(TickKind::Eight));
        assert!(tick_length(TickKind::Eight) > tick_length(TickKind::Four));
        assert!(tick_length(TickKind::Four) > tick_length(TickKind::Pixel));
    }

    #[test]
    fn dense_ticks_hide_when_zoomed_out() {
        assert!(tick_visible(TickKind::Pixel, 8.0));
        assert!(!tick_visible(TickKind::Pixel, 2.0));
        assert!(tick_visible(TickKind::Eight, 1.0));
        assert!(tick_visible(TickKind::Cell, 0.1));
        // Hucre boyu 32: 8'in kati olan 32 yine hucre sayilir
        let t = ticks(96, 32);
        assert_eq!(t[32].kind, TickKind::Cell);
        assert_eq!(t[40].kind, TickKind::Eight);
    }
}
