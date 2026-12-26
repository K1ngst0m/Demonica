"""Build only the Demonica menu glyphs missing from Mido's font.

Use the Noto Sans SC input and fontTools version in engine/scripts/subset-font.py.
Both subsets are distributed with engine/vendor/LICENSE-menu-font.
"""
import hashlib
from pathlib import Path
import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

root = Path(__file__).resolve().parents[1]
source = Path(sys.argv[1])
if hashlib.sha256(source.read_bytes()).hexdigest() != "a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da":
    raise SystemExit("Expected the same Noto Sans SC font as Mido")
text = "".join((root / "src/desktop/menu" / name).read_text(encoding="utf-8")
               for name in ("language.rs", "controls.rs"))
chars = {ord(c) for c in text if not c.isascii()}
for path in ("engine/vendor/menu-font.ttf", "assets/NotoSans-SemiBold.ttf"):
    chars.difference_update(TTFont(root / path).getBestCmap())
font = TTFont(source, recalcTimestamp=False)
assert chars <= font.getBestCmap().keys()
opts = subset.Options()
opts.layout_features = []
glyphs = subset.Subsetter(options=opts)
glyphs.populate(unicodes=sorted(chars))
glyphs.subset(font)
instantiateVariableFont(font, {"wght": 550}, inplace=True)
for name in font["name"].names:
    value = {1: "Demonica Menu", 2: "Regular", 3: "DemonicaMenu-Regular",
             4: "Demonica Menu Regular", 6: "DemonicaMenu-Regular"}.get(name.nameID)
    if value:
        name.string = value.encode(name.getEncoding())
font.save(root / "assets/DemonicaMenu.ttf")
print(f"Added {len(chars)} characters")
