# rustcloud uygulama simgesi: turuncu gradyanlı yuvarlak kare + beyaz dalga çubukları
import sys
from PIL import Image, ImageDraw

out = sys.argv[1]
S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))

# dikey gradyan: üst #FF7A1A → alt #FF3D00
grad = Image.new("RGBA", (S, S))
gp = grad.load()
for y in range(S):
    t = y / (S - 1)
    r = int(255)
    g = int(122 + (61 - 122) * t)
    b = int(26 + (0 - 26) * t)
    for x in range(S):
        gp[x, y] = (r, g, b, 255)

mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([0, 0, S - 1, S - 1], radius=int(S * 0.22), fill=255)
img.paste(grad, (0, 0), mask)

# uygulama içindeki logo ile aynı oranlar
heights = [0.35, 0.7, 1.0, 0.55, 0.85, 0.4]
d = ImageDraw.Draw(img)
bar_w = S * 0.085
gap = S * 0.045
total = len(heights) * bar_w + (len(heights) - 1) * gap
x0 = (S - total) / 2
area_h = S * 0.56
base = S / 2 + area_h / 2
for i, h in enumerate(heights):
    x = x0 + i * (bar_w + gap)
    top = base - area_h * h
    d.rounded_rectangle([x, top, x + bar_w, base], radius=bar_w / 2, fill=(255, 255, 255, 255))

img.resize((256, 256), Image.LANCZOS).save(f"{out}/icon-256.png")
img.resize((512, 512), Image.LANCZOS).save(f"{out}/icon-preview.png")
img.save(f"{out}/rustcloud.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("ok")
