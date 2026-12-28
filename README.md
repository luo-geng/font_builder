# 手写字体工坊（Handwriting Font Studio）

<p align="left">
  <a href="https://github.com/luo-geng/font_builder/releases/latest"><img src="https://img.shields.io/github/v/release/luo-geng/font_builder?style=for-the-badge&label=Latest%20Release&labelColor=1F4D3A&color=2E7D5B&logo=github&logoColor=white" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-1F4D3A?style=for-the-badge&labelColor=163A2B" alt="License: MIT" /></a>
  <a href="https://github.com/luo-geng/font_builder/releases"><img src="https://img.shields.io/github/downloads/luo-geng/font_builder/total?style=for-the-badge&label=Downloads&color=2B4C3F&logo=github&logoColor=white&cacheSeconds=1800" alt="Downloads" /></a>
</p>

一款跨 Windows / macOS / Linux 的本地小工具：把你在纸上手写的字，做成电脑里能安装、能打字的手写字体。

- **完全离线**：所有文件只存在你自己的电脑上，不上传任何数据。
- **不会认错字**：软件不靠图片猜你写的是什么字，而是按字帖格子登记的位置对应字符，你写什么格子就是哪个字。
- **先做一小批就能用**：先写一两百个常用字（十几分钟）就能导出第一款字体，以后想补哪个字再补哪个。

## 效果预览

![软件界面：分类字库、勾选字格与右侧大小/高低/左右位置微调](assets/01软件界面.png)

| 纸上手写 → 扫描 PDF | 导出字体后打字排版效果 |
| :---: | :---: |
| ![扫描手稿：字帖四角定位块、格子基线参考线与页脚二维码](assets/02扫描手稿.png) | ![手稿打字效果：手写英文与汉字排成段落](assets/03手稿结果.png) |

## 名字怎么起、怎么改

新建、打开和改名这三件「管项目」的事全在顶栏：
- **新建项目**：点右上角 **「新建项目」**（全软件唯一的建项目入口），填中文名和英文名，选保存位置。新项目建好后「要手写的字」框默认是空的，由你自己挑第一批想写的字。
- **改当前项目的名字**：直接在顶栏左边的 **「中文」「英文」** 两个框里改，点旁边的 **「保存名称」**（或按回车）生效。任意页面都能随手改，不用跳页。
  - 改名只改字体名字，**项目编号不变，已经印好的字帖照常能扫进来**，二维码不受影响；「打开项目」列表里显示的名字也会一起更新。
  - 如果旧名字的字体已经安装到电脑里，改完名重新导出 `.ttf` 并重新安装，新名字才会替换进去。
- **打开 / 切换项目**：点右上角 **「打开项目」** 从最近项目列表里挑（详见下文「多个项目怎么管理」）。

## 三步做出你的字体

左栏从上到下就是这三步：**印字帖 → 收手迹 → 看字导出**。左侧导航下方有「这一步怎么做」，会跟着你当前选的那一步提示接下来点哪个按钮。

### 1. 印字帖
- **选要写的字**：「要手写的字」框默认留空，你可以直接在框里打字/粘贴，或点下方「快捷加字」按类别添加（**快捷加字只会放字库里还没写过的字**；同一个字想重写可手动打进框，收进来会留作新候选）。
  - 简体按《通用规范汉字表》分一级（3500）、二级（3000）、三级（1605）分批加；繁体分常用（5401）和扩展（6444）。旁边的「官方规范字表」按钮可以在浏览器打开国家公布的字表原文对照选字。
  - **简体和繁体放同一个项目就行**：「国」和「國」各写各的互不覆盖；「山、人」这种简繁同形字只写一次两边通用。
- **选纸并生成 PDF**：右边只选两种纸——**硬笔格**（每页 72 格，日常写和临时补字都用它，没写的空格扫描时自动跳过）或**毛笔格**（格子大，适合练大字）。（旧版本印过的「补字格」纸不受影响，照常能扫描收进字库。）
- 方框上方的提示字默认用内置霞鹜文楷，可点「更改提示字体」换成电脑里的其他中文字体。选好字后点 **「生成字帖 PDF」**，再点「打开 PDF 查看」或「所在文件夹」找出来用 A4 纸打印。

