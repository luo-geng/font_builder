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

## 用户本机自选提示字体

用户可以在「印字帖」页选择本机已安装的字体（或手动指定本机 `.ttf` / `.otf` / `.ttc` 文件）作为提示字样式。软件仅在本机读取其字形轮廓用于打印用户自己的练习字帖，**字体文件不嵌入 PDF、不打包进安装包、不离开用户电脑**。
