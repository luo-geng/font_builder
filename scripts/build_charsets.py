#!/usr/bin/env python3
"""开发期字表生成脚本（运行时不执行，软件运行时通过 include_str! 内嵌静态 txt 完全离线）。

生成 4 个字池到 crates/core-template/assets/charset/：
- hanzi_simp_common.txt    简体常用 3500（通规一级全集，按真实语料字频降序）
- hanzi_simp_tgh_all.txt   通用规范全量扩展池（前缀 = 简体常用 3500，后接二级、三级）
- hanzi_trad_common.txt    繁体常用池（Big5 标准常用区 5401 字，按对应简体字频重排）
- hanzi_trad_ext.txt       繁体扩展池（前缀 = 繁体常用池，后接通规字对应的其它繁体写法）

约束：
- 所有池子用内置霞鹜文楷的 cmap 过滤（gid != 0），保证字帖上方一定印得出提示字，不出现空框。
- 外部资源默认强制走 socks5://127.0.0.1:30808（可用 --proxy 指定其它代理）。
"""

import argparse
import csv
import io
import os
import struct
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "crates/core-template/assets"
OUT_DIR = ASSETS / "charset"
FONT_PATH = ASSETS / "LXGWWenKai-Regular.ttf"
LOCAL_L1_PATH = ASSETS / "hanzi_level1_3500.txt"

URL_L1 = "https://raw.githubusercontent.com/shengdoushi/common-standard-chinese-characters-table/master/level-1.txt"
URL_L2 = "https://raw.githubusercontent.com/shengdoushi/common-standard-chinese-characters-table/master/level-2.txt"
URL_L3 = "https://raw.githubusercontent.com/shengdoushi/common-standard-chinese-characters-table/master/level-3.txt"
URL_FREQ = (
    "https://raw.githubusercontent.com/forfudan/chinese-characters-frequency/main/tables/"
    "%E5%85%AD%E5%84%84%E7%9F%A5%E4%B9%8E%E8%AA%9E%E6%96%99%E9%80%9A%E8%A6%8F%E6%BC%A2%E5%AD%97%E5%AD%97%E9%A0%BB%E8%A1%A8.csv"
)
URL_ST = "https://raw.githubusercontent.com/BYVoid/OpenCC/master/data/dictionary/STCharacters.txt"
URL_TS = "https://raw.githubusercontent.com/BYVoid/OpenCC/master/data/dictionary/TSCharacters.txt"


def fetch_text(url: str, proxy: str) -> str:
    cmd = ["curl", "-fsSL", "--max-time", "120"]
    if proxy:
        cmd += ["--proxy", proxy]
    cmd.append(url)
    out = subprocess.run(cmd, check=True, capture_output=True).stdout
    return out.decode("utf-8")


