# New Dawn — Geliştirici Rehberi

Oyunu geliştirirken "bu nerede, bunu eklemek için nelere dokunmalıyım?" sorusunun cevabı.
Oyuncular için olan rehberler ayrı: [mods/README.txt](mods/README.txt) ve [ResourcePack/README.txt](ResourcePack/README.txt).

---

## 1. Önce şunu sor: bunu mod olarak yapabilir miyim?

Yeni bir şey eklemenin üç katmanı var. **En hafif olanı seç:**

| Ne ekliyorsun? | Nerede | Derleme gerekir mi? |
|---|---|---|
| Doku (blok görünümü) | `ResourcePack/<paket>/` | Hayır |
| Yeni blok, eşya, tarif, maden, komut, olay davranışı | `mods/<mod>/` (mod.json + main.rhai) | Hayır: Modlar → "Yeniden Yükle" ya da oyunda `/reload` |
| Yeni sistem (yeni ekran, yeni mekanik, ağ, render, mod API'sine yeni yetenek) | `src/` (Rust) | Evet |

Bir fikri önce mod olarak denemek çok hızlıdır. Tutarsa ve "oyunun parçası olmalı" dersen sonra Rust'a taşırsın.
Mod sisteminin yapamadığı bir şey lazımsa, çoğu zaman doğru çözüm **mod API'sine o yeteneği eklemektir** (bkz. 4.4); böylece hem sen hem oyuncular kullanır.

---

## 2. Derleme, test, sürüm

| İş | Komut |
|---|---|
| Hızlı derleme (deneme) | `cargo build` |
| Oyunu çalıştır | `cargo run --bin new_dawn` |
| Testler | `cargo test --bin new_dawn` |
| Dağıtım derlemesi | `build.bat` |

- `build.bat`, `Cargo.toml`'daki `version` değerini okur ve oyunu `versions\<sürüm>\NewDawn.exe` olarak kopyalar. Launcher, NewDawnLauncher.exe ve relay sunucusu NewDawnRelay.exe de kök klasöre kopyalanır.
- **Yeni sürüm** çıkarmak için `Cargo.toml`'da `version`'ı artır (ör. `0.4.0-pre-alpha`; oyunda "Pre-Alpha v0.4.0" görünür) ve [SURUM_NOTLARI.txt](SURUM_NOTLARI.txt)'nin en üstüne o sürümün yeniliklerini, düzeltmelerini ve performans değişikliklerini yaz. Eski sürümler `versions\` içinde kalır ve launcher'dan seçilebilir.
- **Derleme çıktıları (`target`) oyun klasöründe değil**, `%LOCALAPPDATA%\NewDawnBuild\target` içinde ([.cargo/config.toml](.cargo/config.toml) ve `build.bat` ayarlıyor). Yer kaplarsa o klasörü silebilirsin; sadece sonraki derleme baştan yapılır.
- `cargo run` ile açılan oyun `mods`, `ResourcePack`, `saves` ve `ayarlar.txt`'yi proje klasöründe arar (`NEWDAWN_DEV_DIR`, bkz. [src/paths.rs](src/paths.rs)). Dağıtılan oyun bundan etkilenmez.
- Örnek mod [src/ornek_mod/](src/ornek_mod/) içinde ve sadece testte kullanılıyor (`scripting::tests::example_mod_gunes_madeni_works`); `mods/` klasörüne kopyalanmaz. Mod API'sini değiştirirsen bu test seni uyarır.

---

## 3. Proje haritası

### Çekirdek
| Dosya | Görevi |
|---|---|
| [src/main.rs](src/main.rs) | Modüller, sabitler, `State` (hangi ekrandayız) ve 10 satırlık ana döngü |
| [src/app/mod.rs](src/app/mod.rs) | Oyunun bütün durumu (`Game`, `Net`, `Gfx`, `Menus`) ve **her karede sırayla çalışan aşamalar** (`App::frame`) |
| [src/app/input.rs](src/app/input.rs) | Kare başı, kısayollar, sohbet ve komutlar, ESC |
| [src/app/loading.rs](src/app/loading.rs) | Yeni / kayıtlı dünyaya giriş, yükleme ekranı |
| [src/app/net.rs](src/app/net.rs) | Çok oyunculu ağ olayları, host açma |
| [src/app/gameplay.rs](src/app/gameplay.rs) | Oyuncu simülasyonu, ölüm (`on_death`), otomatik kayıt, envanter ve fırın ekranı, chunk akışı |
| [src/app/interact.rs](src/app/interact.rs) | Nişan alma, blok kırma/koyma, oyuncunun içine blok koyma kontrolü |
| [src/app/scripts.rs](src/app/scripts.rs) | Mod betiklerini çalıştırma (`run_scripts`) ve isteklerini uygulama (`apply_mod_actions`) |
| [src/app/items.rs](src/app/items.rs) | Tek eşya düşürme yolu (`spawn_drop`, `ItemSink`), yerdeki eşyaların toplanması |
| [src/app/draw.rs](src/app/draw.rs) | 3B dünya ve ekran efektleri |
| [src/app/screens.rs](src/app/screens.rs) | Arayüz ve menü eylemleri |
| [src/blocks.rs](src/blocks.rs) | Oyunun kendi blok/eşya numaraları (`STONE`, `COAL`...), adları, düz renkleri, hotbar |
| [src/world/](src/world/) | Dünya. `mod.rs`: ortak sabitler ve dışa açılan liste · `terrain.rs`: arazi/biyom/ağaç üretimi, doğma noktası · `store.rs`: `World`, `Chunk`, `Region`, RLE · `mesh.rs`: tam detay greedy mesh · `lod.rs`: LOD ve bölge mesh'leri · `jobs.rs`: arka plan işleri, alan yükleme · `stream.rs`: chunk akışı (`ChunkWorker`) · `cull.rs`: occlusion · `physics.rs`: çarpışma, raycast |
| [src/render.rs](src/render.rs) | Çizim, doku atlası, gölgelendirme |
| [src/player.rs](src/player.rs) | Hareket, fizik, çarpışma |
| [src/survival/](src/survival/) | Hayatta kalma. `mod.rs`: eşya özellikleri, kırma süreleri, yakıtlar, tarifler, fırın, can ve ölüm · `inventory.rs`: `Inventory`, `Stack`, yuva işlemleri · `items.rs`: yerdeki eşyalar (`DroppedItems`) |
| [src/daytime.rs](src/daytime.rs) | Gün/gece |
| [src/saves.rs](src/saves.rs) | Dünya kaydetme/yükleme |
| [src/settings.rs](src/settings.rs) | `ayarlar.txt` okuma/yazma |
| [src/paths.rs](src/paths.rs) | Oyun klasörü, launcher argümanları |

### İçerik sistemleri (oyuncuların dokunduğu)
| Dosya | Görevi |
|---|---|
| [src/mods.rs](src/mods.rs) | `mods/*/mod.json` okur, blok/eşya numarası dağıtır (`mod_ids.json`), tarifler, maden üretimi |
| [src/scripting.rs](src/scripting.rs) | Rhai betik motoru. `register_api` = betiklerin çağırabildiği fonksiyonlar; `ScriptHost::on_*` = olaylar |
| [src/resource_packs.rs](src/resource_packs.rs) | `ResourcePack/*/pack.json` okur, dokuları yükler, mod bloklarının dokularını çözer |

### Arayüz
| Dosya | Görevi |
|---|---|
| [src/theme.rs](src/theme.rs) | **Görünümün kalbi:** renkler (`ORANGE`, `GOLD`, `MAROON`...), arka plan, logo, buton/panel/alan çizimi |
| [src/ui/widgets.rs](src/ui/widgets.rs) | Hazır parçalar: `button`, `ui_button`, `text_field`, `slider`, `progress_bar`, `panel`, `centered_text` |
| [src/ui/hud.rs](src/ui/hud.rs) | Oyun içi ekran: kalpler, hotbar, nişangah |
| [src/ui/inventory/](src/ui/inventory/) | Envanter ve fırın ekranı. `mod.rs`: çizim ve 3B karakter önizlemesi · `layout.rs`: yerleşim ve tıklama hesabı |
| [src/ui/icons.rs](src/ui/icons.rs) | Eşya simgeleri (doku yoksa çizilen glifler) |
| [src/screens/](src/screens/) | Menüler: `main_menu`, `world_select`, `world_create`, `settings/` (`mod.rs` ekran ve ipucu kutuları, `tabs.rs` her sekme ayrı fonksiyon), `pause`, `multiplayer`, `mods`, `map` |
| [src/chat.rs](src/chat.rs) | Sohbet kutusu ve `/komut`'lar |
| [src/diagnostics.rs](src/diagnostics.rs) | F3 ekranı |

### Ağ
| Dosya | Görevi |
|---|---|
| [src/protocol.rs](src/protocol.rs) | Ağ mesajları (`Msg`) ve `PROTOCOL_ID`. Oyun ve dedicated sunucu ortak kullanır |
| [src/multiplayer/](src/multiplayer/) | `mod.rs`: oturum API'si (`MultiplayerSession`, `NetEvent`) · `host.rs`: host tarafı mesaj işleme ve doğrulama · `client.rs`: istemci tarafı · `tests.rs`: iki/üç oturumlu testler (`replication_matrix`) |
| [src/transport.rs](src/transport.rs) | Netcode + P2P delik açma + relay |
| [src/relay_proto.rs](src/relay_proto.rs), [src/relay_server.rs](src/relay_server.rs) | Oda kodu / relay sunucusu |
| [src/nat.rs](src/nat.rs) | UPnP ile modemde port açma |
| [src/voice/](src/voice/) | Sesli sohbet (bkz. 4.9). `codec.rs` IMA ADPCM · `dsp.rs` örnekleme hızı dönüştürücü, ses kapısı · `jitter.rs` titreme tamponu · `mixer.rs` karıştırıcı · `io.rs` cpal mikrofon / hoparlör · oyun tarafı [src/app/voice_chat.rs](src/app/voice_chat.rs) |
| [src/bin/](src/bin/) | `new_dawn_server` (dedicated), `new_dawn_relay`, `new_dawn_launcher` |

---

## 4. Sık yapılan işler — kontrol listeleri

### 4.1 Yeni bir ekran / menü eklemek

Bütün ekranlar aynı kalıbı izler: **ekran çizer ve bir `Action` döndürür, [src/app/screens.rs](src/app/screens.rs) o eylemi uygular.** Ekran oyunun durumunu kendisi değiştirmez.

1. `src/screens/benim_ekran.rs` oluştur:
   ```rust
   use crate::ui::{button, centered_text};
   use macroquad::prelude::*;

   pub enum BenimAction { None, Geri }

   #[derive(Default)]
   pub struct BenimEkran { /* ekranın kendi durumu: yazılan metin, seçili sekme... */ }

   impl BenimEkran {
       pub fn draw(&mut self, mouse: Vec2, clicked: bool) -> BenimAction {
           centered_text("BENIM EKRAN", 120.0, 48, WHITE);
           let x = (screen_width() - 380.0) / 2.0;
           if button("Geri", x, 300.0, 380.0, 56.0, mouse, clicked) {
               return BenimAction::Geri;
           }
           BenimAction::None
       }
   }
   ```
2. [src/screens/mod.rs](src/screens/mod.rs) içine `pub mod benim_ekran;` ekle.
3. [src/main.rs](src/main.rs): `enum State`'e `BenimEkran` ekle. [src/app/mod.rs](src/app/mod.rs): ekran nesnesini `Menus`'e ekle (`App::new` içinde oluştur). [src/app/screens.rs](src/app/screens.rs): `draw_screens` içindeki `match self.state`'e `State::BenimEkran => match self.menus.benim.draw(mouse, clicked) { ... }` ekle.
4. Ekrana nereden gidileceğini bağla: örneğin ana menüye bir buton ([src/screens/main_menu.rs](src/screens/main_menu.rs)) → yeni bir `MainMenuAction` → screens.rs'de `self.state = State::BenimEkran`.
5. Yazı girilen bir ekransa, `f.typed` karakterlerini [src/app/input.rs](src/app/input.rs)'de ekrana ilet (bkz. `net.menu.handle_typing`).

**Kurallar:**
- Oyuncunun gördüğü metinler **düzgün Türkçe** yazılır (ç, ş, ğ, ı, İ, ö, ü dahil: "Dünyaya Katıl"). Kod adları, yorumlar, dosya adları, kayıt / ağ anahtarları ve komut adları (`/time`, `/pvp`) ASCII kalır. Blok / eşya adını değiştirmek sadece görünen adı değiştirir; kayıtlarda saklanan numaraları ve `VANILLA_NAMES` anahtarlarını değiştirme.
- **Yazıyı hep merkezi API ile çiz / ölç**, `draw_text` / `measure_text`'i doğrudan çağırma (macroquad'ın kendi fontu Türkçe harfleri çizemez):
  - `theme::text(s, x, y, boyut, renk)` — `y` yazının alt çizgisi (baseline), eski `draw_text` gibi
  - `theme::shadow_text` / `centered_shadow_text` / `centered_text` — gölgeli / ortalı
  - `theme::measure(s, boyut)` (genişlik, yükseklik, baseline üstü), `theme::text_width`, `theme::cap_height`, `theme::fit_text(s, max_genişlik, boyut)` (sığmazsa "...")
  - `theme::has_glyph(c)` / `theme::renderable(s)` — font bu harfi çizebiliyor mu (yazı kutusu süzgeçleri bunu kullanır)

  Font Pixelify Sans'tır (SIL OFL 1.1, `assets/fonts/`, exe'ye gömülü). Boyutlar eski fontla ayarlıydı: `theme::FONT_SCALE` (0.85) ile çevrilir, 20/30/40 px'e yakın boylar o katlara yapışır (keskin piksel). Yeni yazıların fontta olup olmadığını `theme` testi (`every_ui_string_in_sources_is_renderable`) bütün kaynak koddaki stringleri tarayarak denetler.
