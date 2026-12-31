//! Ayarlar ekrani: goruntu, kontroller, resource pack, culling ve detay sekmeleri.
//! Ekran kendi durumunu (sekme, suruklenen surgu, tus atamasi) tutar; ana
//! donguye sadece yapilmasi gerekeni (`SettingsAction`) bildirir.
use crate::resource_packs::ResourcePack;
use crate::settings::Settings;
use crate::theme;
use crate::ui::{button, centered_text, hit, tooltip};
use macroquad::prelude::*;

mod tabs;

/// Sekmeler (sira = sekme numarasi)
pub const TAB_NAMES: [&str; 7] = [
    "Görüntü",
    "Kontroller",
    "Resource Packs",
    "Culling",
    "Detay",
    "Ses",
    "Işık",
];
pub const TAB_PACKS: usize = 2;
const TAB_CULLING: usize = 3;
pub const TAB_LIGHT: usize = 6;

/// Ayarlar ekraninin ana donguden istedigi is
pub enum SettingsAction {
    None,
    /// Geri (ayarlarin acildigi ekrana don)
    Back,
    /// Bu resource pack'i yukle
    SelectPack(usize),
}

#[derive(Default)]
pub struct SettingsScreen {
    pub tab: usize,
    /// Suruklenen surgu (0 = FPS, 1 = chunk, 2 = LOD, 3 = FOV, 4 = ses, 5 = mikrofon)
    pub dragging_slider: Option<usize>,
    /// Tus atamasi bekleyen eylem
    pub pending_binding: Option<usize>,
    /// Resource pack listesinin kaydirmasi
    pack_scroll: usize,
    /// Ipucu gecikmesi: farenin ustunde durdugu ayarin ipucu ve ne zamandan beri
    hover_tip: String,
    hover_since: f64,
}

/// Ipucunun gorunmesi icin farenin ayarin ustunde beklemesi gereken sure (sn)
const TOOLTIP_DELAY: f64 = 0.35;

