#!/usr/bin/env python3
"""开发期字体质量核查工具（仅开发使用，不参与软件运行）。

用 FreeType（Pillow 底层）与 fontTools 检查导出的 TTF 并渲染预览 PNG，方便肉眼核对：
- 空心字腔是否空心（如 口 o 日）
- 句号与汉字比例、字母下伸与基线
- 未收录字符是否回退到 .notdef 方框

用法：python3 scripts/render_preview.py <font.ttf> <output.png> [测试文本]
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont
from fontTools.ttLib import TTFont


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        sys.exit(1)
    font_path = Path(sys.argv[1])
    out_path = Path(sys.argv[2])
    sample1 = sys.argv[3] if len(sys.argv) > 3 else "中口日o O 中中"
    sample2 = sys.argv[4] if len(sys.argv) > 4 else "gyp , ， . 。！?"

    tt = TTFont(str(font_path))
    cmap = tt.getBestCmap()
    assert tt["OS/2"].fsType == 0, "fsType 应为 0（可自由安装嵌入）"
    names = []
    for rec in tt["name"].names:
        if rec.nameID in (1, 6):
            try:
                s = rec.toUnicode()
                if s not in names:
                    names.append(s)
            except Exception:
                pass
    print(f"表: {len(tt.keys())} 张, cmap 条目: {len(cmap)}, 字体名: {names}")

    im = Image.new("RGB", (1100, 340), (248, 250, 248))
    d = ImageDraw.Draw(im)
    f1 = ImageFont.truetype(str(font_path), 72)
    f2 = ImageFont.truetype(str(font_path), 40)
    d.text((20, 20), sample1, font=f1, fill=(25, 32, 40))
    d.text((20, 120), sample2, font=f1, fill=(25, 32, 40))
    d.text((20, 235), "0123456789 ABC abc , .", font=f2, fill=(25, 32, 40))
    # 基线参考线（72px 字号的基线约在 y=92）
    d.line((0, 92, 1100, 92), fill=(180, 220, 220), width=1)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    im.save(str(out_path))
    print(f"已输出 FreeType 预览图: {out_path}")


if __name__ == "__main__":
    main()