- Yazı kutusuna Türkçe harf yazılabilsin: ad kutuları `screens::name_char_allowed`, sohbet `theme::has_glyph` ile süzer. Dünya klasörü adı ASCII kalır (`saves::safe_folder`: "Dünya" → `Dunya`), ekranda gösterilen ad değişmez. Oyuncu adında `protocol::is_name_char` (ASCII + Türkçe harfler, `_`, `-`) geçerlidir; launcher da aynı kuralı kullanır.
- Renkleri elle yazma; `theme::GOLD`, `UI_MUTED` gibi sabitleri kullan. Böylece görünümü tek yerden değiştirebilirsin.
- Konumları `screen_width()` / `screen_height()`'a göre hesapla; pencere boyutu değişebilir.

### 4.2 Arayüzün görünümünü değiştirmek
| İstediğin | Dosya |
|---|---|
| Renk paleti | [src/theme.rs](src/theme.rs) başındaki sabitler |
| Buton, panel, yazı kutusu şekli | `theme::draw_button`, `draw_panel`, `draw_field` (kodla çizim; paket dokusu varsa o çizilir) |
| Arayüz dokuları (resource pack `ui/`) | Parçaların listesi, 9 dilim kenarları ve yedek parçaları `theme::UI_PARTS`'ta; paket yazarları için açıklama [ResourcePack/README.txt](ResourcePack/README.txt) |
| Font / yazı boyu | `theme::text` ve `theme::FONT_SCALE`, font dosyası `assets/fonts/` (bkz. 4.1) |
| Menü arka planı | `theme::draw_backdrop` |
| Logo | `assets/logo.png` (exe'ye gömülüdür, değiştirince yeniden derle) |
| Pencere/exe ikonu | `assets/icon.ico` ve `assets/icon_*.rgba` |
| Oyun içi gösterge (kalp, hotbar) | [src/ui/hud.rs](src/ui/hud.rs) |
| Envanter düzeni | [src/ui/inventory/layout.rs](src/ui/inventory/layout.rs) (yerleşim), [src/ui/inventory/mod.rs](src/ui/inventory/mod.rs) (çizim) |

### 4.3 Oyunun kendisine yeni bir blok eklemek (mod değil)
Önce gerçekten mod olarak yapılamayacağından emin ol (bkz. bölüm 1). Kömür bloğu (`COAL_BLOCK`) iyi bir örnektir; aşağıdaki her yerde onun satırını kopyala:

1. [src/blocks.rs](src/blocks.rs): yeni sabit (`pub const YENI: u8 = 14;` — 0..31 oyunun, **32..99 modların**, 100+ eşyaların), `face_color`, `block_name`, istersen `HOTBAR`.
2. [src/survival/mod.rs](src/survival/mod.rs): kırma süresi (`COAL_BLOCK => if pick {...}`), kazma gerekip gerekmediği (`needs_pick`), yakıt süresi, `known_item`.
3. [src/mods.rs](src/mods.rs): `VANILLA_NAMES`'e `("yeni", YENI)` (dizinin boyutunu da artır), `VANILLA_ATLAS`'a numara, tarif varsa `VANILLA_RECIPES`.
4. [src/resource_packs.rs](src/resource_packs.rs): `block_key` ve `load_pack_textures` içindeki liste.
5. `ResourcePack/Default/blocks/yeni.png` ve `ResourcePack/Default/pack.json`.
6. [src/ui/icons.rs](src/ui/icons.rs): envanter simgesi.
7. [src/protocol.rs](src/protocol.rs): `valid_block_id`'ye ekle ve **`PROTOCOL_ID`'yi değiştir** (eski sürümle bağlanmaya çalışan biri yanlış blok görmesin).
8. Oyuncu rehberlerindeki ad listeleri: [mods/README.txt](mods/README.txt) ("Oyunun kendileri") ve [ResourcePack/README.txt](ResourcePack/README.txt).
9. `cargo test`.

### 4.4 Mod API'sine yeni bir fonksiyon eklemek (oyuncuların betikleri için)
Örnek: betiklerin hava durumunu değiştirebilmesi.

1. [src/scripting.rs](src/scripting.rs) → `register_api` içine `engine.register_fn("ad", |...| { ... });`.
2. Sadece **okuyan** bir fonksiyonsa (bilgi döndürür), değeri `Ctx`'ten oku. Gerekirse `GameView`'a alan ekle ve `App::run_scripts`'te ([src/app/scripts.rs](src/app/scripts.rs)) doldur.
3. Oyunu **değiştiren** bir fonksiyonsa doğrudan değiştirme: `ModAction`'a yeni bir değer ekle, fonksiyonda `push(ModAction::...)` yap ve [src/app/scripts.rs](src/app/scripts.rs) içindeki `App::apply_mod_actions`'ta uygula. (Betik çalışırken dünya ödünç alınmış durumda; değişiklikler çağrı bitince uygulanır.)
4. Girdileri sınırla (`clamp`), çünkü oyuncu betikleri her değeri gönderebilir.
5. [mods/README.txt](mods/README.txt) içindeki fonksiyon listesine ekle.
6. `scripting.rs` testlerine bir satır ekle.

Yeni bir **olay** (örneğin `on_death`) için: `ScriptHost`'a `pub fn on_death(...)` ekle (`on_place` gibi `self.call("on_death", ...)`), olayın olduğu aşamada `self.run_scripts(look, |s, view| s.on_death(view))` ile çağır (bkz. `on_place` / `on_break` çağrıları: [src/app/interact.rs](src/app/interact.rs)), README'ye yaz.

### 4.5 mod.json'a yeni bir alan eklemek
[src/mods.rs](src/mods.rs): `BlockJson` / `ItemJson`'a alanı ekle (varsayılanıyla birlikte `Default`'a da), `BlockDef` / `ItemDef`'e taşı, kullanıldığı yerde oku. Eski modlar bozulmasın diye alan **her zaman isteğe bağlı** olmalı. README'ye yaz.

