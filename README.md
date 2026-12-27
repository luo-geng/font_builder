# 手写字体工坊（Handwriting Font Studio）

<p align="left">
  <a href="https://github.com/luo-geng/font_builder/releases/latest"><img src="https://img.shields.io/github/v/release/luo-geng/font_builder?style=for-the-badge&label=Latest%20Release&labelColor=1F4D3A&color=2E7D5B&logo=github&logoColor=white" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-1F4D3A?style=for-the-badge&labelColor=163A2B" alt="License: MIT" /></a>
  <a href="https://github.com/luo-geng/font_builder/releases"><img src="https://img.shields.io/github/downloads/luo-geng/font_builder/total?style=for-the-badge&label=Downloads&color=2B4C3F&logo=github&logoColor=white&cacheSeconds=1800" alt="Downloads" /></a>
</p>

<p align="left">
  <img src="https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows" />
  <img src="https://img.shields.io/badge/macOS-Apple%20Silicon-000000?style=flat-square&logo=apple&logoColor=white" alt="macOS" />
  <img src="https://img.shields.io/badge/Linux-deb%20%2F%20rpm-E95420?style=flat-square&logo=linux&logoColor=white" alt="Linux" />
  <img src="https://img.shields.io/badge/100%25-本地离线%20·%20零%20OCR-1F4D3A?style=flat-square" alt="100% 本地离线" />
</p>

一款 100% 本地离线、跨 Windows / macOS / Linux 的手写字体制作工具：把纸上的手写字变成可安装、可打字的 `.ttf` 字体。先写一两百个常用字（十几分钟）就能出第一款字体，之后通过补字 PDF 或单字拍照增量补字。

## 界面与效果预览

![软件界面：分类字库、字格锁定与右侧大小/高低/左右位置微调](assets/01软件界面.png)

| 纸上手写 → 扫描 PDF | 导出 TTF 后打字排版效果 |
| :---: | :---: |
| ![扫描手稿：字帖四角定位块、格子基线参考线与页脚二维码](assets/02扫描手稿.png) | ![手稿打字效果：手写英文与汉字排成段落](assets/03手稿结果.png) |

## 原理介绍

软件**不做 OCR**（绝不靠像素猜你写的是什么字）：

1. **字帖编号与定位**：生成的字帖 PDF 带四角实心黑定位块和页脚二维码（编码 `page_id`）。导入扫描 PDF 时，先识别四角黑块做四点透视纠偏，再用纯 Rust 解码二维码，到项目本地字典 `templates/template_map.json` 查「第几行第几列对应哪个 Unicode 字符」；其他项目的纸会因 `proj8` 项目前缀不匹配被直接拦截。
2. **浅灰虚线参考线「掉色」**：书写框内三条浅灰虚线中，76% 高度的下横虚线（稍深的 `#CCCCCC`，段长略连贯）是书写基线（精确映射到字体 `y = 0`，一眼可辨），50% 高度的中横虚线与竖虚线用更浅的 `#DCDCDC` 稀疏虚线仅供人眼把握字高与重心。定位、二维码、切格都不靠这三条线（切格按纠偏后的固定毫米几何内缩 5.5%）。提笔画时只取 **R 通道**按局部纸色比例阈值化（`R < bg_R × 0.72`），浅灰线 R 值（204 / 220）远高于阈值（约 170）会判为白底消失，黑/蓝黑墨水、铅笔保留为笔画。参考线刻意用 R=G=B 的中性浅灰而不是浅青：彩色扫描看 R 通道，黑白打印机按任何灰度公式转换都得同一灰度值（约 20% / 14% 黑度），不会像浅青那样在黑白驱动下被亮度冲淡成 6.8% 而断线消失。
3. **不做逐字紧框拉伸**：字帖格子采用固定 `cell_inner -> em_box` 仿射映射，保留写大写小、字母下伸与点号高度的真实比例。单字拍照没有物理比例尺，软件只按你输入字符的类型给初始落位（汉字高、小写字母 x 字高、标点较小），再由滑块微调，不会把小点统一拉满字身框。
4. **PDF 解析**：内置纯 Rust 渲染器 `hayro` 解码 Flate、JPEG、CCITT G3/G4、JBIG2 编码的扫描 PDF，用户机器无需安装 poppler。

