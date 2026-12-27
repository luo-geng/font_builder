# 第三方组件许可说明（Third-Party Notices）

本项目自身代码采用 **MIT License**（见根目录 `LICENSE`）。在构建与运行中使用了以下第三方组件，各自遵循其原许可证：

## 代码与运行库

- **GPUI**（Zed Industries, Inc.）：Apache License 2.0（文本见同目录 `Apache-2.0.txt`，原始版权头亦保留在该文件顶部）。
- **GPUI Kit / gpui-component**（Longbridge）：Apache License 2.0（文本见同目录 `Apache-2.0.txt`）。
- **hayro / visioncortex / kurbo / fontdb** 等 Rust 生态库：MIT 或 Apache-2.0 双许可（按 MIT 选用）。
- **printpdf**：MIT AND BSD-3-Clause 许可证（保留原版权声明）。
- **rqrr**：MIT 许可证（二维码解码）。

## 字体

- **霞鹜文楷（LXGW WenKai）v1.530**：Copyright 2021-2026 LXGW，采用 **SIL Open Font License 1.1** 及保留字体名附加许可（全文见同目录 `OFL-LXGWWenKai.txt`）。
  - 软件仅在生成字帖 PDF 时读取其字形轮廓、画成矢量图形印在方框上方，**不把霞鹜文楷作为独立可安装桌面字体嵌入 PDF 或分发修改版字体文件**。
  - 霞鹜文楷原始字体字节内嵌在程序二进制中，仅供软件在运行时读取轮廓画提示字使用，不作为独立桌面字体文件安装或分发。

## 内置字表数据（开发期整理内嵌）

以下字表整理结果以纯汉字序列文本内嵌在 `core-template/assets/charset/` 中（运行时零网络、零外部数据文件），生成脚本为开发期工具 `scripts/build_charsets.py`：

- **通用规范汉字表（2013）一级/二级/三级字表**（3500 + 3000 + 1605 = 8105 字）：教育部、国家语言文字工作委员会颁布的国家规范汉字集合（转录参考 `shengdoushi/common-standard-chinese-characters-table`），属规范标准事实集合。
- **繁体常用 5401 字**：取自 **Big5 编码标准常用字区（`0xA440–0xC67E`）** 的标准编码定义，离线解码导出。
- **六億知乎語料通規漢字字頻表**：来源 `forfudan/chinese-characters-frequency`，采用 **Apache License 2.0**（文本见同目录 `Apache-2.0.txt`）。仅在开发期用于确定汉字的使用频率排序，二进制内只保存排序后的纯汉字序列，不包含频次统计数值或原始语料。
- **OpenCC 简繁映射字典（`STCharacters.txt` / `TSCharacters.txt`）**：来源 `BYVoid/OpenCC`，采用 **Apache License 2.0**（文本见同目录 `Apache-2.0.txt`）。仅在开发期用于展开繁体字池，二进制内只保存展开去重后的纯汉字序列；**软件运行时不对文字做简繁转换**，简繁字符各自按 Unicode 码点独立存储。

## 用户本机自选提示字体

用户可以在「印字帖」页选择本机已安装的字体（或手动指定本机 `.ttf` / `.otf` / `.ttc` 文件）作为提示字样式。软件仅在本机读取其字形轮廓用于打印用户自己的练习字帖，**字体文件不嵌入 PDF、不打包进安装包、不离开用户电脑**。
