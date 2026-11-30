=====================================================================
  NEW DAWN - RESOURCE PACK (DOKU PAKETI) YAPMA REHBERI
=====================================================================

Resource pack, bloklarin, esya simgelerinin ve arayuzun (dugmeler,
paneller, kalpler, envanter...) gorunumunu degistirir. Kod bilgisi
gerekmez: bir klasor, bir pack.json ve PNG resimler yeter.

  ResourcePack/
    Default/            <- oyunun kendi paketi. SILME, DEGISTIRME:
                           paketinde olmayan her doku buradan alinir.
    BenimPaketim/
      pack.json         <- zorunlu: paketin tanimi
      blocks/*.png      <- blok dokulari (blok basina tek acinim resmi)

---------------------------------------------------------------------
 HIZLI BASLANGIC (5 dakika)
---------------------------------------------------------------------
1) "Default" klasorunu kopyala, adini "BenimPaketim" yap.
2) BenimPaketim/pack.json icinde "name" ve "author"u degistir.
3) blocks/ icindeki PNG'leri bir resim programinda (Paint.NET, Aseprite,
   GIMP, Piskel...) boya. Dosya adlarini DEGISTIRME.
4) Oyunu ac: Ayarlar > Resource Packs > paketini sec.
   Bu sekme acikken klasor her saniye taranir; yeni paket eklersen
   listede kendiliginden gorunur. Doku degistirdiysen paketi yeniden sec.

Sadece birkac blogu degistirmek istiyorsan diger PNG'leri silebilirsin:
eksik olanlar Default'tan alinir.

---------------------------------------------------------------------
 pack.json
---------------------------------------------------------------------
{
  "name": "BenimPaketim",          listede gorunen ad (zorunlu)
  "description": "Kisa aciklama",
  "version": "1.0",
  "author": "Adin",
  "format": 2,                     2 = arayuz ve esya simgeleri de var
                                   (sadece blok boyuyorsan 1 de olur)
  "blocks": {                      istege bagli (asagiya bak)
    "grass": "blocks/grass.png"
  }
}

"blocks" bolumunu YAZMASAN DA OLUR: oyun blocks/<ad>.png dosyalarini
kendisi bulur. "blocks" bolumu sadece dosyalarin baska bir yerde ya da
baska adla durmasini istersen gerekir.

---------------------------------------------------------------------
 BLOK DOKULARI: HER BLOGA TEK RESIM (ACINIM)
---------------------------------------------------------------------
Her blogun TEK bir PNG'si vardir. Resim, blogun 6 yuzunu kare hucreler
halinde bir "acinim" olarak tasir: 3 sutun x 4 satir, her hucre N x N
piksel. Acinim resmin SOL UST kosesine dayanir; isaretsiz (bos)
hucreler saydam birakilir, oyun onlara bakmaz.

         sutun 0   sutun 1   sutun 2
        +---------+---------+---------+
 satir 0|  (bos)  |   UST   |  (bos)  |
        +---------+---------+---------+
 satir 1|   SOL   |   ON    |   SAG   |
        +---------+---------+---------+
 satir 2|  (bos)  |  ARKA   |  (bos)  |
        +---------+---------+---------+
 satir 3|  (bos)  |   ALT   |  (bos)  |
        +---------+---------+---------+

  Ornek: N = 16 ise resim 48x64 piksel. UST hucresi x 16..31, y 0..15;
  ON hucresi x 16..31, y 16..31; ALT hucresi x 16..31, y 48..63.

En kolay yol: Default/blocks icindeki PNG'yi kopyalayip boya; hepsi
zaten 48x64 (N = 16) acinimdir.

--- Hucre boyu (N) ----------------------------------------------------
- Resim tam 3:4 ise (or. 48x64, 96x128) N = genislik / 3.
- Daha buyuk bir tuvalde calistiysan (or. 64x64 ya da 512x512, cetveli
  sol uste dayayip ciziyorsan) de olur: acinimin disi tamamen SAYDAM
  olmali. Oyun N'i, sol ustten baslayan boyali alanin boyundan bulur
  (genislik = 3N, yukseklik = 4N). Bos hucreler de saydam olmali.
- Onerilen N: 16 (32, 64, 128, 256 de olur). Paketteki butun bloklar ayni
  N'de olursa en iyi gorunur; farkli olanlar en buyuk boya (en fazla 256)
  piksel bozulmadan buyutulur.
- Kare olmayan ve acinima da benzemeyen resim (or. 40x20) gecersizdir:
  o blok Default'tan alinir.

--- Yuzlerin yonu (ONEMLI) -------------------------------------------
Hucreleri asagidaki gibi ciz; oyun onlari bu sekilde yerlestirir:
- ON, ARKA, SOL, SAG (yan yuzler): o yuze DISARIDAN bakan birinin
  gordugu gibi, DIK. Resmin ustu = blogun ustu, resmin solu = bakanin
  solu. (Firinin atesi altta cizilirse dunyada da altta gorunur.)
- UST: blogun ustune YUKARIDAN bakiyormussun gibi; ON kenari resmin
  ALTINDA (acinimda UST hucresi ON hucresinin hemen ustunde, ON'a
  degdigi kenar ortak). Resmin solu SOL yuze, sagi SAG yuze bakar.
- ALT: blogun altina ASAGIDAN bakiyormussun gibi; ON kenari resmin
  USTUNDE. Resmin solu yine SOL yuze, sagi SAG yuze bakar.
- SOL / SAG: ON yuze karsidan bakan kisinin solu / sagi.

Su an bloklarin yonu yok: her blogun ON yuzu dunyada hep ayni yone
bakar (dunyanin +Z yonu: z koordinatinin arttigi taraf). Koyulan blogun (or. firin) oyuncuya donmesi
ileride gelecek; o zaman acinim kurali ayni kalir.
Default'taki firinin dort yan yuzu de atesli on yuzdur: hangi yandan
bakilsa ates gorunsun (bloklarin yonu gelene kadar). Kendi paketinde
yanlarina duz tas cizmekte serbestsin.

Oyunun bloklari (dosya adi = blok adi):
  grass.png       cimen          leaves.png      yaprak
  stone.png       tas            snow.png        kar
  dirt.png        toprak         planks.png      tahta
  sand.png        kum            coal_ore.png    komur cevheri
  wood.png        kutuk          coal_block.png  komur blogu
  furnace.png     firin          water.png       su (sadece UST kullanilir)

Bir hucreyi bos (saydam) birakirsan o yuz Default paketinden gelir.

--- Eski bicimler (hala calisir) --------------------------------------
- Tek KARE resim (or. 16x16): blogun alti yuzunde de ayni resim.
- Ayri yuz dosyalari (eski paketler): <ad>_top.png, <ad>_bottom.png,
  <ad>_side.png (yan dosyasi dort yanin hepsine). Varsa blogun ana
  dosyasinin o yuzlerinin yerine gecer. Ornek eski firin:
  furnace.png (ust/alt) + furnace_side.png (yanlar).
  pack.json'da: "grass_top": "blocks/ust.png"
Bir yuzun dokusu su sirayla aranir:
  1) pack.json'daki "<ad>_<yuz>"; yoksa "<ad>" (ana dosya)
  2) blocks/<ad>_<yuz>.png  (pack.json'da "<ad>" yazmiyorsa)
  3) blocks/<ad>.png        (acinim ya da kare)
  4) Default paketindeki ayni blok

--- Sinirlar ----------------------------------------------------------
- PNG, en fazla 4 MB, en fazla 1024x1024 piksel (acinimda N en fazla
  256). Bozuk / fazla buyuk dosya sessizce Default'tan alinir.
- Dosya yolu paket klasorunun disina cikamaz.
- Dokular bulaniklasmaz (piksel gorunumu korunur), birlesik yuzeylerde
  blok basina tekrar eder.
- Envanterdeki simgeler items/ klasorunden gelir (asagiya bak); blok
  dokusunu degistirmek simgeyi degistirmez.

---------------------------------------------------------------------
 MOD BLOKLARINA DOKU VERMEK
---------------------------------------------------------------------
Paketin, yuklu modlarin bloklarini da boyayabilir. Ayni kural: tek
dosya, acinim (ya da eski tek kare). Dosya adi:
  blocks/<modid>__<blokid>.png        (iki alt cizgi!)
  blocks/<modid>__<blokid>_top.png    (eski usul ayri yuz, istege bagli)

Ornek (mods/gunes_madeni ornek modu icin):
  blocks/gunes_madeni__gunes_cevheri.png
  blocks/gunes_madeni__gunes_blogu.png

pack.json'da yazacaksan iki nokta kullan:
  "gunes_madeni:gunes_cevheri": "blocks/cevher.png"

Paketinde yoksa modun kendi dokusu (mod.json "texture": acinim ya da
kare; "texture_top/bottom/side" eski usul), o da yoksa modun renginden
uretilen desen kullanilir. Mod blogunun envanter simgesi (items/
yoksa) dokusunun ON yuzudur.

---------------------------------------------------------------------
 SORUN GIDERME
---------------------------------------------------------------------
- Paket listede yok: pack.json var mi, gecerli JSON mu? (virgul eksigi,
  fazla virgul en sik hata.) jsonlint.com ile kontrol edebilirsin.
- Doku degismedi: dosya adi tam olarak listedeki gibi mi? (kucuk harf,
  .png uzantisi; Windows "uzantilari gizle" ayarina dikkat: grass.png.png)
- Doku bulanik/yanlis renkli: resmi PNG olarak kaydettigine emin ol.

- Arayuz parcasi gorunmuyor / eski haliyle kaldi: resim PNG mi, 4 MB'tan
  kucuk mu, boyu en fazla 512x512 mi (esya simgeleri 256x256)? Kenar
  (border) degerleri resme sigiyor mu? Sigmayan ya da bozuk her parca
  sessizce Default'tan alinir, oyun bozulmaz.
- Dosya yolu paket klasorunun disina cikamaz: "../" ya da "C:\..." ile
  baslayan yollar yok sayilir.

Paketini paylasmak icin klasoru zip'le; alan kisi ResourcePack/ icine acar.

=====================================================================
 ARAYUZ (UI) VE ESYA SIMGELERI  (pack.json "format": 2)
=====================================================================
Paketin oyunun arayuzunu de boyayabilir: dugmeler, paneller, yazi
kutulari, surguler, kalpler, hizli erisim cubugu, nisangah, envanter ve
firin ekrani, esya simgeleri. Kod bilgisi gerekmez.

  BenimPaketim/
    pack.json
    blocks/*.png
    ui/*.png        <- arayuz parcalari
    items/*.png     <- envanterdeki esya simgeleri

En kolay yol: Default/ui ve Default/items klasorlerini kendi paketine
kopyala ve PNG'leri boya. Default'taki her resim bugunku gorunumun
birebir kopyasidir; boyutlari ve kenarlari zaten dogru.

--- Hangi dosya nereden alinir -------------------------------------
Her parca icin sira:
  1) pack.json "ui" bolumundeki girdi
  2) ui/<anahtar>.png
  3) Paketin bu parcanin "ustunu" boyadiysa o ust parca (asagidaki
     listede "yoksa: ..." yazan). Ornek: sadece button.png yaptiysan
     sekmeler, surgu zeminleri ve basili dugme de senin button.png'ni
     kullanir.
  4) Default paketindeki ayni parca
  5) Oyunun kodla cizdigi eski gorunum
Yani her sey istege bagli: bir tek kalp bile boyayabilirsin.

--- 9 dilim (border) nedir? ----------------------------------------
Dugme, panel gibi boyu degisen parcalar "9 dilim" ile cizilir. Resim
kenar degerleriyle 9 parcaya bolunur:

    +----+-----------+----+
    | 1  |     2     | 3  |    1,3,7,9 koseler: hic gerilmez
    +----+-----------+----+    2,8 ust/alt kenar: sadece yatay gerilir
    | 4  |     5     | 6  |    4,6 sol/sag kenar: sadece dikey gerilir
    +----+-----------+----+    5 orta: her yone gerilir
    | 7  |     8     | 9  |
    +----+-----------+----+

"border": 4               dort kenar da 4 piksel
"border": [7, 7, 7, 11]   sol, ust, sag, alt (piksel)
Kurallar: sol + sag < resmin genisligi, ust + alt < resmin yuksekligi
(ortada en az 1 piksel kalmali). Uymazsa parca Default'tan alinir.
Ortayi tek renk ya da tekrar etmeyen bir desen yap; gerilince bozulmasin.

"scale": 2   (istege bagli) kenarlar ekranda 2 kat buyuk cizilir. 8x8
             gibi kucuk piksel-sanat resimler icin: kenar 2 px ise ekranda
             4 px olur. Varsayilan 1.
"pad": [sol, ust, sag, alt]   (istege bagli) resmin hedef alanin disina
             tasan kismi, ornegin panelin golgesi. Her deger ayni yondeki
             border'dan kucuk ya da esit olmali.

Kenar yazmazsan asagidaki listedeki varsayilan kenarlar kullanilir; yani
Default'taki resmin boyutunu koruyarak boyarsan pack.json'a hic
dokunmana gerek yok. Resimler bulaniklasmaz (piksel gorunumu korunur).

pack.json ornegi:
{
  "name": "BenimPaketim",
  "format": 2,
  "ui": {
    "button": { "file": "ui/dugme.png", "border": 4, "scale": 3 },
    "button_hover": { "file": "ui/dugme_ustunde.png", "border": 4, "scale": 3 },
    "heart_full": "ui/kalp.png"
  },
  "items": {
    "coal": "items/komur.png"
  }
}
Dosyalar ui/<anahtar>.png adindaysa "ui" bolumu hic gerekmez.

--- Butun arayuz parcalari ----------------------------------------
Boyutlar Default'taki resimlerin boyudur (oneri; baska boy da olur).
"9D" = 9 dilim (kenarlari: sol, ust, sag, alt); "tek" = tek parca gerilir.

 Menuler
  button               16x20  9D 7,7,7,11   dugme
  button_hover         16x20  9D 7,7,7,11   fare ustunde          yoksa: button
  button_pressed       --     9D 7,7,7,11   basili                yoksa: button_hover
  button_primary       18x22  9D 8,8,8,12   ana eylem (Oyna)      yoksa: button
  button_primary_hover 18x22  9D 8,8,8,12                         yoksa: button_hover
  button_danger        16x20  9D 7,7,7,11   cikis / silme         yoksa: button
  button_danger_hover  16x20  9D 7,7,7,11                         yoksa: button_hover
  button_disabled      16x20  9D 7,7,7,11   tiklanamaz            yoksa: button (soluk)
  panel                21x23  9D 7,7,12,14  pad 0,0,5,7 (golge dahil)
  tooltip              --     9D            ipucu kutusu          yoksa: panel
  field                14x14  9D 6,6,6,6    yazi kutusu
  field_hover          14x14  9D 6,6,6,6                          yoksa: field
  field_focused        14x14  9D 6,6,6,6    yazilirken            yoksa: field_hover
  tab                  --     9D 7,7,7,11   ayar sekmesi          yoksa: button
  tab_hover            --     9D 7,7,7,11                         yoksa: button_hover
  tab_selected         5x5    9D 2,2,2,2    secili sekme cercevesi (ortasi saydam)
  slider               16x17  9D 7,7,7,8    surgu zemini          yoksa: button
  slider_track         4x8    tek           surgu yolu (bos)
  slider_fill          4x8    tek           surgu yolu (dolu)
  slider_knob          14x20  tek           surgu topuzu
  progress             8x8    9D 3,3,3,3    yukleme cubugu zemini
  progress_fill        4x20   tek           yukleme cubugu dolgusu
  logo                 serbest tek          ana menu logosu (en fazla 2048x2048)
  backdrop             --     tek           menu arka plani; ekrani kaplar
                                            (yoksa hareketli gun batimi cizilir)
 Oyun ici gosterge
  crosshair            22x22  tek           nisangah; resmin kendi boyunda,
                                            ekranin ortasinda (scale ile buyur)
  heart_full           22x22  tek           dolu kalp (her can bir kalp)
  heart_empty          22x22  tek           bos kalp
  heart_full_flash     22x22  tek           hasar alinca yanip sonen  yoksa: heart_full
  heart_empty_flash    22x22  tek                                     yoksa: heart_empty
  heart_half           22x22  tek           su an kullanilmiyor (yarim kalp yok)
  hotbar_slot          48x48  tek           hizli erisim yuvasi
  hotbar_selected      7x7    9D 3,3,3,3    secili yuvanin cercevesi; yuvadan
                                            3 px tasar (ortasi saydam)
  hotbar_group         6x6    9D 2,2,2,2    yuva gruplarinin kutusu
  slot_hover           4x4    tek           fare ustundeki yuvanin ortusu (yari saydam)
 Envanter / firin
  inventory_window     --     9D            envanter penceresi    yoksa: panel
  inventory_strip      --     9D            alttaki cubuk seridi  yoksa: panel
  inventory_divider    3x8    tek           sol sutun ayirici cizgi
  inner_box            7x7    9D 3,3,3,3    ic kutular (karakter, uretim, canta)
  slot                 56x56  tek           canta / palet / firin yuvasi
                                            (2 px cerceve yuvanin disinda)
  button_small         6x6    9D 2,2,2,2    "Duzenle" dugmesi
  button_small_hover   6x6    9D 2,2,2,2                          yoksa: button_small
  xp_bar               7x7    9D 3,3,3,3    tecrube cubugu zemini
  xp_fill              4x18   tek           tecrube cubugu dolgusu
  armor_full           16x18  tek           zirh
  armor_empty          16x18  tek           bos zirh
  recipe               6x6    9D 1,1,1,1    uretilebilir tarif
  recipe_hover         6x6    9D 1,1,1,1                          yoksa: recipe
  recipe_disabled      6x6    9D 1,1,1,1    malzeme yetmiyor (ustune golge eklenir)
  tooltip_small        6x6    9D 2,2,2,2    esya adi kutusu
  furnace_fire_empty   24x40  tek           firin atesi (bos)
  furnace_fire_full    24x40  tek           firin atesi (dolu; alttan yukari dolar)
  furnace_arrow_empty  110x30 tek           pisme oku (bos)
  furnace_arrow_full   110x30 tek           pisme oku (dolu; soldan saga dolar)
  editor_canvas        7x7    9D 3,3,3,3    doku editoru: tuval, onizleme ve
                                            blok listesi kutusu   yoksa: inner_box
  editor_ruler         6x6    9D 2,2,2,2    doku editoru: cetvel zemini (cizgiler
                                            ve sayilar ustune cizilir)

Yazilar (dugme yazisi, sayilar) her zaman oyun tarafindan ustune yazilir.

--- Esya simgeleri (items/) ----------------------------------------
Envanterde ve hizli erisim cubugunda gorunen simgeler. Onerilen 16x16
(en fazla 256x256), kare. Saydam arka plan olur.
  grass stone dirt sand wood leaves snow planks coal_ore coal_block
  furnace coal wooden_pickaxe
Mod bloklari / esyalari: items/<modid>__<ad>.png (iki alt cizgi).
Simgesi olmayan esya icin oyunun kendi cizimi (ya da modun dokusu)
kullanilir.

--- Eski paketler ---------------------------------------------------
"format": 1 (ya da hic yazilmamis) paketler aynen calisir; arayuzleri
Default'tan gelir. Oyunun bilmedigi daha yeni bir format (3 ve ustu)
gorurse bloklari yukler, arayuz bolumunu yok sayar.