## 业务功能与使用

### 四步做出字体

1. **起名字**：填中英文名称（自动生成合法 PostScript 名）。创建前可预览默认保存目录并点「更改位置」自选（默认在系统「文档/手写字体工坊」下）。新建项目只有一个「新建项目」按钮，默认先排好英文数字和一级常用字前 300 字作起步；表单内提供「查看规范汉字表官方原文」按钮，点开可在浏览器里对照《通用规范汉字表》原文学习选字。**顶栏随时有「新建项目」「打开项目」按钮**；已经打开项目后，左栏「起名字」页也有「新建项目」入口，进入后可用「返回当前项目」取消新建，不影响当前项目。
2. **印字帖**：快捷加字按四行标签对齐：**英文数字**（62 个字母数字）、**简体**（按官方一/二/三级分级）、**繁体**（常用与扩展池）、**符号**（中英标点与常用符号）；「快捷加字」标题右侧有「官方规范字表」按钮，可在浏览器打开国家规范字表原文对照。内置字池按字频/常用度排序，分批加、分批印，写完一批回来接着加新字：
   - 简体字池按《通用规范汉字表》官方三级分级参考：**一级** 3500 常用字（字频排序，先写「的、是、一、不…」，+100 / +300）、**二级** 3000 次常用字（+100）、**三级** 1605 特定领域用字（+100）。
   - 繁体字池：繁体常用 5401（Big5 常用字区，按对应简体字频重排）+ 繁体扩展池（6444 字，含常用繁体与规范字对应的其它繁体写法）。
   - **简体和繁体放在同一个项目里即可，不用分两个工程**：TTF 按 Unicode 码点映射（如「国 U+56FD」与「國 U+570B」是不同字形槽位，各写各的互不覆盖）；「山、人、水」这类简繁同形字只写一次，简繁输入都能显示你的笔迹。
   - 方框上方提示字默认用内置霞鹜文楷（简体、繁体提示字都覆盖），也可在「更改提示字体」换用系统默认中文字体、本机其他支持中文的字体或指定 `.ttf / .otf / .ttc` 文件（只画矢量轮廓、不嵌字体，缺字回退霞鹜），右侧示意图同步预览。点「生成字帖 PDF」。
