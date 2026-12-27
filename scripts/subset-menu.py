"""Build only the Demonica menu glyphs missing from Mido's font.

Use the Noto Sans SC input and fontTools version in engine/scripts/subset-font.py.
Both subsets are distributed with engine/vendor/LICENSE-menu-font.
"""
from pathlib import Path
import sys

from fontTools.ttLib import TTFont

root = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(root / "engine/scripts"))
from menu_font import build

text = "".join((root / "src/desktop/menu" / name).read_text(encoding="utf-8")
               for name in ("language.rs", "controls.rs"))
chars = {ord(c) for c in text if not c.isascii()}
for path in ("engine/vendor/menu-font.ttf", "assets/NotoSans-SemiBold.ttf"):
    chars.difference_update(TTFont(root / path).getBestCmap())
build(Path(sys.argv[1]), chars, root / "assets/DemonicaMenu.ttf", "Demonica", keep_license=False)
print(f"Added {len(chars)} characters")
