# 手写字体工坊（Handwriting Font Studio）

一款 **100% 本地离线、跨 Windows / macOS / Linux** 的手写字体制作工具：把自己写在纸上的字变成可以安装到电脑里打字的 `.ttf` 字体。

不需要会书法，也不用写几千个字：先写一小批常用的英文字母、数字、标点和汉字（一两百字、十几分钟），立刻做出能用的字体；以后想打什么句子发现缺字，一键印一张补字小字帖补上就行。

---

## 它是怎么做到准确不错字的？

软件**完全不做 OCR 猜测**（绝不靠像素猜你写的是什么字）：

1. 软件导出的字帖 PDF 带有**四个角的实心黑定位块**和页脚**二维码（不可变的页码编号）**。
2. 扫描件导回来后，软件先识别四个角黑块做四点透视纠偏，再用纯 Rust 解码二维码，到本地字帖字典 `template_map.json` 里查「第几行第几列对应哪个 Unicode 字符」。
3. 字帖格子内部的基线/中线用了**高红值浅青色**印刷，提笔画时直接取 R 通道并按纸色比例阈值化，参考线会天然「掉色」消失，不会混进字腔里。
4. 同一个字写 2～3 次都可以保留成「第 1 次 / 第 2 次」多个候选，在检查器里点一下切换哪笔最好看。把别的项目的字帖误拖进来会被自动拦截，防止串字。

## 四步做出第一款字体

1. **起名字**：填一个中文字体名和英文名（系统自动生成合法的 PostScript 安装名）。建议第一次先选「先写 120 字试试」。
2. **印字帖**：粘贴或勾选想写的字，选格子纸（日常硬笔推荐「硬笔格」，软笔/毛笔选「毛笔大格」，补几个字用「补字格」），点「生成字帖 PDF」。
3. **收手迹**：把写好的字帖用扫描仪（或扫描 App 导出的 PDF）扫成 PDF，拖进窗口或点「选择扫描 PDF」。核对每页的识别结果，重复字默认「留作新写法」，点「收进字库」。
4. **看字导出**：
   - 在字形网格里过滤「还缺 / 汉字 / 拉丁 / 标点」，点任意一格可在右侧调「大小、高低、左右位置、字间距」和切换候选。
   - 也可以在底部「打字试试」输入一句话实时看效果；「还缺 X 个字」旁边一键生成只含这些缺字的补字 PDF。
   - 点右上角「导出字体 (.ttf)」得到可安装的字体文件。

## 打印和扫描最佳实践（直接影响效果）

- **纸张与缩放**：普通 A4 白纸。打印机缩放选 `100%` 或「适应页面」都能被四点纠偏自动校正，但**四个角的黑块绝对不能被裁掉**（黑块距离纸边预留了 12mm 安全边距）。
- **笔与墨水**：黑色或蓝黑色中性笔、钢笔、铅笔效果最好（浅青参考线在红通道下消失，黑蓝墨水保留最好）。
- **书写位置**：字底尽量落在方框内靠下的**横基线**附近，别压住方框黑线。写歪一点没关系，软件不会把每个字强行拉成一样高或一样大。
- **扫描模式**：建议 **300 DPI（或 400–600 DPI）、灰度或彩色模式**。尽量不要用扫描仪的 `1-bit 黑白二值` 模式，以免细笔道被二值化吃掉、或者浅色参考线被二值化成脏线。
- **家里有打印机喷墨偏淡？** 纯 Rust 渲染器 `hayro` 已内置处理 Flate、JPEG、CCITT G3/G4 和 JBIG2（含共享字典）的 PDF 解码，办公扫描仪导出的多页 PDF 可直接导入，不需要在电脑上装 poppler。

## 安装 `.ttf` 字体到你的系统

- **Windows**：双击 `.ttf` 文件 → 点「安装」（或右键「为所有用户安装」）。之后 Word、记事本、设计软件里都能找到你的字体英文名。
- **macOS**：双击 `.ttf` 文件会自动打开「字体册」→ 点「安装字体」。
- **Linux**：把 `.ttf` 复制到 `~/.local/share/fonts/` 后执行 `fc-cache -f`（GNOME 下也可直接右键字体文件「安装」）。

> 导出的字体是标准 TrueType（含 `.notdef`、cmap format 4/12、中英文名称表、可安装嵌入权限位 `fsType=0`），你可以自由安装、嵌入文档或商业使用你自己的字迹。