def parse_ttf_cmap(path: Path) -> dict[int, int]:
    """纯标准库解析 TTF cmap（format 4 与 format 12），返回 codepoint -> gid。"""
    data = path.read_bytes()
    num_tables = struct.unpack(">H", data[4:6])[0]
    cmap_off = None
    for i in range(num_tables):
        tag, _, toff, _ = struct.unpack(">4sIII", data[12 + 16 * i : 28 + 16 * i])
        if tag == b"cmap":
            cmap_off = toff
            break
    assert cmap_off is not None, "字体缺少 cmap 表"
    n = struct.unpack(">H", data[cmap_off + 2 : cmap_off + 4])[0]
    cmap: dict[int, int] = {}
    for i in range(n):
        _, _, sub_off = struct.unpack(">HHI", data[cmap_off + 4 + 8 * i : cmap_off + 12 + 8 * i])
        s = cmap_off + sub_off
        fmt = struct.unpack(">H", data[s : s + 2])[0]
        if fmt == 12:
            ng = struct.unpack(">I", data[s + 12 : s + 16])[0]
            for j in range(ng):
                sc, ec, sg = struct.unpack(">III", data[s + 16 + 12 * j : s + 28 + 12 * j])
                for cp in range(sc, ec + 1):
                    cmap[cp] = sg + (cp - sc)
        elif fmt == 4:
            seg_x2 = struct.unpack(">H", data[s + 6 : s + 8])[0]
            seg = seg_x2 // 2
            ends = struct.unpack(f">{seg}H", data[s + 14 : s + 14 + seg_x2])
            starts_off = s + 16 + seg_x2
            starts = struct.unpack(f">{seg}H", data[starts_off : starts_off + seg_x2])
            delta_off = starts_off + seg_x2
            deltas = struct.unpack(f">{seg}h", data[delta_off : delta_off + seg_x2])
            range_off_base = delta_off + seg_x2
            for k in range(seg):
                for cp in range(starts[k], min(ends[k], 0xFFFF) + 1):
                    if cp == 0xFFFF:
                        continue
                    ro = struct.unpack(">H", data[range_off_base + 2 * k : range_off_base + 2 * k + 2])[0]
                    if ro == 0:
                        gid = (cp + deltas[k]) & 0xFFFF
                    else:
                        addr = range_off_base + 2 * k + ro + 2 * (cp - starts[k])
                        g = struct.unpack(">H", data[addr : addr + 2])[0]
                        gid = 0 if g == 0 else (g + deltas[k]) & 0xFFFF
                    # format 12 优先（已经写入的补充平面不受影响）
                    if gid != 0 or cp not in cmap:
                        cmap[cp] = gid
    return cmap


def parse_opencc_dict(text: str) -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    for line in text.splitlines():
        if not line or line.startswith("#") or "\t" not in line:
            continue
        key, vals = line.split("\t", 1)
        targets = vals.split()
        if targets:
            out[key.strip()] = targets
    return out


def big5_common_5401() -> list[str]:
    """Big5 标准常用字区 0xA440..=0xC67E 共 5401 字（编码标准定义，离线解码）。"""
    chars = []
    for hi in range(0xA4, 0xC7):
        for lo in list(range(0x40, 0x7F)) + list(range(0xA1, 0xFF)):
            b = bytes([hi, lo])
            if b > b"\xc6\x7e":
                continue
            try:
                ch = b.decode("big5")
            except UnicodeDecodeError:
                continue
            if "\u4e00" <= ch <= "\u9fff":
                chars.append(ch)
    assert len(chars) == 5401 and len(set(chars)) == 5401, f"Big5 常用区字数异常: {len(chars)}"
    return chars


def dedupe(items: list[str]) -> list[str]:
    seen = set()
    out = []
    for ch in items:
        if ch not in seen:
            seen.add(ch)
            out.append(ch)
    return out