### 4.6 Resource pack'lere yeni bir şey açmak (ör. eşya dokuları, arayüz)
[src/resource_packs.rs](src/resource_packs.rs): `PackManifest`'e alan ekle (`#[serde(default)]` ile; eski paketler bozulmasın), `load_pack_textures`'da yükle ve her zaman **Default pakete geri düş**. README'ye yaz. Paket biçimi köklü değişirse `format`'ı artır.

Yeni bir **arayüz parçası** (dokulu buton, çerçeve...) için: `theme::UI_PARTS`'a `PartSpec` ekle (anahtar, 9 dilim kenarları, yoksa bakılacak üst parça), çizen yerde `theme::draw_skin("anahtar", ...)` çağır ve `false` dönerse kodla çiz. Resmi `ResourcePack/Default/ui/` altına koy, [ResourcePack/README.txt](ResourcePack/README.txt)'deki arayüz listesine yaz.

### 4.7 Yeni bir ağ mesajı
Ağda iki tür bilgi var:
- **Durum (`PlayerState`)**: her oyuncunun sürekli değişen hâli (konum, bakış, çömelme, uçma, eldeki eşya, kol vuruşu sayacı `swing_seq`, ölü mü). 20 Hz, güvenilmez kanaldan gider; paket kaybolursa bir sonraki düzeltir. Gönderen: [src/app/net.rs](src/app/net.rs) `local_state` / `send_player_state`. Alan: `RemotePlayer::apply_state` → `RemoteAvatar::apply_state` ([src/character.rs](src/character.rs)). Tek seferlik görsel olaylar da sayaç olarak buraya girebilir (`swing_seq` değişince bir vuruş oynatılır).
- **Olay (`Msg`; uygulamaya `NetEvent` olarak gelir)**: bir kez olan ve kaybolmaması gereken şeyler (blok, sohbet, `System` satırı, ölüm `Died` — ölünce envanterin tamamı da bu tek mesajla gider ve host'ta yere saçılır —, görünüm `Skin`, yerdeki eşyalar `DropRequest/ItemSpawn/PickupRequest/PickupGranted/ItemRemove`, `Disconnect`). Güvenilir kanaldan gider.

Yerdeki eşyalar **host-yetkili**: kimse eşyayı kendisi yaratmaz. Bütün düşürmeler `spawn_drop` ([src/app/items.rs](src/app/items.rs)) üzerinden geçer; çok oyunculuda istek host'a gider ve eşya herkeste (atan dahil) `ItemSpawn` gelince doğar. Toplama `request_pickup` ile istenir, envantere `PickupGranted` gelince girer. Sistem satırlarını (ölüm, katıldı/ayrıldı) host yazar; oyuncu taklit edemez.

Adımlar:
1. [src/protocol.rs](src/protocol.rs): `Msg`'ye ekle (yeni alanlar `#[serde(default)]`), doğrulama fonksiyonunu buraya yaz (sunucu da kullanır), **`PROTOCOL_ID`'yi değiştir**.
2. [src/multiplayer/host.rs](src/multiplayer/host.rs) (istemci tarafı: [client.rs](src/multiplayer/client.rs)): host tarafında **doğrula** (istemciden gelen hiçbir şeye güvenme: uzaklık, numara, uzunluk, sıklık `RateLimiter`), sonra dağıt; istemci tarafında `NetEvent`'e çevir. Host'un kendi eylemi de aynı olayı `local_events` ile kendine üretmeli (host ve istemci aynı kod yolu).
3. [src/bin/new_dawn_server.rs](src/bin/new_dawn_server.rs): dedicated sunucuda da işle.
4. [src/app/net.rs](src/app/net.rs) içindeki `apply_network_event`'te uygula.
5. [src/multiplayer/tests.rs](src/multiplayer/tests.rs) → `replication_matrix` testine satır ekle.

### 4.8 Çok oyunculu kontrol listesi (her yeni özellik için)
Yeni bir özellik (görünen bir şey, eşya, blok davranışı, animasyon...) eklerken şunları yanıtla:
- **Diğer oyuncular bunu görüyor mu?** Sadece senin ekranında değişen bir şeyse diğerleri farklı bir oyun görür (geçmişte: düşen eşyalar, görünüm, vuruş, çömelme, ölüm mesajı hep böyle kaçtı).
- **Kim yetkili (host)?** İki oyuncu aynı anda yaparsa ne olur (aynı eşyayı ikisi de toplar mı)? Sonucu host'a karar verdir; istemci isteyip cevabı bekler.
- **Durum alanı mı (`PlayerState`) yoksa olay mı (event)?** Sürekli değişen ve kaybolması önemsiz olan → durum; bir kez olan ve kaybolmaması gereken → olay.
- **Doğrulama?** Host istemciden geleni kontrol ediyor mu (uzaklık, geçerli id, adet, sıklık)? Uzaktan gelen değişikliğin yerel yan etkisi doğru mu? (Örnek: fırın içeriği eşlenmez, her oyuncunun kopyasında sadece kendi koyduğu var; bu yüzden uzaktan kırılan fırının içini her oyuncu kendi kopyasından saçar, yoksa eşyası kaybolur.) Bir eylem çok sayıda mesaj üretiyorsa sıklık sınırına takılıp kaybolabilir mi (ölüm eşyaları bu yüzden tek `Died` mesajında)?
- **Kaydediliyor ve geri yükleniyor mu?** (Örnek: elde tutulan yığın kayda yazılır.)
- **Tek oyunculu yol (`DropRoute::Local` vb.) aynı davranıyor mu?**
- **Dedicated sunucu da iletiyor mu?** [src/bin/new_dawn_server.rs](src/bin/new_dawn_server.rs) yeni mesajı bilmiyorsa sunucuda özellik çalışmaz.
- **`PROTOCOL_ID` değişti mi?** Mesaj biçimi ya da dünya üretimi değiştiyse değiştir.
- **`replication_matrix` testine satır eklendi mi?** Yeni alan / olay iki yöne (host ↔ istemci, istemci → istemci) ulaşıyor mu?
- **Kopma:** Bağlantı koparsa yarım kalan şey (bekleyen istek, açık ekran) temiz kapanıyor mu? İstemci kopunca oyun çevrimdışı devam etmez, çok oyunculu menüsüne döner (`connection_lost`).

### 4.9 Sesli sohbet
- **P** mikrofonu açar / kapatır (varsayılan kapalı; sohbet ya da envanter açıkken çalışmaz; P bir harekete atanmışsa o hareket kazanır). Açıkken hızlı erişim çubuğunun sağında mikrofon simgesi (ses giderken yeşil), konuşan oyuncunun isim etiketinin üstünde hoparlör işareti. Ayarlar > **Ses**: ses seviyesi (`voice_volume`, %0–200) ve mikrofon hassasiyeti (`mic_sensitivity`, 0–100).
- **Akış:** cpal mikrofon (cihaz hızı) → mono → 16 kHz → 20 ms kare → ses kapısı (RMS eşiği + 300 ms bekleme; sessizlik gönderilmez) → IMA ADPCM 4 bit (163 bayt/kare, ~65 kbit/s) → `Msg::Voice { id, seq, data }`, **güvenilmez** kanal. `Voice` ağda JSON değil ikili gider (`protocol::encode/decode`, ilk bayt `0xF7`; kare başına 176 bayt).
- **Dağıtım:** host ve dedicated sunucu aynı kuralı kullanır (`protocol::relay_voice`): boyut/başlık doğrulanır (`valid_voice_frame`), gerçek gönderen numarası yazılır, gönderene geri gitmez, `RateLimiter::for_voice` ile sınırlı. Host gelen kareyi kendi de çalar (`NetEvent::Voice`), kendi mikrofonu `send_voice` ile herkese gider. Sunucu ses çalmaz, sadece dağıtır.
- **Çalma:** konuşmacı başına titreme tamponu (60 ms birikince başlar, geç kare atılır, en fazla 240 ms), cpal çıkış geri çağrısında karıştırılır. Ses uzaklıkla azalır: 16 bloğa kadar tam, sonra yavaşça (`voice::distance_gain`), en uzakta bile %15'in altına düşmez.
- **Hata:** mikrofon / hoparlör yoksa ya da koparsa oyun durmaz: bir kez sohbete `[Ses] ...` yazılır, o yön kapanır. `--bench` modunda ses tamamen kapalı.
- Kare biçimini değiştirirsen `protocol::VOICE_FRAME_BYTES`'ı ve **`PROTOCOL_ID`**'yi değiştir (codec.rs derleme anında boyutu kontrol eder). Gerçek cihaz denemesi: `cargo test real_devices_open_and_close -- --ignored --nocapture`.
- **God modu PvP'yi kapatır:** `PlayerState.god` ağa gider; god modundaki oyuncu vuramaz (sol tık blok kırar) ve vurulamaz. Host ve sunucu `protocol::validate_attack` (`Fighter { p, dead, god }`) ile reddeder.

---

## 5. Oyuncuların içerik klasörleri
| Klasör | İçerik | Rehber |
|---|---|---|
| `mods/` | Modlar. `mod_ids.json`'u silme: kayıtlı dünyalardaki mod bloklarının numaraları orada | [mods/README.txt](mods/README.txt) |
| `ResourcePack/` | Doku paketleri. `Default` silinmemeli, çünkü eksik dokular oradan alınır | [ResourcePack/README.txt](ResourcePack/README.txt) |
| `saves/` | Dünyalar | — |
| `ayarlar.txt` | Ayarlar (relay sunucusu dahil) | — |

---

## 6. Performans ölçümü (her optimizasyondan önce ve sonra)

Tahminle optimizasyon yapılmaz, ölçülür. Oyunun içinde tekrarlanabilir bir ölçüm modu var ([src/bench.rs](src/bench.rs)):

```
NewDawn.exe --gamedir "<proje klasörü>" --bench 30 --bench-out C:\temp\sonuc.txt --bench-view 32 --bench-lod 32 --bench-quality 2
```

- Sabit seed'li bir dünyada sabit rotada uçar; FPS, en kötü %1 kare, takılma sayısı (33 ms / 16 ms üstü), RAM, chunk ve çizim sayıları, bölüm bölüm işlemci süresini dosyaya yazar ve kapanır. 4. saniyede `sonuc.png` olarak bir ekran görüntüsü de alır (görsel bozulma kontrolü).
- `--bench-shot world|inventory|back|front|settings` (varsayılan `world`): ölçüm boyunca (ekran görüntüsü dahil) envanter açık (fare önizlemenin sağ üstünde sayılır), üçüncü şahıs arkadan / önden kamera ya da dünyanın üstünde Ayarlar ekranı (Görüntü sekmesi; sahte fare VSync düğmesinin üstünde, ipucu kutusu görünür; tıklama yok, hiçbir ayar değişmez); görsel kontrol içindir, FPS'i `world` ile karşılaştırma.
- `--bench-shot settings` ile birlikte `NEW_DAWN_BENCH_UI=menu|create|select|multiplayer|loading|pause|death|chat` ortam değişkeni: Ayarlar yerine o ekran Türkçe harfli örnek metinlerle çizilir (font / yerleşim kontrolü; tıklama yok, hiçbir şey kaydedilmez). Doku Paketi Editörü için `editor` (Default fırını, döndürülmüş 3B görünüm), `editor_key` (yüzler şablonun renk anahtarıyla, sol üst çeyrek beyaz: 3B yön kontrolü), `editor_zoom` (x16, piksel cetveli, imleç Ön yüzde), `editor_copy` (Kopya Oluştur penceresi).
- `--bench-survival`: ölçüm dünyası yaratıcı mod kapalı açılır (kalpler / can çubuğu görünür). Kamera yine sabit rotada uçar ve hiç hasar alınmaz (can her karede dolu).
- Hiçbir şey kaydetmez: ayarlar, dünya ve logo dokunulmadan kalır.
- **Dizüstünde ölçüm oynar** (ısınma). İki sürümü karşılaştırırken dönüşümlü çalıştır (A, B, A, B...) ve ortancayı al. Tek ölçüme güvenme.
- Dosyadaki `gpu=` satırı oyunun gerçekte hangi ekran kartında çalıştığını gösterir.

---

## 7. `main.rs`'yi parçalama planı (1–3. adımlar yapıldı)

> **Durum:** `main.rs` 2.100 satırdan 162 satıra indi. Durum `Game` / `Net` / `Gfx` / `Menus` yapılarında, aşamalar `src/app/` altında. Davranış, FPS ve görüntü (ekran görüntüsüyle) önceki sürümle aynı doğrulandı. 4. adım (test) sürüyor: yeni mantık eklendikçe testini de ekle.

### Uzak arazi nasıl çiziliyor (performans)
- **Tam detay**, bir bloğun ekranda en az 3 piksel kaldığı mesafeye kadar ([src/world/stream.rs](src/world/stream.rs) `full_detail_radius`). Ötesi LOD'a geçer; ufuk (görüş + LOD) değişmez.
- **Bölgeler:** LOD halkasındaki araziler 8×8 chunk'lık bölgeler halinde tek mesh olarak üretilir ve çizilir (`Region` [src/world/store.rs](src/world/store.rs), `build_region` [src/world/lod.rs](src/world/lod.rs)). Üst yüzeyler ve duvarlar bölge genelinde birleştirilir.
- **Blok verisi** sadece oyuncunun 8 chunk çevresinde tutulur (`SIM_RADIUS`).
- **Yükseklik:** blok konabilen yükseklik `CH = 512` ([src/blocks.rs](src/blocks.rs), `protocol::WORLD_HEIGHT` ile aynı olmalı); arazi 64'ün altında üretilir (`GEN_HEIGHT`). Chunk dizisi sadece kullanılan yükseklik kadar uzundur (16'lık dilimler, en az 64): dizinin üstü hava sayılır, yükseğe blok konunca dizi uzar. Mesh, LOD ve kayıt `Chunk::max_y`'ye kadar tarar; 64'ün üstünü okuyan yeni kodda `c.blocks[idx(..)]` yerine `chunk_height` / `.get()` kullan. Birleştirilmiş yüzler 64 bloğu aşmaz (UV bir bayt).
- **Çok oyunculu istemci dünyayı kaydetmez:** sadece kendi oyuncu verisi `istemci_oyunculari/sunucu_<seed>.json`'a yazılır (`saves::save_client_player`); dünya listesinde görünmez.