3. **收手迹**：拖入扫描 PDF 核对后点「收进字库」。临时补单个字可点「拍照补一个字」「粘贴照片补字」或直接拖入 JPG/PNG 照片。
4. **看字导出**：工程默认就是按分类分级的全套字，**不随印过多少张字帖变化，也没有书写进度一说**。网格顶部按「全部 / 英文数字 / 一级 / 二级 / 三级 / 繁体 / 符号」分类分级查看（一/二/三级为《通用规范汉字表》简体分级字池；「繁体」只列繁体专属字、如「國、體」，「山、人」等简繁同形字在一级等简体分级中，不在繁体里重复出现）：写过的字显示你的手迹，没写的显示浅灰参照字（右下角标「缺」，未写的不参与选择）。调单个字时三个参数互不干扰：「大小」只绕字的中心缩放（「高低」「左右位置」的数值保持不变），「高低」「左右位置」则直接控制字中心往上/下、左/右挪多少单位（与被放大倍数无关）。网格上方的固定工具条只管选择：点字格即可勾选/取消（可一次选多个），点「全选当前」选中当前筛选或搜索结果下所有已手写且未锁定的字，点「清空」或点字格旁空白取消全部选择。**所有调整控件都固定在右侧栏**：上方是唯一的「统一为标准大小」按钮和「锁定选中/解锁选中」按钮，下面始终是「大小 / 高低 / 左右位置」三个控制条。恰好选中 1 个字时滑块直接实时调这一个字（并显示它的预览、候选和删除杂笔/恢复默认/拍照重写）；选中多个字时右侧不显示单字预览和长段说明，但「统一为标准大小」和三个控制条照常都在（多选滑块松手后应用到全部选中字并复位，大小绕各字中心缩放，锁定字自动跳过）；选 0 个字时三个滑块置灰显示在原位。字格位置不随选中数量重排；「时间批次」可按每次扫描/拍照导入时间筛选字格（想调整某一批：点批次 → 全选当前 → 统一为标准大小）。分类行右侧还有**搜字框**：输入或粘贴一个或多个字（也支持 `U+4E2D` 码点）即可跨全字库快速找到它们，点「清除」恢复分类筛选，搜索时勾选保留，方便分批处理。字格之间或旁边的空白处单击可**取消全部选择**（不用专门点「清空」）。已经调满意的字可选中后点上方「**锁定选中**」（字格右上角出现「锁」标，状态存在工程文件里）：之后「全选当前」不会选它、任何统一大小或批量微调都会跳过它（即使手动选中也跳过），重新选中点「解锁选中」即可恢复修改；只选中一个锁定字时滑块也会锁住并给出提示；底部「打字试试」实时预览并一键生成缺字补字 PDF；右上角「导出字体 (.ttf)」导出可安装字体（只导出你已写好、有手迹的字形）。重复导入同一字默认保留为「第 1 次 / 第 2 次」候选。
   - **英文间距微调（字偶距 / Kerning）**：「打字试试」右侧「英文间距微调」可给特定英文搭配（如 `To`、`AV`）单独收紧或拉开间距，在字体 `GPOS` 表的 `kern` 特性中导出（Mac/Windows/排版软件通用）。它只作用于指定的一对字的间距，不会改动单个字的宽度；点「按笔迹生成推荐」按当前手写轮廓自动估算初值，手动调过的字对重算时不会被覆盖。字母搭配为主，另带少量高频引号/标点搭配，中文全角不参与。

### 拍照补字与打印扫描要点

- **拍照补字**：输入 1 个字符 + 照片（选文件、拖入或粘贴剪贴板截图），在带基线稿纸上微调位置；收进后显示新写法但保留旧候选可随时切回。**不写自动识图猜字**。
  - `.heic` 照片不内置解码：先截图再点「粘贴截图」（自动转 PNG），或另存为 JPG。
- **笔色**：用黑色、蓝黑墨水或铅笔（纯蓝也可），**禁用红/橙/粉色笔**（高 R 值会在 R 通道被当成纸色滤掉）。
- **打印**：A4 纸，`100%` 或「适应页面」均可，四角黑块不能裁掉。每张字帖顶部印有两行写法提示：把字底对齐框内偏下、稍深的横虚线（落笔基线）附近，字写在格子中间；更浅的十字虚线只帮定位，扫描后自动消失。**彩色打印机、黑白打印机都可以直接打**：黑白打印机选普通「灰度 / 黑白」模式即可，**不要开「纯黑白文本 / 线条增强 / 1-bit 二值化」打印模式**（那会把参考线直接打成黑线混进笔画）。
- **扫描**：300–600 DPI、彩色（24-bit）或 8-bit 灰度；**不要用 1-bit 黑白二值扫描**（会把参考线阈值化成脏线混进字）。

### 项目目录与导出字体安装

每个字体项目是一个普通文件夹，全本地保存、不上传网络，可直接压缩备份：

```text
<项目目录>/
├── project.json                  # 字体名称、度量参数、项目 ID、提示字字体设置（可选）
├── glyphs.json                   # 候选列表、当前选用与位置微调（原子写入 + .bak 备份）
├── kerning.json                  # 英文字偶距微调（auto 自动初值 + manual 手动覆盖，可选）
├── templates/template_map.json   # 不可变页码编号到格子字符映射（只追加）
├── glyphs/U+XXXX/<候选id>.svg    # 候选矢量轮廓
└── templates_pdf/*.pdf           # 已导出的字帖 PDF
```

导出的标准 TrueType（含 `.notdef`、cmap 4/12、`fsType=0`，有 Kerning 设置时含 `GPOS` `kern` 表）安装方式：Windows 双击 `.ttf` 点安装；macOS 双击用「字体册」安装；Linux 复制到 `~/.local/share/fonts/` 后 `fc-cache -f`。

