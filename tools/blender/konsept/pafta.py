"""konsept_on.png ve konsept_arka.png'den adli tek pafta yapar."""
from PIL import Image, ImageDraw, ImageFont
import os
H = os.path.dirname(os.path.abspath(__file__))
a, b = (Image.open(os.path.join(H, f"konsept_{n}.png")).convert("RGB") for n in ("on", "arka"))
W, h = a.size
im = Image.new("RGB", (W, h * 2 + 170), (30, 20, 28)); im.paste(a, (0, 0)); im.paste(b, (0, h + 170))
d = ImageDraw.Draw(im); f = ImageFont.truetype("segoeuib.ttf", 46); g = ImageFont.truetype("segoeui.ttf", 30)
for i, (n, t) in enumerate((("1. Kâşif", "defter, palto, atkı"), ("2. Arkeolog", "fırça, mala, şapka"), ("3. Kalıntı Toplayıcı", "maske, pelerin, fener"),
                            ("4. Parkurcu", "katlı kanat, dizlik"), ("5. Dağcı", "kürklü parka, buz baltası"))):
    x = (235, 715, 1200, 1690, 2165)[i]
    d.text((x, h + 60), n, font=f, fill=(255, 214, 115), anchor="mm"); d.text((x, h + 115), t, font=g, fill=(225, 210, 215), anchor="mm")
im.save(os.path.join(H, "karakter_konseptleri.png"))
