#!/usr/bin/env python3
"""Makes NotoSans-SemiBold.ttf, the interface's bold, from the variable font
in assets/fonts (SIL Open Font License, see OFL.txt there).

    python3 crates/rastrum-editor/packaging/bold.py    needs fonttools
"""
from pathlib import Path
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

here = Path(__file__).parent
font = TTFont(here / "../../../assets/fonts/noto-sans/NotoSans[wdth,wght].ttf")
font = instantiateVariableFont(font, {"wght": 600, "wdth": 100})
font["OS/2"].usWeightClass = 600
font.save(here / "NotoSans-SemiBold.ttf")