## 下载预编译包与未签名放行

GitHub Releases 提供三种安装包（附件均为原始安装包，不带 `.zip` / `.tar.gz`）：
- **Windows**：`handwriting-font-studio-windows-x86_64-setup.exe`（NSIS 安装器，UAC 授权后默认装 `C:\Program Files\HandwritingFontStudio` 所有账户可用，可在系统设置中卸载；卸载不动项目目录）。
- **macOS**：`handwriting-font-studio-macos-arm64.dmg`（挂载后拖进「应用程序」，仅 Apple Silicon）。
- **Linux**：`.deb`（`sudo apt install ./xxx.deb`）与 `.rpm`（`sudo dnf install ./xxx.rpm`）。

未购买商业代码签名证书时的首次放行：
- **Windows**：SmartScreen 点「更多信息」→「仍要运行」，UAC 点「是」。
- **macOS**：在「应用程序」里右键图标选「打开」；仍被拦截则执行 `xattr -cr "/Applications/手写字体工坊.app"`。

## 开发：构建与测试

- **工具链**：Rust `stable`（最低 1.100，`rust-toolchain.toml` 指定 `channel = "stable"`；旧缓存先 `rustup update stable`）。
- **系统依赖**：
  - Linux（Ubuntu/Debian）：
    ```bash
    sudo apt-get install -y libx11-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig1-dev libfreetype6-dev libvulkan-dev pkg-config poppler-utils
    ```
  - macOS：Xcode Command Line Tools（`xcode-select --install`）。
  - Windows：Visual Studio Build Tools（MSVC）。
- **常用命令**：
  ```bash
  cargo run -p app-gui --bin handwriting-font-studio   # 本地运行
  cargo test -p core-model -p core-template -p core-vision -p core-vector -p core-font  # 核心测试（纯 CPU；有 pdftoppm 时顺带跑 Poppler 对照）
  cargo test -p app-gui                               # GUI 无头测试（全用临时目录，不写用户目录）
  ```
- 开发期 FreeType 渲染核查（需 Python `Pillow` / `fontTools`）：`python3 scripts/render_preview.py 字体.ttf 输出.png`。
- 开发期字表生成（不随运行时执行，软件内嵌生成好的 `assets/charset/*.txt`）：`python3 scripts/build_charsets.py`（需联网走代理下载公开字频与映射数据，全部字经霞鹜 cmap 过滤确保提示字可印）。
- 图标源文件为 `assets/icon.svg`，修改后用下面命令重新生成 `icon.png` 与 `icon.ico`：
  ```bash
  cargo run -p core-vector --example export_icon -- assets/icon.svg assets
  ```

## 开发：本地打包（各平台原生打包，本地与 CI 共用脚本）

三个打包脚本版本参数都支持 `auto`（省略时默认 `auto`），自动读根目录 `Cargo.toml` 的 `version`：

```bash
# macOS（系统自带 hdiutil/codesign/sips/iconutil，产出 .app + .icns 并打 .dmg）
cargo build --release -p app-gui --bin handwriting-font-studio
bash scripts/package_macos.sh target/release/handwriting-font-studio auto dist/handwriting-font-studio-macos-arm64.dmg

# Linux（Ubuntu/Debian 先 sudo apt-get install -y dpkg rpm；产出 .deb 与 .rpm，无 tar.gz）
REQUIRE_RPM=1 bash scripts/package_linux.sh target/release/handwriting-font-studio auto dist-linux

# Windows（PowerShell，先 winget install NSIS.NSIS 装一次；产出 NSIS setup.exe，无 zip）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package_windows.ps1
```