/// Her ayarin ipucu (farenin ustune gelince kutuda gorunur). Oyun ici yazi,
/// Turkce harflerle; theme::renderable ile cizilebildigi test edilir.
pub mod tips {
    pub const VIEW_DISTANCE: &str = "Etrafında tam detaylı çizilen alanın yarıçapı, chunk cinsinden (1 chunk = 16 blok). \
        Yüksek değer daha uzağı gösterir ama FPS'i düşürür ve RAM kullanımını belirgin arttırır. \
        Launcher'da seçilen RAM bu değeri sınırlayabilir.";
    pub const LOD: &str = "LOD (detay seviyesi): tam detaylı alanın dışına düşük detaylı ek bir chunk halkası çizer. \
        Ufuk çok daha uzakta görünür; bu halka tam detaylı chunk'lardan çok daha ucuzdur. \
        Kapalıysa yalnızca chunk sayısı kadar alan çizilir.";
    pub const LOD_DISTANCE: &str = "Tam detaylı alanın dışına eklenen düşük detaylı chunk sayısı. \
        Uzaktaki dağ ve ormanları gösterir. Arttıkça RAM ve chunk hazırlama yükü biraz artar, \
        ama tam detaylı chunk eklemekten çok daha ucuzdur.";
    pub const LOD_DISTANCE_OFF: &str = "LOD mesafesi: tam detaylı alanın dışına eklenen düşük detaylı chunk sayısı. \
        LOD kapalı olduğu için şu an kullanılmıyor.";
    pub const ENTITY_DISTANCE: &str = "Canlıların gerçekten göründüğü alanın yarıçapı, blok cinsinden. Daha uzaktakiler gizli haritada yaşamaya devam eder. Yüksek değer FPS'yi düşürebilir.";
    pub const FPS_LIMIT: &str = "Saniyedeki en fazla kare sayısı. En sağa çekilince Sınırsız olur. \
        Düşük sınır ekran kartı ve işlemci yükünü, ısınmayı ve pil tüketimini azaltır.";
    pub const DISPLAY_MODE: &str = "Tam ekran: ekranı tamamen kaplar. \
        Pencereli tam ekran: ekranı kaplayan çerçevesiz pencere (Alt+Tab daha hızlı). \
        Çerçeveli pencere: boyutu değiştirilebilen normal pencere. Hemen uygulanır.";
    pub const RESOLUTION: &str = "Çerçeveli pencerede pencerenin boyutunu belirler. \
        Tam ekran modlarında 3B sahnenin çizildiği iç çözünürlüktür (Yerel = ekranın kendi çözünürlüğü): \
        düşük değer FPS'i arttırır ama görüntü bulanıklaşır.";
    pub const GRAPHICS_QUALITY: &str = "3B sahnenin iç çizim ölçeği. Performans: 0.75x (hızlı, biraz bulanık). \
        Dengeli: 1x. Kalite: 2x supersampling, pürüzsüz kenarlar ama ekran kartına çok ağır \
        (4K üstü ekranda 1.5x).";
    pub const ANTI_ALIASING: &str = "Kenar yumuşatma (AA): blok ve dağ kenarlarındaki merdiven görüntüsünü azaltır. \
        FXAA: çok hafif, kenarları biraz yumuşatır. \
        MSAA 2x / 4x / 8x: kenarları gerçekten pürüzsüzleştirir, dokuları bulanıklaştırmaz; \
        arttıkça ekran kartı yükü ve video belleği artar. Grafik kalitesi Kalite iken supersampling zaten kenarları \
        yumuşattığı için MSAA daha az örnekle aynı sonucu verir. Ekran kartı desteklemiyorsa desteklediği en yüksek değer kullanılır.";
    pub const MIPMAP: &str = "Mipmap: uzaktaki blokların dokularını küçültülmüş kopyalarından çizer. \
        Uzak arazideki kumlanma ve titreşimi giderir; ekran kartı yükünü arttırmaz, çoğu zaman azaltır. \
        Değer, kullanılan küçültme seviyesi sayısıdır (Maks: doku tek piksele inene kadar).";
    pub const VSYNC: &str = "Kare hızını monitörün yenileme hızına eşitler, ekran yırtılmasını önler; \
        biraz gecikme ekleyebilir. Değişiklik oyun yeniden başlatılınca uygulanır.";
    pub const GPU: &str = "Oyunun çalıştığı ekran kartı. Harici: güçlü kart. Dahili: işlemcinin içindeki kart, daha az pil harcar. \
        Değişince dünya kaydedilir, oyun kendini öteki kartla açıp aynı yerden sürer. \
        Çok oyunculuda oturum bitince uygulanır. Bilgisayarda tek kart varsa fark etmez.";
    pub const CULLING_TAB: &str = "Culling sekmesini açar: görünmeyen chunk ve yüzeylerin çizilmemesini \
        sağlayan ayarlar. Açık olanlar FPS'i arttırır.";
    pub const FRUSTUM: &str = "Kameranın görüş alanının dışında kalan chunk'ları çizmez. \
        Görüntüyü değiştirmez, FPS'i büyük ölçüde arttırır. Açık kalması önerilir.";
    pub const BACKFACE: &str = "Chunk'ların kameraya arkasını dönen yüzlerini çizmez (örn. tepenin arka yamacı). \
        Görüntüyü değiştirmez, ekran kartı yükünü azaltır.";
    pub const OCCLUSION: &str = "Deneysel. Dağ ve tepelerin arkasında tamamen gizli kalan chunk'ları çizmez. \
        Dağlık yerlerde FPS'i arttırabilir ama hesabı her karede biraz işlemci harcar.";
    pub const CHUNK_LOADING: &str = "Aynı anda hazırlanan chunk işi sayısı. Yüksek: dünya daha hızlı yüklenir \
        ama yüklenirken takılma olabilir. Düşük: oyun daha akıcı, uzak yerler daha geç gelir.";
    pub const PARTICLES: &str = "Blok kırılınca çıkan parçacıkları gösterir. Performansa etkisi çok azdır.";
    pub const LEAF_QUALITY: &str = "Uzaktaki (düşük detaylı) ağaçların yaprakları. Düşük: uzak ağaçlar yalnızca \
        gövde olarak çizilir, biraz daha hızlıdır. Yakındaki ağaçları etkilemez.";
    pub const WATER_QUALITY: &str = "Yüksek: su altında uzak yerler mavi suyun içinde kaybolur. Düşük: bu efekt kapanır. \
        Performansa etkisi yok denecek kadar azdır.";
    pub const FOV: &str = "Dikey görüş açısı (derece). Geniş açı ekranda daha çok alan gösterir, \
        kenarlarda görüntü daha çok gerilir. Koşarken biraz genişler.";
    pub const FONT: &str = "Oyundaki yazıların fontu. Tıklayınca sıradakine geçer. Bilgisayarındaki yaygın \
        fontlar ve oyun klasöründeki fonts klasörüne koyduğun .ttf dosyaları listelenir.";
    pub const PACK: &str = "Resource pack: blokların ve eşyaların dokuları. Tıklayınca bu paket yüklenir.";
    pub const VOICE_VOLUME: &str = "Sesli sohbette diğer oyuncuların ses seviyesi (yüzde). \
        Yakındakiler tam, uzaktakiler daha kısık duyulur ama hiçbir zaman tamamen susmaz.";
    pub const MIC_SENSITIVITY: &str = "Mikrofonun ne kadar kısık sesi konuşma sayacağı. Yüksek: fısıltı da gider. \
        Düşük: yalnızca yüksek sesle konuşunca gider; ortam gürültüsü gönderilmez.";
    /// Tus atamalari (sira = eylem numarasi)
    pub const BINDINGS: [&str; 9] = [
        "İleri yürür.",
        "Geri yürür.",
        "Sola yürür.",
        "Sağa yürür.",
        "Zıplar. Suda yukarı yüzer, uçarken yükselir.",
        "Eğilir: yavaş yürür ve kenardan düşmezsin. C ile birlikte basınca yere yatıp sürünür, yine basınca kalkar. Uçarken alçalır.",
        "İleri giderken basılı tutunca koşar; görüş açısı biraz genişler.",
        "Elindeki eşyadan birini yere atar. Basılı tutunca hızlıca birer birer atar. Ctrl ile basınca yığının tamamını atar.",
        "Baktığın fırını, sandığı ya da çalışma masasını açar; kapıyı açıp kapatır. Açık pencereyi kapatır.",
    ];
    pub const VIGNETTE: &str = "Ekranın kenarlarını karartır. 0 kapalı.";
    pub const SHADOWS: &str = "Güneş'in ve Ay'ın düşürdüğü yumuşak gölgeler; cisim yerden uzaklaştıkça gölgenin kenarı yumuşar. \
        Yüksek: daha keskin ayrıntı ve daha uzak gölge, ekran kartına daha ağır.";
    pub const AMBIENT_OCCLUSION: &str = "Ambient occlusion: köşeleri ve blokların birleştiği yerleri hafifçe karartır, derinlik hissi verir.";
    pub const VOLUMETRIC: &str = "Volumetrik ışık: bir ağacın, yapının ya da tepenin gölgesindeyken aralardan süzülen ışık huzmeleri. Güneş'e doğru bakınca belirginleşir.";
    pub const SUBSURFACE: &str = "Subsurface scattering: güneş ışığı karın içinde dağılır, kar yumuşak aydınlanır.";
    pub const ACES: &str = "ACES Filmic Tone Mapping: parlak yerler patlamaz, renkler film gibi yumuşak geçişli ve kontrastlı görünür.";
    pub const BLOOM: &str = "Bloom: meşale alevinin parlaklığı çevresine taşar, kamera gözünden görünür gibi.";
    pub const GLOW: &str = "Glow: meşalelerin çevresindeki havada sıcak bir ışık halesi oluşur.";
    pub const AUTO_EXPOSURE: &str = "Auto exposure: ekranda ne kadar ışık olduğu ölçülür, görüntünün parlaklığı ona göre ayarlanır. \
        Gökyüzüne bakınca kısılır, karanlık bir köşeye bakınca açılır.";
    pub const EYE_ADAPTATION: &str = "Eye adaptation: parlaklık bir anda değil, gözün alışması gibi yavaşça değişir. Auto exposure açıkken çalışır.";
    pub const LIGHT_ADAPTATION: &str = "Light adaptation: karanlıktan aydınlığa çıkınca gözün bir an kamaşır, sonra toparlar. \
        Eye adaptation açıkken çalışır.";
    pub const DARK_ADAPTATION: &str = "Dark adaptation: karanlığa girince önce az görürsün; gözün yaklaşık 20 saniyede alışır, renkler solar. \
        Eye adaptation açıkken çalışır.";
    pub const GLOBAL_ILLUMINATION: &str = "Global illumination: ışık bloklardan seker, çimenin yeşili ve kumun sarısı gölgedeki duvara vurur. \
        Voxel cone tracing ile hesaplanır.";
    pub const SSGI: &str = "SSGI: ekranda görünen yakın yüzeyler birbirini aydınlatır; canlılar ve eşyalar da ışık yansıtır.";
    pub const CONTACT_SHADOWS: &str = "Contact shadows: nesnelerin yere değdiği yerde ince ve keskin bir gölge oluşur, havada duruyor gibi görünmezler.";
    pub const VOLUMETRIC_FOG: &str = "Volumetrik sis: alçak yerlerde ince bir sis süzülür, güneş ve meşaleler sisi aydınlatır. Şafakta yoğunlaşır.";
    pub const SCATTERING: &str = "Atmospheric scattering: gökyüzünün rengi ışığın havada saçılmasıyla hesaplanır, uzak dağlar havanın rengine karışır.";
    pub const RAY_TRACING: &str = "Ray tracing: su, çevresindeki blokları, bulutları ve gökyüzünü yansıtır. Işınlar oyuncunun yaklaşık 60 blok çevresinde izlenir.";
    /// Her tus ipucunun sonuna eklenir
    pub const BINDING_HOW: &str = " Değiştirmek için tıkla, sonra yeni tuşa bas (ESC atanamaz).";