## 下载预编译包与未签名提示（macOS / Windows）

开源版本在 GitHub Releases 提供：
- Windows：`handwriting-font-studio-windows-x86_64.zip`
- macOS：`handwriting-font-studio-macos-arm64.dmg`（仅提供 Apple 芯片 arm64 预编译包；Intel Mac 可用源码 `cargo build --release -p app-gui` 自行构建）
- Linux（均含菜单启动项与图标）：`.deb`（Debian / Ubuntu，推荐 `sudo apt install ./handwriting-font-studio_<版本>_amd64.deb`）、`.rpm`（Fedora / RHEL 等，`sudo dnf install ./handwriting-font-studio-*.rpm`）、以及免安装 `.tar.gz`

因为开源项目没有购买商业代码签名证书，首次打开时系统会有安全提示：

- **Windows**：SmartScreen 蓝色提示页点击「更多信息」→「仍要运行」。
- **macOS**：Apple 芯片首次打开如提示「无法验证开发者 / 已损坏」，在「应用程序」里右键图标选「打开」；若仍被拦截，在终端执行一次（把路径换成你解压的位置）：
  ```bash
  xattr -cr "/Applications/手写字体工坊.app"
  ```

## 项目目录与隐私

每个字体项目就是电脑上的一个普通文件夹，随时可以用压缩包备份带走：

```text
<项目目录>/
├── project.json                  # 字体名称、度量参数、项目唯一 ID
├── glyphs.json                   # 每个字的候选列表、当前选用与位置微调（原子写入+备份）
├── templates/template_map.json   # 不可变字帖编号到格子字符的映射（只追加，永不覆盖）
├── glyphs/U+XXXX/<候选id>.svg    # 每个候选的矢量轮廓
└── templates_pdf/*.pdf           # 已导出的字帖 PDF
```

所有数据只存在你自己的电脑上，没有任何网络上传。

## 开发者构建（Rust）

- 需要 **Rust 1.101.0**（根目录 `rust-toolchain.toml` 已锁定，rustup 自动切换）。不要用 1.96 等旧版（GPUI 0.3 依赖较新的标准库 API）。
- **Linux 系统依赖**（Ubuntu / Debian）：
  ```bash
  sudo apt-get install -y libx11-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig1-dev libfreetype6-dev libvulkan-dev pkg-config
  ```
  本仓库开发机的 `.cargo/config.toml` 另配了 `target/syslibs` 软链回退路径（本机缺 `-dev` 包时可用），正常装好 `libxkbcommon-x11-dev` 的系统不受影响。
- **运行核心测试（纯 CPU、无需 GPU / 外部 PDF 工具）**：
  ```bash
  cargo test -p core-model -p core-template -p core-vision -p core-vector -p core-font
  ```
- **运行 GUI 测试**：`cargo test -p app-gui`（包含 `gpui-kit` 无头窗口交互测试与模拟扫描全流程测试）。
- **本地编译启动桌面软件**：`cargo run -p app-gui --bin handwriting-font-studio`。
- **本地打 Linux 包**：`bash scripts/package_linux.sh target/release/handwriting-font-studio v0.1.0 dist-linux`（装了 `dpkg-deb` 就产 `.deb`，装了 `rpmbuild` 就同时产 `.rpm`，另附 `.tar.gz`；CI 设 `REQUIRE_RPM=1` 保证 rpm 必产）。
- **开发期 FreeType 预览核查**（需 Python `Pillow` / `fontTools`）：
  ```bash
  python3 scripts/render_preview.py 你的字体.ttf 输出预览.png
  ```

三平台安装包由 GitHub Actions（`.github/workflows/release.yml`）在打 `v*` 标签时自动构建、测试、打包并发布到 Releases。

## 许可证与字体许可

- 本项目代码采用 **Apache License 2.0**（见 `LICENSE`）。
- 字帖提示字体内嵌**霞鹜文楷（LXGW WenKai）v1.530**，遵循 **SIL Open Font License 1.1**（许可见 `LICENSES/OFL-LXGWWenKai.txt`）。软件仅在生成字帖 PDF 时读取霞鹜文楷字形轮廓、画成矢量图形印在方框上方（不嵌入字体文件），保证各阅读器一致显示且不修改分发独立字体。
- GUI 基于 Zed 的 GPUI（Apache-2.0）与长桥 GPUI Kit（Apache-2.0，锁定 `=1.1.0`）。
