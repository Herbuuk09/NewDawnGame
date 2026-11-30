=====================================================================
  NEW DAWN - MOD YAPMA REHBERI
=====================================================================

Her mod, bu "mods" klasorunun icinde KENDI KLASORUDUR:

  mods/
    benim_modum/
      mod.json          <- zorunlu: modun tanimi (bloklar, esyalar, tarifler)
      main.rhai         <- istege bagli: davranis betigi (Rhai dili)
      textures/*.png    <- istege bagli: dokular (16x16 onerilir)

Yuklu modlar ana menude "Modlar" ekraninda, oyun icinde /mods komutuyla
gorunur. Hatali
bir mod oyunu bozmaz: Modlar ekraninda kirmizi "HATA" ile gorunur.

Mod gelistirirken: degisiklikten sonra oyunu kapatmaniza gerek yok.
Ana menude Modlar > "Yeniden Yukle" ya da oyun icinde /reload yazin.

---------------------------------------------------------------------
 1) mod.json
---------------------------------------------------------------------
{
  "id": "benim_modum",            kucuk harf, rakam, _   (zorunlu, benzersiz)
  "name": "Benim Modum",
  "version": "1.0.0",
  "author": "Adiniz",
  "description": "Kisa aciklama",
  "format": 1,

  "blocks": [ ... ],              yeni bloklar
  "items": [ ... ],               yeni esyalar (yere konamaz)
  "recipes": [ ... ],             uretim tarifleri (envanter)
  "smelting": [ ... ],            firin tarifleri
  "script": "main.rhai"           davranis betigi
}

--- Blok -----------------------------------------------------------
{
  "id": "mavi_tas",               mod icinde benzersiz
  "name": "Mavi Tas",             oyunda gorunen ad
  "color": [40, 80, 220],         dokusu yoksa bu renkte desen uretilir
  "texture": "textures/mavi.png", tek kare = tum yuzler ayni; ya da 3x4 "hac"
                                  sablonu = her yuz ayri (UST / SOL ON SAG /
                                  ARKA / ALT; ayrinti: ResourcePack/README.txt)
  "texture_top": "...", "texture_bottom": "...", "texture_side": "...",
                                  (eski bicim, hala calisir; sablonun ilgili
                                  yuzlerinin yerine gecer)
  "hardness": 2.0,                elle kirma suresi (sn); kazmayla 3 kat hizli
  "needs_pickaxe": true,          kazmasiz kirilirsa bir sey dusmez
  "drops": "parca",               dusen esya: "self" (varsayilan), "none" ya da bir ad
  "fuel": 60,                     firinda yakit olarak kac sn yanar
  "creative": true,               yaratici paletinde gorunsun mu
  "ore": {                        yer altinda tas icinde maden olarak uret
    "min_y": 2, "max_y": 30,      hangi yukseklikler (dunya 0..63, deniz 22)
    "frequency": 0.03,            3x3x3 bolgelerin ne kadari damar (komur: 0.06)
    "density": 0.5                damarin ne kadari bu blok (komur: 0.5)
  }
}

--- Esya -----------------------------------------------------------
{ "id": "parca", "name": "Parca", "color": [90,120,255],
  "texture": "textures/parca.png", "fuel": 20, "stack": 64 }

--- Tarif / firin --------------------------------------------------
"recipes":  [ { "input": ["parca", 4], "output": ["mavi_tas", 1] } ]
"smelting": [ { "input": "mavi_tas", "output": "coal" } ]

Adlar:
  - Oyunun kendileri: grass, stone, dirt, sand, wood, leaves, snow, planks,
    water, coal_ore, coal_block, furnace, coal, wooden_pickaxe
  - Kendi modunuzdakiler: sadece id ("parca")
  - Baska bir modunkiler: "modid:id"  (ornek: "gunes_madeni:gunes_parcasi")

---------------------------------------------------------------------
 2) BETIK (main.rhai)
---------------------------------------------------------------------
Rhai, Rust/JavaScript'e benzeyen kucuk bir dildir: https://rhai.rs/book/
Oyun asagidaki fonksiyonlari TANIMLADIYSANIZ cagirir:

  fn on_load()                   dunyaya girilince
  fn on_tick(dt)                 her karede (dt = gecen saniye)
  fn on_break(x, y, z, blok)     oyuncu blok kirinca (blok = numara)
  fn on_place(x, y, z, blok)     oyuncu blok koyunca
  fn on_command(ad, args)        "/ad a b" yazilinca; args = ["a", "b"]
                                 komutu islediyseniz true dondurun

Betigin kullanabilecegi fonksiyonlar:
  DUNYA
    block(x, y, z)               o noktadaki blogun numarasi (0 = hava)
    set_block(x, y, z, "ad")     blok koy ("air" = sil); numara da olur
    id("ad")                     adin numarasi (-1 = yok)
    block_name(numara)           oyunda gorunen ad
    block_key(numara)            "stone", "gunes_madeni:gunes_blogu"...
    time() / set_time(saat)      gunun saati (gun 20 saat)
  OYUNCU
    player_pos()                 #{x, y, z} (ayaklar)
    look_dir()                   bakis yonu #{x, y, z}
    player_name(), god_mode()
    give("ad", adet)             envantere ver (sigmazsa yere duser)
    spawn_item(x, y, z, "ad", adet)
    teleport(x, y, z)
    heal(n), damage(n)           kalp cinsinden: 1 = bir kalp (can 0..5,
                                 yarim kalp yok; eski surumde 1 = yarim kalpti)
  DIGER
    say("metin")                 sohbete yaz (print() de olur)
    random()                     0..1 arasi sayi
    random_int(a, b)             a..b arasi tam sayi
    get_var("ad") / set_var("ad", deger)
                                 cagrilar arasinda saklanan degiskenler
                                 (fonksiyonlar disaridaki "let"leri goremez)

Ornek:
  fn on_command(name, args) {
      if name == "selam" { say("Merhaba " + player_name() + "!"); return true; }
      false
  }

Notlar:
  - Betik istekleri cagri bittikten sonra uygulanir: ayni cagrida
    set_block yapip hemen block() ile okursaniz eski blogu gorursunuz.
  - Her cagrinin islem siniri vardir; sonsuz dongu oyunu dondurmaz,
    betik hatasi sohbette gorunur (hata veren on_tick kapatilir).
  - Cok oyunculuda herkesin AYNI modlara sahip olmasi gerekir.
  - mod_ids.json'u silmeyin: kayitli dunyalardaki mod bloklarinin
    numaralari orada saklanir.

Sik yapilan Rhai hatalari:
  - "default", "fn", "let", "this", "import"... gibi kelimeler degisken
    adi olamaz ("'default' is a reserved keyword" hatasi).
  - Sayi ondalikli ise tam sayiya cevirmek icin: p.x.floor().to_int()
  - Yaziyi sayiya cevirmek: parse_int("12"). Yazi sayi degilse hata
    verir; once kontrol edin (ornek modda to_number fonksiyonu var).
  - get_var hic yazilmamis bir ad icin () dondurur:
      let v = get_var("ad"); if type_of(v) == "()" { v = 0; }
  - Cok derin ic ice if/for/try "maximum complexity" hatasi verebilir:
    kodu kucuk fonksiyonlara bolun.

Mod blogunuzun dokusunu resource pack'ler de degistirebilir
(bkz. ResourcePack/README.txt, "MOD BLOKLARINA DOKU VERMEK").