    /// Testler icin: butun sabit ipuclari
    #[cfg(test)]
    pub fn all() -> Vec<&'static str> {
        let mut v = vec![
            VIEW_DISTANCE, LOD, LOD_DISTANCE, LOD_DISTANCE_OFF, FPS_LIMIT, DISPLAY_MODE, RESOLUTION,
            GRAPHICS_QUALITY, ANTI_ALIASING, MIPMAP, VSYNC, GPU, CULLING_TAB, FRUSTUM, BACKFACE, OCCLUSION, CHUNK_LOADING,
            PARTICLES, LEAF_QUALITY, WATER_QUALITY, FOV, FONT, PACK, BINDING_HOW, VOICE_VOLUME,
            MIC_SENSITIVITY, VIGNETTE, SHADOWS, AMBIENT_OCCLUSION, VOLUMETRIC, SUBSURFACE, ACES, BLOOM, GLOW,
            AUTO_EXPOSURE, EYE_ADAPTATION, LIGHT_ADAPTATION, DARK_ADAPTATION,
            GLOBAL_ILLUMINATION, SSGI, CONTACT_SHADOWS, VOLUMETRIC_FOG, SCATTERING, RAY_TRACING,
        ];
        v.extend(BINDINGS);
        v
    }
}

/// Goruntu sekmesinin yerlesimi: (sol sutun x, sag sutun x, sutun genisligi)
fn display_columns() -> (f32, f32, f32) {
    let panel_w = 320.0;
    let panel_gap = 24.0;
    let left_x = (screen_width() - panel_w * 2.0 - panel_gap) / 2.0;
    (left_x, left_x + panel_w + panel_gap, panel_w)
}