def write_pool(filename: str, chars: list[str]) -> None:
    assert all(len(c) == 1 and not c.isspace() for c in chars), f"{filename} 含空白或非法字符"
    assert len(chars) == len(set(chars)), f"{filename} 存在重复字"
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    (OUT_DIR / filename).write_text("".join(chars) + "\n", encoding="utf-8")
    print(f"{filename}: {len(chars)} 字")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--proxy", default=os.environ.get("CHARSET_PROXY", "socks5://127.0.0.1:30808"))
    args = parser.parse_args()

    l1_local = [c for c in LOCAL_L1_PATH.read_text(encoding="utf-8") if not c.isspace()]
    l1_ext = [c for c in fetch_text(URL_L1, args.proxy) if not c.isspace()]
    l2 = [c for c in fetch_text(URL_L2, args.proxy) if not c.isspace()]
    l3 = [c for c in fetch_text(URL_L3, args.proxy) if not c.isspace()]
    assert len(l1_local) == 3500 and set(l1_local) == set(l1_ext), "外部一级表与仓库一级 3500 不一致"
    assert len(l2) == 3000 and len(set(l2)) == 3000, "二级字数异常"
    assert len(l3) == 1605 and len(set(l3)) == 1605, f"三级字数异常: {len(l3)}"
    assert not (set(l1_local) & set(l2)) and not ((set(l1_local) | set(l2)) & set(l3)), "一二三级存在重叠"

    freq_csv = fetch_text(URL_FREQ, args.proxy)
    freq_rank: dict[str, int] = {}
    for row in csv.DictReader(io.StringIO(freq_csv)):
        ch = row["char"]
        if int(row["count"]) > 0 and ch not in freq_rank:
            freq_rank[ch] = len(freq_rank)

    st_map = parse_opencc_dict(fetch_text(URL_ST, args.proxy))
    ts_map = parse_opencc_dict(fetch_text(URL_TS, args.proxy))
    cmap = parse_ttf_cmap(FONT_PATH)
    has_glyph = lambda ch: cmap.get(ord(ch), 0) != 0

    # 排序辅助：语料里有字频的排前面，未收录的保持官方/原编码顺序排在末尾
    by_freq = lambda seq: sorted(seq, key=lambda ch: freq_rank.get(ch, len(freq_rank) + 10**6))

    # 1) 简体常用 3500（通规一级全集，字频序）
    l1_common = [c for c in by_freq(l1_local) if has_glyph(c)]
    assert len(l1_common) == 3500, f"一级常用字有霞鹜缺字被剔除: {3500 - len(l1_common)}"
    assert l1_common[0] == "的"

    # 2) 通用规范全量池：常用 3500 严格作前缀，后接二、三级（过滤霞鹜无字形生僻字）
    l2_sorted = [c for c in by_freq(l2) if has_glyph(c)]
    l3_sorted = [c for c in by_freq(l3) if has_glyph(c)]
    dropped_ext = (3000 - len(l2_sorted)) + (1605 - len(l3_sorted))
    print(f"二三级被霞鹜 cmap 过滤的字数（无提示字轮廓，不印空框）: {dropped_ext}，其中三级剔除 {1605 - len(l3_sorted)}")
    tgh_all = l1_common + l2_sorted + l3_sorted
    assert tgh_all[:3500] == l1_common

    # 3) 繁体常用池：Big5 常用 5401，按「对应简体字」的语料字频重排（同形字直接用自身字频）
    trad_big5 = big5_common_5401()
    trad_freq_key = {}
    for idx, t in enumerate(trad_big5):
        s = ts_map.get(t, [t])[0]  # 同形字不在 TSCharacters 中，fallback 为自身
        rank = freq_rank.get(s, len(freq_rank) + 10**6)
        trad_freq_key[t] = (rank, idx)
    trad_common = sorted([c for c in trad_big5 if has_glyph(c)], key=lambda t: trad_freq_key[t])
    print(f"繁体常用池字数: {len(trad_common)}（Big5 5401 中被霞鹜过滤 {5401 - len(trad_common)} 字）")

    # 4) 繁体扩展池：常用池作前缀 + 通规各级字的其它繁体写法（如 于->於、了->瞭）
    trad_seen = set(trad_common)
    trad_ext = list(trad_common)
    # 简体字遍历顺序按常用 3500 -> 二级 -> 三级，使扩展段也是高频简体对应的繁体优先
    for s in l1_common + l2_sorted + l3_sorted:
        for t in st_map.get(s, []):
            if t not in trad_seen and has_glyph(t):
                trad_seen.add(t)
                trad_ext.append(t)

    write_pool("hanzi_simp_common.txt", l1_common)
    write_pool("hanzi_tgh_level2.txt", l2_sorted)
    write_pool("hanzi_tgh_level3.txt", l3_sorted)
    write_pool("hanzi_simp_tgh_all.txt", tgh_all)
    write_pool("hanzi_trad_common.txt", trad_common)
    write_pool("hanzi_trad_ext.txt", trad_ext)
    print("简体常用前 30 字:", "".join(l1_common[:30]))
    print("繁体常用前 30 字:", "".join(trad_common[:30]))


if __name__ == "__main__":
    main()
