"""Put a freshly built shaper into the Wasm table of Inception-VF.ttf.

usage: build_font.py original.ttf inception.wasm out.ttf
"""
import sys
from fontTools.ttLib import TTFont

src, wasm, out = sys.argv[1:]
font = TTFont(src, recalcTimestamp=False)
font["Wasm"].data = open(wasm, "rb").read()
font.save(out)