### 2. 收手迹
- 写完字后用扫描仪或手机扫描成 PDF，拖进「收手迹」页（也可以点按钮选文件，可多选）。
- 软件会自动摆正方向、找到每一页对应的格子、跳过没写的空格。核对页面后点底部 **「收进字库」**。
- **重写同一个字不会被覆盖**：默认会留作新候选（「第 1 次」「第 2 次」……），在「看字导出」选中字后一键切换，挑你最满意的一笔。
- 临时只想补一个字：点「收手迹」页的 **「拍照补一个字」**（或「粘贴照片补字」），或直接拖入一张写字照片，按提示输入对应的那个字即可。日常补一批缺字也可以直接用硬笔格印，没写的空格扫描时会自动跳过。

### 3. 看字导出与微调
- 网格默认列出全套分类字库：**写过的字**显示你的手迹；**没写的字**显示浅灰参照字并标「缺」，没写的字不会被导进字体。
- 顶行可按「全部 / 英文数字 / 一级 / 二级 / 三级 / 繁体 / 符号」筛选（「繁体」只列繁体特有的字，简繁同形的字在简体分级里）。右侧「搜字」框可以直接粘贴几个字（或输 `U+4E2D` 码点）跨全库找字。左上方「时间批次」可以按每次扫描/拍照的时间挑出一批字。
- **选择和调整分开放，不会找不到控件**：
  - 点字格左上角勾选框（或直接点字格）勾选/取消，可多选；点「全选当前」选中当前筛选下所有已写且未锁定的字，点网格空白处或「清空」取消全部勾选。
  - 所有调整控件固定在**右侧栏**，不管选 0 个、1 个还是多个字位置都不变：
    - **恰好选 1 个字**：三个滑块实时微调这一个字，下方可切换「第几次」候选、删除杂笔（手动点掉多扫进来的墨点/杂画）、恢复默认、拍照重写。
    - **选中多个字**：「统一为标准大小」一键把选中字拉齐到标准字高和位置（不会横向拉变形）；三个滑块松手后按比例/距离叠加到所有选中字上。
  - 「大小」「高低」「左右位置」**三个参数互不干扰**：改大小只绕字的中心放大缩小，字的中心位置不动。
  - 调满意的字选中后点右侧 **「锁定选中」**：字格右上角出现「锁」标，之后全选和批量调整都会自动跳过它，不怕被误改；想再改选中点「解锁选中」。
- **打字试试与一键补缺字**：底部「打字试试」实时用你的笔迹排出一句话看效果；如果右侧提示还缺哪几个字，点 **「一键加入印字帖」** 会把这些缺字放进「印字帖」输入框并自动跳过去（和框里已有的字去重），确认后生成字帖 PDF 打印即可，不用自己重抄缺字。
- **英文间距微调**：「打字试试」旁边的「英文间距微调」可以专门收紧或拉开某对字母（比如 `To`、`AV`）的距离，点「按笔迹生成推荐」能按你的笔迹轮廓自动估初值；导出的字体在 Word、Pages、Mac/Windows 排版里都会生效。
- 满意后点右上角 **「导出字体 (.ttf)」**。字体文件只包含你真正写好收进字库的字。

## 多个项目怎么管理

- **同一时间在一个窗口里编辑一个项目**。切换项目前，当前还没保存的大小/位置微调会自动帮你保存。
- 点右上角 **「打开项目」** 会弹出项目登记簿（列出你最近打开/新建过的项目）：
  - **添加多个项目**：点「选择文件夹添加（可多选）」，在系统选框里一次勾选多个项目文件夹就能一起加进来。
  - **打开其中一个**：直接点列表里的项目名称。
  - **批量管理**：勾选左侧小方框（或用「全选」）一次选多个：
    - **「移除记录」**：只是从列表里拿掉，**磁盘上的项目文件夹和手写笔迹一个字都不动**，以后还能再加回来。
    - **「删除文件夹…」**：会二次确认并把要删的文件夹路径列给你看，确认后才从电脑里**永久删除**（当前正在编辑的项目会自动跳过）。只是想整理列表请用「移除记录」。
- 最近项目列表存在电脑的应用配置目录里，和你的项目文件夹分开；卸载软件不会删掉你的项目目录。

## 写字、打印和扫描：这几条直接影响效果