**Sorun:** `main()` tek fonksiyonda ~1.750 satır ve 78 değişken. Her özellik buraya dokunuyor, test edilemiyor ve bir değişiklik uzaktaki bir yeri bozabiliyor.

**Hedef:** Davranış hiç değişmeden, ana döngünün ~60 satırlık bir "aşamalar listesi"ne inmesi.

### Değişmez kurallar
1. **Önce güvenlik ağı:** Git kurulu olmalı ve her adım ayrı bir commit olmalı. Bozulursa tek komutla geri dönülür.
2. **Bir adımda tek şey:** Ya kod taşınır ya davranış değişir. İkisi asla aynı adımda olmaz.
3. **Her adımdan sonra üç kontrol:** `cargo test`, ölçüm modu (FPS/RAM önceki adımla aynı mı, ekran görüntüsü aynı mı) ve aşağıdaki elle kontrol listesi.
4. Fonksiyonlar `&mut` ile sadece ihtiyaç duydukları yapıyı alır; global durum yok.

### Elle kontrol listesi (5 dakika)
Yeni dünya aç → blok kır/koy → envanter ve fırın → `/time set night`, `/reload` → ESC → Ayarlar → kaydet ve çık → dünyayı yeniden aç (oyuncu aynı yerde mi, envanter duruyor mu?) → Dünyayı İnternete Aç → ikinci pencereden `127.0.0.1` ile katıl.