- **CI 的 Linux 包为什么固定 `ubuntu-22.04` 而不换 Debian 13**：GitHub 官方 runner 无 `debian-13` 标签；且 glibc 向前兼容——Ubuntu 22.04（glibc 2.35）构建的包能在 Debian 12（2.36）、Debian 13（2.41）和新版 Ubuntu 直接运行，反过来用 Debian 13 打包会在 Ubuntu 22.04 报 `GLIBC_2.xx not found`。
- **Windows NSIS 脚本注意**：`installer_windows.nsi` 与 `package_windows.ps1` 须为 UTF-8 with BOM；CI 使用仓库 `third_party/nsis-3.10.zip`（内置官方原样包，解压前强制校验 SHA256）避免 SourceForge 多镜像下载不一致。

## CI 触发、版本同步与发版

- **分支与 CI 触发（已拍板）**：PR 只允许合到 `dev`；`ci.yml` 仅在「目标分支为 `dev` 的 PR」或「`main` push」时跑测试，**平时推 `dev` 不触发 CI**。需要手动测试时在本地跑上面的 `cargo test`，或在 GitHub 网页 **Actions → CI → Run workflow** 手动触发。
- **版本号单一真源**：根目录 `Cargo.toml` `[workspace.package]` 的 `version` 是唯一来源。界面左下角版本号（`env!("CARGO_PKG_VERSION")`）与三个平台的安装包版本（`auto` 读 `Cargo.toml`）全部自动跟它同步，无需手改多处。
- **发版流程（合并到 `main` 与打 tag 发布由维护者本人执行）**：
  1. 把 `Cargo.toml` 的 `version` 改为目标版本（如 `0.2.0`），跑测试后提交，走 PR 合入 `dev`（或由维护者决定合入 `main`）。
  2. 维护者自己打同名 tag（必须带 `v` 前缀）并推送：
     ```bash
     git tag -a v0.2.0 -m "手写字体工坊 v0.2.0"
     git -c http.version=HTTP/1.1 -c http.postBuffer=10485760 push origin v0.2.0
     ```
     （`http.version=HTTP/1.1` 参数用于本地代理网络防 HTTP/2 上传断流，直连环境可直接 `git push origin v0.2.0`。）
- **`release.yml` 结构与缓存策略（全云端构建）**：
  - **`test` 与 `build` 并行 job**：`test` 在独立机器跑 debug `cargo test` 把关；`build` 在独立机器直接 `cargo build --release` 并调打包脚本，避免同机先 test 后 build 把依赖编两遍。打包前校验 `tag == "v" + Cargo.toml version`，不一致直接拒绝发布。
  - **`publish` job**：`needs: [test, build]` 且仅 `refs/tags/` 触发才执行（自动 `checkout` 并带 `--repo` 调 `gh release`），手动 `workflow_dispatch` 触发只跑 `test`/`build` 上传测试产物、**绝不创建 Release**。
  - **缓存与慢发版**：使用锁定完整 commit SHA 的 `Swatinem/rust-cache` 缓存第三方依赖编译产物（不缓存 workspace 业务代码）。GitHub 平台规定缓存连续 7 天未访问会强制删除（平台规则不可关闭），因此流水线**不依赖缓存提速**：7 天内补跑命中缓存几分钟出包，超过 7 天过期后靠并行各编一遍的结构稳定约 10 来分钟完成。若 macOS job 因官方池容量不足排队超时被取消（注解提示 `capacity constraints`），在对应 Run 页面点 **Re-run failed jobs** 只补跑失败平台即可。

## 许可证

- 代码采用 **MIT License**（见 `LICENSE`）。
- 第三方组件：GPUI、GPUI Kit 为 Apache-2.0（文本与说明见 `LICENSES/Apache-2.0.txt`、`LICENSES/ThirdParty-Notices.md`）。
- 默认提示字体霞鹜文楷 v1.530 遵循 SIL OFL 1.1 与保留字体名附加许可（见 `LICENSES/OFL-LXGWWenKai.txt`）：软件只在本地读取字形轮廓画成矢量图形印字帖，不嵌入 PDF、不把修改版作为独立桌面字体分发；选用用户本机其他字体时同理不打包字体文件。
- 内置字表中的字频排序与简繁映射参考了 Apache-2.0 许可的公开数据（字频语料统计与 OpenCC 字典），仅内嵌排序/筛选后的纯汉字序列，详见 `LICENSES/ThirdParty-Notices.md`。
