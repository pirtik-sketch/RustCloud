#!/usr/bin/env python3
"""AutoEq'in önerilen 10 bant ayarlarını assets/headphones.bin dosyasına paketler (src/headphones.rs okur).

    git clone --depth 1 https://github.com/jaakkopasanen/AutoEq
    python3 assets/make_headphones.py AutoEq assets/headphones.bin

Biçim: "KLK1", u16 model sayısı, u8 kaynak sayısı, kaynaklar (u8 uzunluk + ad); sonra ada göre sıralı modeller:
u8 önceki adla ortak bayt, u8 kalan uzunluk, kalan ad, u8 kaynak, on bandın kazancı (i8, dB'nin onda biri).
"""

import os
import re
import struct
import sys
import urllib.parse

BANDS = ["31", "62", "125", "250", "500", "1000", "2000", "4000", "8000", "16000"]


def models(root):
    readme = open(os.path.join(root, "results", "README.md"), encoding="utf-8").read()
    for name, path in re.findall(r"^- \[(.+?)\]\(\./(.+)\)$", readme, re.M):
        folder = os.path.join(root, "results", urllib.parse.unquote(path))
        files = os.listdir(folder) if os.path.isdir(folder) else []
        eq = next((f for f in files if f.endswith("FixedBandEQ.txt")), None)
        if eq is None:
            print("atlandı (10 bant ayarı yok):", name, file=sys.stderr)
            continue
        text = open(os.path.join(folder, eq), encoding="utf-8").read()
        rows = re.findall(r"^Filter \d+: ON PK Fc (\d+) Hz Gain (-?[\d.]+) dB Q 1\.41$", text, re.M)
        if [r[0] for r in rows] != BANDS:
            sys.exit(f"beklenmeyen bantlar: {name}\n{text}")
        source = urllib.parse.unquote(path).split("/")[0]
        yield re.sub(r"[\u200b\s]+", " ", name).strip(), source, [round(float(r[1]) * 10) for r in rows]


def main(root, out):
    rows = sorted(models(root), key=lambda r: (r[0].casefold(), r[0]))
    sources = sorted({r[1] for r in rows})
    data = bytearray(b"KLK1" + struct.pack("<HB", len(rows), len(sources)))
    for s in sources:
        data += bytes([len(s.encode())]) + s.encode()
    before = b""
    for name, source, gains in rows:
        raw = name.encode()
        shared = 0
        while shared < min(len(raw), len(before)) and raw[shared] == before[shared]:
            shared += 1
        data += bytes([shared, len(raw) - shared]) + raw[shared:]
        data += bytes([sources.index(source)]) + struct.pack("10b", *gains)
        before = raw
    open(out, "wb").write(data)
    print(f"{len(rows)} model, {len(sources)} kaynak, {len(data)} bayt")


if __name__ == "__main__":
    main(*sys.argv[1:3])