### Adımlar
| # | Adım | Risk |
|---|---|---|
| 1 | **Durumu gruplamak (mantığa dokunmadan):** 78 değişkeni birkaç yapıya topla. `Game` (dünya, oyuncu, envanter, can, xp, yerdeki eşyalar, spawn, kayıt bilgisi), `Net` (oturum, port açıcı, uzak oyuncular, durum yazıları), `Screens` (menüler, sohbet, envanter açık mı, aktif ekran), `Gfx` (sahne hedefi, çizici, occlusion, dokular, paketler). `save_now!` ve `reset_for_new_world!` makroları `Game` metodu olur. | Düşük: derleyici her eksik yeri gösterir |
| 2 | **Aşamaları fonksiyona çıkarmak**, sırayla: `handle_input_and_chat`, `tick_network`, `simulate_player`, `interact_blocks` (kırma/koyma/fırın), `tick_mods`, `stream_chunks`, `draw_world`, `draw_overlays`, `handle_screen_actions`. Her biri ayrı adım. | Orta: sıra önemli; aşamaların sırası aynen korunur |
| 3 | **Dosyalara taşımak:** `src/game/` altında `session.rs`, `net.rs`, `input.rs`, `interact.rs`, `draw.rs`, `flow.rs`. | Düşük: sadece taşıma |
| 4 | **Test eklemek:** Artık ayrı duran mantığa birim testi (blok etkileşimi, yeni dünyaya geçişte sıfırlama, oyuncu durumunun kaydedilip geri okunması). | Yok |

Tahmini süre: her adım bir oturum. 1. adım bittiğinde bile yeni özellik eklemek belirgin şekilde kolaylaşır.

---

## 8. Şu an eksik olan, sıradaki iyi adımlar
- **Arayüz teması resource pack'ten gelmiyor.** Renkler `theme.rs`'de sabit. Bunları bir `Theme` yapısına çevirip `pack.json`'da `"ui": { "accent": [..] }` gibi okumak, oyunculara arayüz paketleri yapma imkânı verir.
- **Eşya dokuları pakette değiştirilemiyor.** Kömür ve kazma gibi oyunun kendi eşyaları kodla çiziliyor (`icons.rs`).
- **Ses yok.** Paketlere `sounds/` eklenebilir.
- **Modlar arayüz çizemiyor.** Ancak sohbete yazabiliyorlar; basit bir `show_text(...)` gibi HUD API'si eklenebilir.
