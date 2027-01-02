//! Olcum modunda (bench.rs) islemcinin ve ekran kartinin her asamaya
//! harcadigi sure. Kare arka arkaya parcalara bolunur: `mark` bir oncekini kapatip yenisini acar.
//! Oyunda kapalidir.
use macroquad::miniquad::gl::*;
use macroquad::prelude::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::Instant;

const GL_TIME_ELAPSED: u32 = 0x88BF;

type Stage = (&'static str, Vec<f64>, Vec<f64>);

#[derive(Default)]
struct Clock {
    free: Vec<u32>,
    /// Sonucu beklenen kareler: (sorgu, gecis)
    asked: VecDeque<Vec<(u32, &'static str)>>,
    open: Vec<(u32, &'static str)>,
    /// Acik asamanin basladigi an
    since: Option<Instant>,
    /// Bu karede asama basina islemci ms
    cpu: Vec<(&'static str, f64)>,
    /// Asama basina her karenin ms'i (islemci, ekran karti), ilk gorulme sirasiyla
    totals: Vec<Stage>,
    frames: u32,
}

impl Clock {
    /// Acik asamayi kapatir, yenisinin saatini baslatir
    fn lap(&mut self) {
        let now = Instant::now();
        if let (Some(t), Some(&(_, name))) = (self.since, self.open.last()) {
            self.cpu.push((name, now.duration_since(t).as_secs_f64() * 1e3));
        }
        self.since = Some(now);
    }

    fn total(&mut self, name: &'static str) -> &mut Stage {
        let i = self.totals.iter().position(|t| t.0 == name).unwrap_or_else(|| {
            self.totals.push((name, Vec::new(), Vec::new()));
            self.totals.len() - 1
        });
        &mut self.totals[i]
    }
}

thread_local! {
    static CLOCK: RefCell<Option<Clock>> = const { RefCell::new(None) };
}

pub fn enable() {
    CLOCK.with(|c| *c.borrow_mut() = Some(Clock::default()));
}

/// Buradan sonraki cizimler `name` gecisine yazilir
pub fn mark(name: &'static str) {
    CLOCK.with(|c| {
        let mut c = c.borrow_mut();
        let Some(c) = c.as_mut() else {
            return;
        };
        unsafe { get_internal_gl() }.flush();
        c.lap();
        unsafe {
            if !c.open.is_empty() {
                glEndQuery(GL_TIME_ELAPSED);
            }
            let q = c.free.pop().unwrap_or_else(|| {
                let mut q = 0;
                glGenQueries(1, &mut q);
                q
            });
            glBeginQuery(GL_TIME_ELAPSED, q);
            c.open.push((q, name));
        }
    });
}

/// Kare sonu. `count`: bu karenin sonucu toplama girer (isinma girmez)
pub fn finish(count: bool) {
    CLOCK.with(|c| {
        let mut c = c.borrow_mut();
        let Some(c) = c.as_mut().filter(|c| !c.open.is_empty()) else {
            return;
        };
        unsafe { get_internal_gl() }.flush();
        c.lap();
        c.since = None;
        unsafe { glEndQuery(GL_TIME_ELAPSED) };
        let cpu = std::mem::take(&mut c.cpu);
        for (name, ms) in cpu.into_iter().filter(|_| count) {
            c.total(name).1.push(ms);
        }
        let mut frame = std::mem::take(&mut c.open);
        if !count {
            frame.iter_mut().for_each(|f| f.1 = "");
        }
        c.asked.push_back(frame);
        // Bitmemis sonuc islemciyi bekletirdi: dort kare geriden okunur
        while c.asked.len() > 4 {
            let Some(frame) = c.asked.pop_front() else {
                return;
            };
            c.frames += frame.first().is_some_and(|f| !f.1.is_empty()) as u32;
            for (q, name) in frame {
                let mut ns = 0;
                unsafe { glGetQueryObjectiv(q, GL_QUERY_RESULT, &mut ns) };
                c.free.push(q);
                if name.is_empty() {
                    continue;
                }
                let ms = ns as f64 / 1e6;
                c.total(name).2.push(ms);
            }
        }
    });
}

/// (asama, kare basina islemci ve ekran karti ms). Ortanca alinir: araya giren
/// baska bir program (tarayici, masaustu) tek tuk kareyi cok uzatir.
pub fn averages() -> Vec<(&'static str, f64, f64)> {
    CLOCK.with(|c| {
        let c = c.borrow();
        c.as_ref().map_or_else(Vec::new, |c| {
            let n = c.frames.max(1) as f64;
            // Her karede calismayan asama, calistigi kare kadar sayilir
            let typical = |v: &[f64]| {
                let mut v = v.to_vec();
                v.sort_by(f64::total_cmp);
                v.get(v.len() / 2).map_or(0.0, |m| m * (v.len() as f64 / n).min(1.0))
            };
            c.totals.iter().map(|t| (t.0, typical(&t.1), typical(&t.2))).collect()
        })
    })
}
