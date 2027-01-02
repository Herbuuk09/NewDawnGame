# New Dawn: çalışma kuralları

Rust + macroquad 0.4 ile yazılmış, bloklu açık dünya hayatta kalma oyunu.
Kullanıcı Türkçe konuşur; cevaplar kısa, sade ve Türkçe olur.

Ayrıntılı notlar (varsa, depoda değildir): `New Dawn Zihni/Başla Buradan.md`.
İş bitince değişen bilgiyi oraya da yaz (`Hafıza/Günlük.md`, ilgili not).

## Bozulmayacak kurallar

- Commit, push ve sürüm yalnızca kullanıcı söyleyince. Depo herkese açık: kişisel bilgi, anahtar, parola girmez.
- Oynanışı kullanıcı dener. Sen derlendiğine, testlere ve açıldığına bakarsın. Bilgisayarında fare ya da klavye girdisi üretme.
- Kullanıcının dosyalarına dokunma, commit etme: `ResourcePack/` içinde Default dışındakiler, `isik_kaynaklari.json`, `ayarlar.txt`, `saves/`.
- NewDawn Engine ayrı ve yerel bir projedir (`../NewDawn Engine`); bu depoya girmez. Bu kütüphanenin `pub` parçalarını kullanır: bir şeyi silmeden önce orada da ara.
- Oyunun arayüzüne açıklama yazısı konmaz; açıklama yalnızca imleç üstüne gelince çıkar.
- Eklenen her canlı ve karakter bir Blockbench modelidir (`assets/models/*.bbmodel`); exe'ye model gömülmez.

## Komutlar

```
cargo build --profile panel --bin new_dawn      # yan panelde denenen sürüm (.claude/launch.json, port 5180)
cargo clippy --all-targets                      # sıfır uyarı beklenir
cargo test --lib && cargo test --bins
python tools/yayinla.py hazirla                 # sürüm: derler, dener, paketler
python tools/yayinla.py gonder "özet"           # YAYINLAR: yalnızca kullanıcı söyleyince
```

Derleme çıktıları `%LOCALAPPDATA%\NewDawnBuild\target` içindedir (`.cargo/yerel.toml`; bilgisayara özeldir, depoya girmez).
Görüntü ölçümü: `new_dawn.exe --gamedir <deneme klasörü> --bench 6 --bench-shot back --bench-hour 9 --bench-out o.txt`
(ekran görüntüsünü `o.png` olarak yazar; sahneler `src/bench.rs`). fps ölçerken tek oyun açık olmalı.

## Kod düzeni

- Her `.rs` dosyasının başındaki `//!` notu ne işe yaradığını söyler; yeni dosyaya da yaz.
- `src/app/`: her karede sırayla çalışan aşamalar. Sıra önemlidir, `app/mod.rs` içindeki `frame` gösterir.
- `src/world/`: arazi, chunk akışı, mesh, ışık, fizik. `src/render/`: atlas, gölge, voxel ışığı, son işlem. `src/character/`: oyuncu modeli ve eldeki eşya.
- `src/protocol.rs` oyun ile sunucunun ortak dosyasıdır. Mesaj biçimi değişirse `PROTOCOL_ID` artar.
- `theme.rs` ve `ui/text_input.rs` launcher ve kurulumla da derlenir (`#[path]`): oyuna özel şey içermezler.
- Değişkenler, yorumlar ve commit mesajları ASCII yazılır (ğ, ş, ı yok); oyuncunun gördüğü metin gerçek Türkçedir.
- Yorum, kodun söylemediği nedeni anlatır. Kullanılmayan kod ve ayar bırakılmaz.
- Dosyaların satır sonları karışıktır (LF / CRLF): dosyanın kendi biçimini koru.
- Yeni ışık ayarının bir düğmesi ve bir `--bench-fx` biti olur (`settings.rs`).

## Sürüm numarası

ANA.ÖZELLİK.DÜZELTME: ilki yalnızca kullanıcı "ana sürüm" deyince, ikincisi yeni özellikte, üçüncüsü yalnızca hata düzeltmesinde artar.
