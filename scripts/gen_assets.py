#!/usr/bin/env python3
"""由 assets/app.svg 生成构建所需的图标资源（icons/icon.ico 等）。

依赖：cairosvg、Pillow。仅在需要重新生成图标时运行；
icons/icon.ico 已随源码提供，构建时不需要本脚本。
"""
from pathlib import Path

import cairosvg
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets"
ICONS = ROOT / "icons"

cairosvg.svg2png(
    url=str(ASSETS / "app.svg"),
    write_to=str(ASSETS / "app512.png"),
    output_width=512,
    output_height=512,
)
im = Image.open(ASSETS / "app512.png").convert("RGBA")
ICONS.mkdir(exist_ok=True)
im.save(ICONS / "icon.ico", format="ICO", sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
im.save(ASSETS / "app.ico", format="ICO", sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
(ASSETS / "app512.png").unlink()
print("已生成 icons/icon.ico 与 assets/app.ico")