| 环节 | 怎么做 | 千万别做 |
| :--- | :--- | :--- |
| **用笔** | 黑色、蓝黑墨水或铅笔（纯蓝笔也可以） | **红笔、橙笔、粉笔试**：这些颜色会被当成纸色滤掉，写出来收不到 |
| **落笔位置** | 把字底写在框内**偏下、稍深的那条横虚线**附近；更浅的中线和竖线只是帮你把握重心的 | 不要贴着外框黑线写；字帖四角的黑色小方块是电脑对齐用的，**千万别裁掉** |
| **打印** | A4 纸，`100%` 或「适应页面」都可以；彩色或黑白打印机都行，黑白机选普通「灰度 / 黑白」模式 | **不要开「纯黑白文本 / 线条增强 / 1-bit 二值化」打印模式**——会把浅灰参考线直接印成黑线混进你的字里 |
| **扫描** | 300–600 DPI，选 **彩色** 或 **灰度** | **不要用「1-bit 黑白二值」扫描**，同样会把参考线变成脏线 |
| **手机照片补字** | JPG / PNG 直接拖入；iPhone 拍的 `.heic` 先截图再点「粘贴截图」 | 直接选 `.heic` 原文件（暂不支持直接解码，按提示截图即可） |

### 为什么参考线扫描后会自己不见？为什么不靠猜？
- **认格子靠记号，不靠猜字**：四角黑块帮软件把纸面摆正对齐（纸放反了、侧放 90°/180°/270° 也能自动转回来），页脚二维码告诉软件这是哪张字帖，再到你项目里的登记表查「第几行第几列对应哪个字」。别的项目打印的纸会被自动认出来拦下，不会串库。
- **浅灰虚线自动「掉色」**：框里的虚线印得很浅，软件提取笔迹时只留颜色深的墨迹，浅灰线自然就消失了。字帖不用电脑给每个字单独拉框缩放，所以你写得大、写得小，甚至英文小尾巴往下伸，比例都原样保留。单字拍照因为没有尺子参照，会按字本身的类型（汉字、小写字母、句号等）放到合理大小，之后用右侧滑块微调就好。

## 下载安装与首次放行

