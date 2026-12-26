"""生成 Campus Guard 品牌栅格素材：ICO、横版组合与 README 横幅。

前置：先运行 cargo run --release --example render_brand -- assets/brand/brand_mark.svg assets/brand/brand_mark.png 512
依赖：Pillow + Windows 系统字体（微软雅黑）。
"""

from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
BRAND = ROOT / "assets" / "brand"
FONT_CN = Path(r"C:\Windows\Fonts\msyhbd.ttc")
FONT_CN_REG = Path(r"C:\Windows\Fonts\msyh.ttc")
FONT_EN = Path(r"C:\Windows\Fonts\seguisb.ttf")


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
    draw.text((258, 48), "校园网自愈守护", font=font(FONT_CN, 68), fill=(11, 63, 130, 255))
    draw.text((262, 138), "CAMPUS GUARD", font=font(FONT_EN, 32), fill=(75, 123, 166, 255))
    draw.rounded_rectangle((262, 196, 382, 201), radius=2, fill=(18, 201, 140, 255))
    draw.text((396, 186), "低资源 · 全链路 · 防封友好", font=font(FONT_CN_REG, 20), fill=(107, 138, 168, 255))
    out = BRAND / "brand_lockup.png"
    canvas.save(out)
    print("Lockup:", out)


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(len(a)))


def build_banner() -> None:
    w, h = 1280, 320
    canvas = Image.new("RGBA", (w, h))
    px = canvas.load()
    c0, c1, c2 = (7, 28, 56), (11, 59, 114), (11, 110, 156)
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
        od.ellipse(box, outline=(125, 211, 252, 28), width=3)
    od.rectangle((0, 316, w, 320), fill=(18, 201, 140, 170))

    chips = [
        ("防封频控", 132, False),
        ("断线归因", 132, False),
        ("系统通知", 132, False),
        ("Wi-Fi 链路自愈", 152, True),
        ("多校扩展", 132, False),
    ]
    x = 290
    for label, width, mint in chips:
        if mint:
            od.rounded_rectangle((x, 248, x + width, 284), radius=18,
                                 fill=(18, 201, 140, 62), outline=(92, 242, 194, 150), width=1)
        else:
            od.rounded_rectangle((x, 248, x + width, 284), radius=18,
                                 fill=(255, 255, 255, 30), outline=(125, 211, 252, 90), width=1)
        x += width + 12
    canvas = Image.alpha_composite(canvas, overlay)

    mark = Image.open(BRAND / "brand_mark.png").convert("RGBA").resize((224, 224), Image.Resampling.LANCZOS)
    canvas.alpha_composite(mark, (48, 48))
    draw = ImageDraw.Draw(canvas)

    draw.text((286, 68), "校园网自愈守护", font=font(FONT_CN, 58), fill=(255, 255, 255, 255))
    draw.text((290, 146), "CAMPUS GUARD", font=font(FONT_EN, 27), fill=(125, 211, 252, 255))
    draw.text((290, 202), "低资源 Rust 桌面守护 · 门户认证与 Wi-Fi 链路全链路自愈",
              font=font(FONT_CN_REG, 21), fill=(207, 230, 247, 255))

    x = 290
    for label, width, mint in chips:
        fill = (209, 250, 229, 255) if mint else (224, 242, 254, 255)
        draw.text((x + 18, 254), label, font=font(FONT_CN, 17), fill=fill)
        x += width + 12

    out = BRAND / "brand_banner.png"
    canvas.convert("RGB").save(out)
    print("Banner:", out)


if __name__ == "__main__":
    build_ico()
    build_lockup()
    build_banner()
