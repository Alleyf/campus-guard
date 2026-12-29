"""生成 CampusGuard 品牌栅格素材：ICO、横版组合、README 横幅与安装器页眉。

前置：先运行
  cargo run --release --example render_brand -- assets/brand/brand_mark.svg assets/brand/brand_mark.png 512
依赖：Pillow + Windows 系统字体（微软雅黑）。
"""

from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
BRAND = ROOT / "assets" / "brand"
FONT_CN = Path(r"C:\Windows\Fonts\msyhbd.ttc")
FONT_CN_REG = Path(r"C:\Windows\Fonts\msyh.ttc")
FONT_EN = Path(r"C:\Windows\Fonts\seguisb.ttf")

INK = (10, 78, 75, 255)
TEAL = (13, 126, 116, 255)
MINT = (79, 224, 189, 255)
MUTED = (96, 137, 131, 255)


def font(path: Path, size: int) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(str(path), size)


def build_ico() -> None:
    mark = Image.open(BRAND / "brand_mark.png").convert("RGBA")
    sizes = [16, 24, 32, 48, 64, 128, 256]
    images = [mark.resize((s, s), Image.Resampling.LANCZOS) for s in sizes]
    ico_path = BRAND / "brand_icon.ico"
    images[-1].save(ico_path, format="ICO", sizes=[(s, s) for s in sizes])
    # 通用 exe 使用产品品牌图标；学校专属 exe 仍由 UpdateResourceW 替换为对应校徽
    (ROOT / "assets" / "app.ico").write_bytes(ico_path.read_bytes())
    print("ICO:", ico_path, ico_path.stat().st_size, "bytes")


def build_lockup() -> None:
    canvas = Image.new("RGBA", (1040, 240), (0, 0, 0, 0))
    draw = ImageDraw.Draw(canvas)
    mark = Image.open(BRAND / "brand_mark.png").convert("RGBA").resize((208, 208), Image.Resampling.LANCZOS)
    canvas.alpha_composite(mark, (16, 16))
    draw.text((258, 48), "CampusGuard", font=font(FONT_CN, 68), fill=INK)
    draw.text((262, 138), "SELF-HEALING CAMPUS NETWORK", font=font(FONT_EN, 22), fill=TEAL)
    draw.rounded_rectangle((262, 196, 382, 201), radius=2, fill=MINT)
    draw.text((396, 186), "让连接，安静地一直在。", font=font(FONT_CN_REG, 20), fill=MUTED)
    out = BRAND / "brand_lockup.png"
    canvas.save(out)
    print("Lockup:", out)


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(len(a)))


def build_banner() -> None:
    w, h = 1280, 320
    canvas = Image.new("RGBA", (w, h))
    px = canvas.load()
    c0, c1, c2 = (6, 42, 40), (10, 87, 80), (20, 165, 144)
    for y in range(h):
        for x in range(w):
            t = (x / w * 0.65 + y / h * 0.35)
            col = lerp(c0, c1, t / 0.55) if t < 0.55 else lerp(c1, c2, (t - 0.55) / 0.45)
            px[x, y] = (*col, 255)
    # 半透明装饰统一走叠加层，避免 RGBA 直接写入导致 alpha 丢失
    overlay = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    od = ImageDraw.Draw(overlay)
    for r in (90, 150, 215, 285):
        box = (1120 - r, 180 - r, 1120 + r, 180 + r)
        od.ellipse(box, outline=(167, 251, 224, 26), width=3)
    od.rectangle((0, 316, w, 320), fill=(79, 224, 189, 170))

    chips = [
        ("无感自愈", 124, False),
        ("本机优先", 124, False),
        ("三端同源", 124, False),
        ("防封友好", 124, True),
        ("隐私本地", 124, False),
    ]
    x = 290
    for label, width, mint in chips:
        if mint:
            od.rounded_rectangle((x, 248, x + width, 284), radius=18,
                                 fill=(79, 224, 189, 55), outline=(167, 251, 224, 150), width=1)
        else:
            od.rounded_rectangle((x, 248, x + width, 284), radius=18,
                                 fill=(255, 255, 255, 28), outline=(167, 251, 224, 80), width=1)
        x += width + 12
    canvas = Image.alpha_composite(canvas, overlay)

    mark = Image.open(BRAND / "brand_mark.png").convert("RGBA").resize((224, 224), Image.Resampling.LANCZOS)
    canvas.alpha_composite(mark, (48, 48))
    draw = ImageDraw.Draw(canvas)

    draw.text((286, 68), "CampusGuard", font=font(FONT_CN, 58), fill=(255, 255, 255, 255))
    draw.text((290, 146), "SELF-HEALING CAMPUS NETWORK", font=font(FONT_EN, 20), fill=(167, 251, 224, 255))
    draw.text((290, 202), "让连接，安静地一直在。 · Windows / Android / iOS 三端同源",
              font=font(FONT_CN_REG, 21), fill=(214, 246, 238, 255))

    x = 290
    for label, width, mint in chips:
        fill = (214, 255, 241, 255) if mint else (224, 248, 242, 255)
        draw.text((x + 18, 254), label, font=font(FONT_CN, 17), fill=fill)
        x += width + 12

    out = BRAND / "brand_banner.png"
    canvas.convert("RGB").save(out)
    print("Banner:", out)


def build_installer_header() -> None:
    # NSIS MUI_HEADERIMAGE_BITMAP 标准尺寸 150x57
    w, h = 150, 57
    canvas = Image.new("RGBA", (w, h))
    px = canvas.load()
    c0, c1 = (6, 42, 40), (13, 126, 116)
    for y in range(h):
        for x in range(w):
            px[x, y] = (*lerp(c0, c1, x / w), 255)
    mark = Image.open(BRAND / "brand_mark.png").convert("RGBA").resize((40, 40), Image.Resampling.LANCZOS)
    canvas.alpha_composite(mark, (8, 8))
    draw = ImageDraw.Draw(canvas)
    draw.text((56, 10), "CampusGuard", font=font(FONT_CN, 14), fill=(255, 255, 255, 255))
    draw.text((56, 31), "CAMPUS NETWORK", font=font(FONT_EN, 8), fill=(167, 251, 224, 255))
    out = BRAND / "installer_header.bmp"
    canvas.convert("RGB").save(out)
    print("Installer header:", out)


if __name__ == "__main__":
    build_ico()
    build_lockup()
    build_banner()
    build_installer_header()