在 [GitHub Releases](https://github.com/luo-geng/font_builder/releases) 下载对应系统的安装包（都是直接能用的安装文件，没有额外压缩包）：

- **Windows**：`handwriting-font-studio-windows-x86_64-setup.exe`（双击运行，默认装到 `C:\Program Files\HandwritingFontStudio`，所有账户可用，可在系统设置里卸载，卸载不动你的项目文件夹）。未买商业代码签名证书，首次运行如提示 SmartScreen，点「更多信息」→「仍要运行」，授权提示点「是」。
- **macOS（仅 Apple Silicon 芯片）**：`handwriting-font-studio-macos-arm64.dmg`，打开后拖进「应用程序」。首次在「应用程序」里**右键图标选「打开」**；若仍被拦截，在「终端」执行：
  ```bash
  xattr -cr "/Applications/手写字体工坊.app"
  ```
- **Linux**：提供 `.deb`（`sudo apt install ./xxx.deb`）和 `.rpm`（`sudo dnf install ./xxx.rpm`）。

### 导出的字体怎么安装？
- **Windows**：双击 `.ttf` 文件，点「安装」。
- **macOS**：双击 `.ttf` 文件，用「字体册」安装。
- **Linux**：复制到 `~/.local/share/fonts/` 文件夹后，在终端执行 `fc-cache -f`。

安装后在 Word、WPS、记事本、Pages 等软件里选你的字体名就能打字了（只包含你写过的字）。

## 项目文件夹与备份

每个字体项目就是一个普通文件夹，可以直接压缩成 zip 备份或拷到另一台电脑继续用（到另一台电脑后用「打开项目 → 选择文件夹添加」加进来即可）：

```text
<你的项目文件夹>/
├── project.json        # 字体名字、保存位置记录等基本信息
├── glyphs.json         # 每个字写了几次、选用哪一次、调好的大小位置、有没有锁定
├── kerning.json        # 英文间距微调设置（没调过就没有这个文件）
├── glyphs/             # 你的手迹矢量文件（按字符分小文件夹存放）
├── templates/          # 已印字帖的格子-字符对照表（软件自动维护）
└── templates_pdf/      # 生成过的字帖 PDF
```
手写笔迹文件自带 `.bak` 备份，软件写入时先写临时文件再替换，避免意外断电写坏一半文件。

---

## 开发者（普通用户可跳过）

### 环境与本地运行
- **工具链**：Rust `stable`（最低 1.100，`rust-toolchain.toml` 已指定 `channel = "stable"`；旧缓存先 `rustup update stable`），edition 2024。架构与开发规范见 [AGENTS.md](AGENTS.md)。
- **系统依赖**：
  - Linux（Ubuntu/Debian）：
    ```bash
    sudo apt-get install -y libx11-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig1-dev libfreetype6-dev libvulkan-dev pkg-config poppler-utils
    ```
    （`poppler-utils` 的 `pdftoppm` 只用于开发期对照测试，软件运行时用的是内置纯 Rust 渲染器，不依赖它。）
  - macOS：Xcode Command Line Tools（`xcode-select --install`）。
  - Windows：Visual Studio Build Tools（MSVC）。
- **常用命令**：
  ```bash
  cargo run -p app-gui --bin handwriting-font-studio   # 本地运行
  cargo test -p core-model -p core-template -p core-vision -p core-vector -p core-font  # 核心测试
  cargo test -p app-gui                               # GUI 无头测试（全部写临时目录，不写用户目录）
  ```
- 开发期核查与字表生成：
  - FreeType 渲染预览（需 Python `Pillow` / `fontTools`）：`python3 scripts/render_preview.py 字体.ttf 输出.png`
  - 重新生成内置字表（需联网，结果内嵌在 `core-template/assets/charset/*.txt`，运行时不联网）：`python3 scripts/build_charsets.py`
  - 修改 `assets/icon.svg` 后重生成图标：`cargo run -p core-vector --example export_icon -- assets/icon.svg assets`

### 本地打包（脚本与 CI 共用，版本参数默认 `auto` 自动读根目录 `Cargo.toml` 的 `version`）
- **macOS**（产出 `.app` 与 `.dmg`，仅 Apple Silicon）：
  ```bash
  cargo build --release -p app-gui --bin handwriting-font-studio
  bash scripts/package_macos.sh target/release/handwriting-font-studio auto dist/handwriting-font-studio-macos-arm64.dmg
  ```
- **Linux**（先 `sudo apt-get install -y dpkg rpm`；产出 `.deb` 与 `.rpm`，不打 `.tar.gz`）：
  ```bash
  REQUIRE_RPM=1 bash scripts/package_linux.sh target/release/handwriting-font-studio auto dist-linux
  ```
- **Windows**（先 `winget install NSIS.NSIS`；产出 NSIS `-setup.exe`，不打 zip）：
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package_windows.ps1
  ```
  注意 `installer_windows.nsi` 与 `package_windows.ps1` 必须保持 **UTF-8 with BOM** 编码。

### CI 与发版约定
- **分支与 CI**：远程默认分支是 `dev`；PR 目标分支只允许 `dev`；平时往 `dev` 推送代码不自动触发 CI。手动测试在本地跑上面的 `cargo test`，或在 GitHub 网页 **Actions → CI → Run workflow** 手动触发（目标为 `dev` 的 PR 或 `main` push 时也会自动跑 CI）。
- **版本号**：根目录 `Cargo.toml` 的 `[workspace.package] version` 是唯一来源，界面左下角版本号与三平台安装包版本都自动跟它走。
- **发版**（由维护者本人决定并执行，或当次明确指令代发）：改根目录 `Cargo.toml` 的 `version` 并同步 `Cargo.lock`，本地全量测试通过后提交并推送到 `dev`，再打带 `v` 前缀的同名 tag 推送触发 `release.yml`（例如 `git tag -a v0.5.0 -m "手写字体工坊 v0.5.0"` 后 `git push origin v0.5.0`）。流水线先校验 tag 与 `Cargo.toml` 版本一致，`test` 与三平台 `build` 并行跑完，`publish` 只在 tag 触发且测试打包全过时自动创建 GitHub Release 并附上全部安装包（`.dmg`、`-setup.exe`、`.deb`、`.rpm`）。

## 许可证

- 代码采用 **MIT License**（见 `LICENSE`）。
- 第三方组件：GPUI、GPUI Kit 为 Apache-2.0（见 `LICENSES/Apache-2.0.txt`、`LICENSES/ThirdParty-Notices.md`）。
- 默认提示字体霞鹜文楷 v1.530 遵循 SIL OFL 1.1 与保留字体名附加许可（见 `LICENSES/OFL-LXGWWenKai.txt`）：只在本地读取字形轮廓画成矢量图形印字帖，不嵌入 PDF、不打包成独立字体分发；选用用户本机其他字体时同理。
- 内置字表的排序与简繁映射参考了 Apache-2.0 许可的公开数据（字频语料统计与 OpenCC 字典），详见 `LICENSES/ThirdParty-Notices.md`。