/// Sekme iceriginin basladigi y
fn content_top() -> f32 {
    screen_height() / 2.0 - 130.0 + 55.0
}

/// Goruntu sekmesinin sag sutunundaki i. dugmenin y'si
fn right_row_y(i: f32) -> f32 {
    content_top() + i * 56.0
}

/// Olcum (--bench-shot settings): fare konumlanamaz; VSync dugmesinin
/// ustundeymis gibi yapilir (ipucu ekran goruntusunde gorunsun)
pub fn bench_hover_point() -> Vec2 {
    let (_, right_x, panel_w) = display_columns();
    vec2(right_x + panel_w * 0.5, right_row_y(3.0) + 24.0)
}

/// Farenin ustunde oldugu ayarin ipucu (cizim sirasinda toplanir)
#[derive(Default)]
struct Hover(Option<String>);

impl Hover {
    /// Fare (x, y, w, h) icindeyse bu ayarin ipucunu sec. Isabet testi
    /// widgets::hit ile ayni (dugme ve surgu de ayni kosulu kullanir).
    fn track(&mut self, mouse: Vec2, x: f32, y: f32, w: f32, h: f32, tip: &str) {
        if hit(mouse, x, y, w, h) {
            self.0 = Some(tip.to_string());
        }
    }
}

/// Ekranin ciziminde gereken disaridan bilgiler
pub struct SettingsView<'a> {
    pub packs: &'a [ResourcePack],
    pub selected_pack: usize,
    pub resolutions: &'a [(u32, u32)],
    /// Oyun ici (ESC menusunden) acildiysa arkada dunya gorunur
    pub over_world: bool,
}

impl SettingsScreen {
    /// Tus atamasi bekleniyorsa basilan tusu ata (ESC iptal etmez, yok sayar)
    pub fn capture_binding(&mut self, settings: &mut Settings) {
        let Some(action) = self.pending_binding else {
            return;
        };
        let Some(key) = get_last_key_pressed() else {
            return;
        };
        if key == KeyCode::Escape {
            return;
        }
        match action {
            0 => settings.forward = key,
            1 => settings.backward = key,
            2 => settings.left = key,
            3 => settings.right = key,
            4 => settings.jump = key,
            5 => settings.crouch = key,
            6 => settings.sprint = key,
            7 => settings.drop = key,
            8 => settings.interact = key,
            _ => {}
        }
        settings.request_save();
        self.pending_binding = None;
    }

    pub fn draw(
        &mut self,
        settings: &mut Settings,
        view: SettingsView,
        borderless_pending: &mut u32,
        mouse: Vec2,
        clicked: bool,
    ) -> SettingsAction {
        let mut action = SettingsAction::None;
        // Yazilar biriktirilip tek seferde cizilir (daha az cizim cagrisi ve
        // macroquad tamponu); ipucundan once bitirilir, ipucu her seyin ustunde kalsin.
        theme::begin_text_batch();
        let (packs, selected_pack_idx, resolution_list, show_world) = (
            view.packs,
            view.selected_pack,
            view.resolutions,
            view.over_world,
        );
        let bw = 380.0f32;
        let bx = (screen_width() - bw) / 2.0;
        let top = screen_height() / 2.0 - 130.0;
        let dim = Color::new(0.0, 0.0, 0.0, 0.6);
        if show_world {
            draw_rectangle(0.0, 0.0, screen_width(), screen_height(), dim);
        }
        centered_text("AYARLAR", top - 55.0, 48, WHITE);
        let tab_y = top - 5.0;
        let tab_gap = 10.0;
        let tabs = TAB_NAMES.len() as f32;
        let tab_w = ((screen_width() - 40.0 - tab_gap * (tabs - 1.0)) / tabs).min(170.0);
        let tab_x = (screen_width() - (tab_w * tabs + tab_gap * (tabs - 1.0))) / 2.0;
        for (i, label) in TAB_NAMES.iter().enumerate() {
            let x = tab_x + i as f32 * (tab_w + tab_gap);
            if theme::draw_tab_button(label, x, tab_y, tab_w, 44.0, mouse, clicked, self.tab == i) {
                self.tab = i;
            }
        }
        let content_y = content_top();
        let mut hover = Hover::default();
        match self.tab {
            0 => self.draw_display_tab(
                settings,
                resolution_list,
                borderless_pending,
                content_y,
                mouse,
                clicked,
                &mut hover,
            ),
            1 => self.draw_controls_tab(settings, content_y, mouse, clicked, &mut hover),
            3 => self.draw_culling_tab(settings, content_y, mouse, clicked, &mut hover),
            4 => self.draw_detail_tab(settings, content_y, mouse, clicked, &mut hover),
            5 => self.draw_voice_tab(settings, content_y, mouse, &mut hover),
            TAB_LIGHT => self.draw_light_tab(settings, content_y, mouse, clicked, &mut hover),
            _ => self.draw_packs_tab(
                packs,
                selected_pack_idx,
                content_y,
                mouse,
                clicked,
                &mut hover,
                &mut action,
            ),
        }
        if button("Geri", bx, screen_height() - 82.0, bw, 52.0, mouse, clicked) {
            action = SettingsAction::Back;
        }
        theme::end_text_batch();
        // Ipucu en sonda: her seyin ustunde. Surgu suruklenirken ya da tus
        // beklenirken gosterilmez.
        let tip = hover
            .0
            .filter(|_| self.dragging_slider.is_none() && self.pending_binding.is_none());
        match tip {
            Some(tip) => {
                let now = get_time();
                if tip != self.hover_tip {
                    self.hover_tip = tip;
                    self.hover_since = now;
                }
                if now - self.hover_since >= TOOLTIP_DELAY {
                    tooltip(&self.hover_tip, mouse);
                }
            }
            None => self.hover_tip.clear(),
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::tips;

    #[test]
    fn every_tooltip_is_non_empty_and_renderable() {
        let all = tips::all();
        assert_eq!(all.len(), 53);
        for tip in all {
            assert!(!tip.trim().is_empty());
            // Her harf oyun fontunda olmali (yoksa kutu cizilir)
            assert!(crate::theme::renderable(tip), "fontta olmayan harf: {}", tip);
        }
        for name in super::TAB_NAMES {
            assert!(crate::theme::renderable(name), "{}", name);
        }
    }
}
