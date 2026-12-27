# 手写字体工坊（Handwriting Font Studio）

作者：**骆庚** · 仓库：**https://github.com/luo-geng/font_builder**

一款 **100% 本地离线、跨 Windows / macOS / Linux** 的手写字体制作工具：把自己写在纸上的字变成可以安装到电脑里打字的 `.ttf` 字体。

不需要会书法，也不用写几千个字：先写一小批常用的英文字母、数字、标点和汉字（一两百字、十几分钟），立刻做出能用的字体；以后想打什么句子发现缺字，可以**一键生成补字 PDF 打印再扫**，也可以**临时在纸上写一个字拍张照片，填上字符直接收进字库**。

---

## 它是怎么做到准确不错字的？

软件**完全不做 OCR 猜测**（绝不靠像素猜你写的是什么字）：

1. 软件导出的字帖 PDF 带有**四个角的实心黑定位块**和页脚**二维码（不可变的页码编号）**。
2. 扫描件导回来后，软件先识别四个角黑块做四点透视纠偏，再用纯 Rust 解码二维码，到本地字帖字典 `template_map.json` 里查「第几行第几列对应哪个 Unicode 字符」。
3. 字帖格子内部的浅青色「两横一竖」参考线（下方横线是对齐字体 `y=0` 的基线、中间横线是腰线、中间竖线是竖中线）用**高红值浅青色 `#D8F6FA`** 印刷，提笔画时只取 R 通道并按纸色比例阈值化，参考线会天然「掉色」消失；定位、二维码、切格都不靠这三条线。
4. 拍照补单个字时，软件也**绝不猜照片里写的是什么字**，只处理你在界面上输入的那 1 个字符和你给的照片。
5. 同一个字写 2～3 次都可以保留成「第 1 次 / 第 2 次」多个候选，在检查器里点一下切换哪笔最好看。把别的项目的字帖误拖进来会被自动拦截，防止串字。

## 四步做出第一款字体

1. **起名字**：填中文字体名和英文名（自动生成合法的 PostScript 安装名）。**创建前就能看到默认保存位置并点「更改位置」换到任意文件夹**（默认在系统「文档/手写字体工坊」下）。建议第一次先选「先写 120 字试试」。
2. **印字帖**：粘贴或勾选想写的字，选格子纸（日常硬笔选「硬笔格」，毛笔选「毛笔大格」，补几个字用「补字格」）。方框上方的**提示字字体**默认是清晰的内置霞鹜文楷，也可以点「更改提示字体」换用**电脑系统默认中文字体**或**本机任何支持中文的字体**（含手动选 `.ttf / .otf / .ttc` 字体文件），右侧示意图会同步显示实际效果。选好点「生成字帖 PDF」。
3. **收手迹**：把写好的字帖扫成 PDF 拖进来（或点「选择扫描 PDF」），核对每页识别结果后点「收进字库」。**临时只写了一个字**：直接点「拍照补一个字」（或把 JPG/PNG 照片拖进页面），在校样面板里确认字符和笔迹位置再点「收进字库」。
4. **看字导出**：
   - 在字形网格里过滤「还缺 / 汉字 / 拉丁 / 标点」，点任意一格可在右侧调「大小、高低、左右位置、字间距」和切换候选，也可以点「拍照重写这个字」重拍一笔。
   - 底部「打字试试」输入一句话实时看效果；「还缺 X 个字」旁边可一键生成补字 PDF。
   - 点右上角「导出字体 (.ttf)」得到可安装的字体文件。

### 拍照补字的贴心提示

- 校样面板左侧输入**这是哪个字（1 个字符）**，放好照片（「选择照片」、拖入照片、或点「粘贴截图或照片」直接粘贴电脑截图）。右侧稿纸上的笔迹会有「落墨显影」效果并落在浅青基线上，下面还有「山、河」两个范字跟你新写的字排在同一基线上比大小高低。
- 软件按你输入的字符类型给合理的初始大小（汉字大、小写字母中等、标点较小），用滑块微调到你满意即可。**收进字库后会把这次写法存为「第 N 次」并显示出来，原来的写法完整保留在「第 1 次」可随时切回**。
- **iPhone 拍的 `.heic` 照片**：软件不内置 HEIC 解码。最简单的办法是在电脑上打开照片**截个屏再点「粘贴截图或照片」**（截图粘贴会自动转成 PNG），或者把照片另存为 JPG。

## 打印和扫描最佳实践（直接影响效果）

- **纸张与缩放**：普通 A4 白纸。打印机缩放选 `100%` 或「适应页面」都能被四点纠偏自动校正，但**四个角的黑块绝对不能被裁掉**（黑块距离纸边预留了 12mm 安全边距）。
- **笔与墨水**：黑色或蓝黑色中性笔、钢笔、铅笔效果最好（浅青参考线在红通道下消失，黑蓝墨水保留最好，纯蓝笔也可以）。**千万不要用红笔、橙笔、粉笔记号笔写字**——它们的红光成分高，在红通道提取时会被当成白纸一起滤掉！
- **书写位置**：字底尽量落在方框内靠下的**浅青横基线**附近，别压住方框黑线。写歪一点没关系，软件不会把每个字强行拉成一样高或一样大。
- **扫描模式**：建议 **300 DPI（或 400–600 DPI）、彩色（24-bit）或灰度（8-bit）模式**。尽量不要用扫描仪的 `1-bit 黑白二值` 模式，以免浅青参考线被硬件阈值化成脏线、或细笔道被吃掉。
- **家里有打印机喷墨偏淡？** 纯 Rust 渲染器 `hayro` 已内置处理 Flate、JPEG、CCITT G3/G4 和 JBIG2（含共享字典）的 PDF 解码，办公扫描仪导出的多页 PDF 可直接导入，不需要在电脑上装 poppler。

## 安装 `.ttf` 字体到你的系统

- **Windows**：双击 `.ttf` 文件 → 点「安装」（或右键「为所有用户安装」）。之后 Word、记事本、设计软件里都能找到你的字体英文名。
- **macOS**：双击 `.ttf` 文件会自动打开「字体册」→ 点「安装字体」。
- **Linux**：把 `.ttf` 复制到 `~/.local/share/fonts/` 后执行 `fc-cache -f`（GNOME 下也可直接右键字体文件「安装」）。

> 导出的字体是标准 TrueType（含 `.notdef`、cmap format 4/12、中英文名称表、可安装嵌入权限位 `fsType=0`），你可以自由安装、嵌入文档或商业使用你自己的字迹。

## 下载预编译包与未签名提示（macOS / Windows）

**怎么退出软件**：直接点窗口左上角的红色关闭按钮（Windows / Linux 是右上角的 × 关闭按钮），或者按快捷键 `Cmd+Q`（Windows / Linux 为 `Ctrl+Q`）——整个程序会直接退出，不会只关掉窗口还把进程留在 Dock 或后台里。

开源版本在 GitHub Releases 提供（**只发安装包本身，不额外套 `.zip`**）：

- **Windows**：`handwriting-font-studio-windows-x86_64-setup.exe`（NSIS 安装器：双击弹出 **UAC 管理员授权**确认后，默认安装到 **`C:\Program Files\HandwritingFontStudio`**，**这台电脑上的所有 Windows 账户都能用**；向导里可改安装盘或目录，如改到 `D:\...` 仍需管理员权限。自动在公共桌面和开始菜单建快捷方式，可在「设置 → 应用」里卸载；卸载只删程序文件，不会动你的字体项目文件夹）。
- **macOS**：`handwriting-font-studio-macos-arm64.dmg`（双击挂载后把「手写字体工坊」拖进「应用程序」文件夹即可；仅提供 Apple Silicon arm64 预编译包，Intel Mac 可用源码 `cargo build --release -p app-gui` 自行构建）。
- **Linux**：`.deb`（Debian / Ubuntu，推荐 `sudo apt install ./handwriting-font-studio_<版本>_amd64.deb`）和 `.rpm`（Fedora / openSUSE / RHEL 等，`sudo dnf install ./handwriting-font-studio-*.rpm`），均含菜单启动项与图标，**不含 `.tar.gz`**。`.rpm` 在 Fedora/openSUSE 上如提示缺图形运行库，按提示安装对应 `libX11`、`libxkbcommon`、`libvulkan`、`fontconfig`、`freetype` 包即可。

因为开源版本没有购买商业代码签名证书，首次打开时系统会有安全提示：

- **Windows**：SmartScreen 蓝色提示页点击「更多信息」→「仍要运行」，接着 UAC 用户账户控制弹窗点「是」，然后正常走安装向导（默认 `C:\Program Files\HandwritingFontStudio`）。
- **macOS**：拖进「应用程序」后首次打开如提示「无法验证开发者」，在「应用程序」里**右键图标选「打开」**；若仍被拦截，在终端执行一次：
  ```bash
  xattr -cr "/Applications/手写字体工坊.app"
  ```

## 项目目录与隐私

每个字体项目就是电脑上的一个普通文件夹，随时可以用压缩包备份带走：

```text
<项目目录>/
├── project.json                  # 字体名称、度量参数、项目唯一 ID、选用的提示字字体（可选）
├── glyphs.json                   # 每个字的候选列表、当前选用与位置微调（原子写入+备份）
├── templates/template_map.json   # 不可变字帖编号到格子字符的映射（只追加，永不覆盖）
├── glyphs/U+XXXX/<候选id>.svg    # 每个候选的矢量轮廓
└── templates_pdf/*.pdf           # 已导出的字帖 PDF
```

所有数据只存在你自己的电脑上，没有任何网络上传。界面左侧底部也常驻了软件简介、作者（骆庚）和仓库地址，点击「打开仓库」可直接用浏览器访问。

## 开发者构建（Rust 稳定版）

- 需要 **Rust 稳定版（stable，最低 1.100）**：根目录 `rust-toolchain.toml` 写的是 `channel = "stable"`（GPUI 0.3 的宏用到了 Rust 1.100 才稳定的 `str::trim_prefix`）。如果你本机 rustup 缓存的 stable 较旧，先执行一次 `rustup update stable`。
- **Linux 系统依赖**（Ubuntu / Debian）：
  ```bash
  sudo apt-get install -y libx11-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig1-dev libfreetype6-dev libvulkan-dev pkg-config poppler-utils
  ```
- **macOS / Windows 系统依赖**：macOS 用 Xcode Command Line Tools（`xcode-select --install`）即可；Windows 用 Visual Studio Build Tools（MSVC）+ Rust MSVC 工具链。
- **运行核心测试（纯 CPU，无需 GPU）**：
  ```bash
  cargo test -p core-model -p core-template -p core-vision -p core-vector -p core-font
  ```
  （装了 `poppler-utils` 即 `pdftoppm` 时会顺带跑 Poppler 阅读器对照测试，没装会自动跳过该项对照。）
- **运行 GUI 测试**：`cargo test -p app-gui`（包含 `gpui-kit` 无头窗口交互测试与模拟扫描全流程测试；测试全部使用临时目录，不会往你的用户目录写文件）。
- **本地编译启动桌面软件**：`cargo run -p app-gui --bin handwriting-font-studio`。
- **开发期 FreeType 预览核查**（需 Python `Pillow` / `fontTools`）：`python3 scripts/render_preview.py 你的字体.ttf 输出预览.png`。

## 打包安装包（各平台本地命令）

原则：**各平台在对应系统的机器上原生打包**，本地打包与 GitHub CI 共用同一套脚本（仓库内脚本与 CI 行为完全一致）。打包脚本的版本参数都支持传 `auto`（省略参数时默认就是 `auto`），自动读取根目录 `Cargo.toml` 的版本号，**不需要每次手改命令里的版本字符串**。

### 1) macOS（在 Mac 上，无需装任何额外工具）

系统自带 `hdiutil`、`codesign`、`sips`、`iconutil`。脚本会自动从 `assets/icon.png` 生成 `.icns` 图标、生成 `Info.plist`（版本号默认取 `Cargo.toml`）、做 Apple Silicon 必需的 ad-hoc 签名，并打出带 `Applications` 拖放链接的 `.dmg`：

```bash
cargo build --release -p app-gui --bin handwriting-font-studio
bash scripts/package_macos.sh target/release/handwriting-font-studio auto dist/handwriting-font-studio-macos-arm64.dmg
```

产物：`dist/handwriting-font-studio-macos-arm64.dmg`。

### 2) Linux（在 Linux 上，产出 `.deb` 和 `.rpm`，无 `.tar.gz`）

Ubuntu / Debian 先装打包工具（`rpmbuild` 由 `rpm` 包提供）：

```bash
sudo apt-get install -y dpkg rpm
cargo build --release -p app-gui --bin handwriting-font-studio
REQUIRE_RPM=1 bash scripts/package_linux.sh target/release/handwriting-font-studio auto dist-linux
```

产物：`dist-linux/handwriting-font-studio_<版本>_amd64.deb` 与 `dist-linux/handwriting-font-studio-<版本>-1.<dist>.x86_64.rpm`（文件名后缀里的 dist 由 rpmbuild 生成）。设 `REQUIRE_RPM=1` 可在缺 `rpmbuild` 时直接报错而不是悄悄跳过。

> **为什么 CI 固定用 `ubuntu-22.04` 打包，而不换成 Debian 13？**
> 一是 GitHub 官方托管 runner 没有 `debian-13` 这个系统标签（只有 `ubuntu-22.04` / `ubuntu-24.04` 等）；二是 Linux 的 glibc 只能向前兼容——`ubuntu-22.04` 的 glibc 是 **2.35**，在它上面编出的包拿到 Debian 12（2.36）、**Debian 13（2.41）**、Ubuntu 24.04（2.39）上都能直接运行；反过来如果用 Debian 13 打包，拿到 Ubuntu 22.04 上会直接报 `GLIBC_2.xx not found` 启动不了。所以 Debian 13 用户直接装 `.deb` 即可，无需单独为 Debian 13 出包。

### 3) Windows（在 Windows PowerShell 上，产出 NSIS 安装器 `.exe`，无 `.zip`）

先安装 NSIS（只需装一次）：

```powershell
winget install NSIS.NSIS
# 或者去 https://nsis.sourceforge.io/ 下载安装包安装
```

打包命令（`package_windows.ps1` 会自动找到 PATH 或默认安装目录下的 `makensis.exe`，版本号默认读 `Cargo.toml`）：

```powershell
cargo build --release -p app-gui --bin handwriting-font-studio
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package_windows.ps1
```

产物：`dist\handwriting-font-studio-windows-x86_64-setup.exe`。

### 4) 版本号怎么同步？怎么升级发一个新版本？

**版本号只有一个源头：根目录 `Cargo.toml` 里 `[workspace.package]` 的 `version`**（当前 `0.1.0`）。其它地方全部自动从它取，不需要手动改：

| 出现版本号的地方 | 来源（自动同步） |
|---|---|
| 软件界面左下角 `手写字体工坊 vX.Y.Z` | 编译期宏 `env!("CARGO_PKG_VERSION")`（直接读 `Cargo.toml`） |
| macOS `.app` 的 `Info.plist` 版本号 | `package_macos.sh` 默认取 `Cargo.toml` version |
| Linux `.deb` / `.rpm` 的版本号 | `package_linux.sh` 默认取 `Cargo.toml` version |
| Windows 安装器与「设置 → 应用」里的版本号 | `package_windows.ps1` 默认取 `Cargo.toml` version → 传给 NSIS `DisplayVersion` |

**CI 触发与手动测试规则（本项目已拍板）**：
- **PR 只允许合到 `dev`**：`ci.yml` 只在「目标分支是 `dev` 的 Pull Request」或「`main` 分支 push」时自动跑测试；**平时往 `dev` 推代码不会触发 CI**。
- **想手动跑测试**：本地直接跑上面的 `cargo test ...` 和 `cargo test -p app-gui`；或在 GitHub 网页 **Actions → CI → Run workflow** 选 `dev` 手动跑一次（`ci.yml` 已开启 `workflow_dispatch`）。
- **合并到 `main` 与发布版本由你自己执行**：下面打 tag 发布 `v0.2.0` 的命令请在你确认代码合并好后自己复制运行（AI 不替你合并 `main`、不替你推发布 tag；只有当你当次明确要求代发某个版本时才代发）。

**以后每次升级发版步骤**（把 `0.2.0` 换成你想发的版本号，命令由你自己执行）：

```bash
# 1. 改根目录 Cargo.toml 的 version = "0.2.0"，跑本地测试后提交推送（或走 PR 合到 dev）
cargo test -p core-model -p core-template -p core-vision -p core-vector -p core-font
git add Cargo.toml Cargo.lock
git commit -m "release: v0.2.0"
git push origin dev

# 2. 合并到 main（或在你决定发布的分支上），自己打同名标签 v0.2.0 并推送触发发布
git tag -a v0.2.0 -m "手写字体工坊 v0.2.0"
git -c http.version=HTTP/1.1 -c http.postBuffer=10485760 push origin v0.2.0
```
（推 tag 那条 git 参数是给走本地代理的网络防 HTTP/2 断流用的；如果你的网络直连正常，普通 `git push origin v0.2.0` 也可以。）

推送 tag 后 `release.yml` 会先在每个平台**校验 tag 是否等于 `v` + `Cargo.toml` version**：如果你改了 tag 却忘了改 `Cargo.toml`（例如 tag 写 `v0.3.0` 但 `Cargo.toml` 还是 `0.2.0`），流水线会立刻报错拒绝发布，不会把界面版本和安装包版本做成不一样的。

`release.yml` 在 `ubuntu-22.04`、`windows-latest`、`macos-latest` 三个 runner 上并行安装 Rust `stable`、先用 `cargo test --release` 跑核心测试把关（与 release 编译共用编译产物）、编译 release、调用上述三个打包脚本（Windows 镜像未预装 NSIS，流水线使用仓库 `third_party/` 内置的官方 NSIS 3.10 便携包并强制校验 SHA256 后打包），最后由 `publish` job 自动在 GitHub 上创建对应版本的 Release，并附上原始 `.dmg`、`-setup.exe`、`.deb`、`.rpm` 四个安装包（不带 `.zip`；Actions 页面 CI Artifact 的外层 zip 只是 GitHub 的下载容器，与 Release 附件无关）。
- 只想验证云端打包而不发 Release：在 GitHub 网页 **Actions → Release → Run workflow** 选分支手动触发（`workflow_dispatch`），`publish` 步骤只在 `v*` 标签时执行，所以手动触发只会构建并上传测试产物，不会创建 Release。

图标源文件是 `assets/icon.svg`（松绿底上一张微斜练习纸、浅青基线与手写单层 `ɑ` 笔锋）。如果改了 `icon.svg`，用下面这条命令重新生成 PNG 和多尺寸 ICO（三平台共用，勿手改 PNG 导致不同步）：

```bash
cargo run -p core-vector --example export_icon -- assets/icon.svg assets
```

## 许可证与字体许可

- **本项目代码采用 MIT License**（见 `LICENSE`）。
- 第三方代码组件遵循各自许可证：**GPUI**（Zed Industries）与 **GPUI Kit**（长桥 Longbridge）为 **Apache-2.0**（许可证文本与 Zed 版权声明见 `LICENSES/Apache-2.0.txt`，说明见 `LICENSES/ThirdParty-Notices.md`）；`printpdf` 为 MIT / BSD-3-Clause 等宽松许可。
- 字帖默认提示字体内嵌**霞鹜文楷（LXGW WenKai）v1.530**，遵循 **SIL Open Font License 1.1** 与保留字体名附加许可（见 `LICENSES/OFL-LXGWWenKai.txt`）。软件仅在生成字帖 PDF 时读取字形轮廓画成矢量图形印在方框上方，**不把修改版或子集版霞鹜文楷作为独立桌面字体分发**；选择用户本机其他字体时也只在本地画轮廓、不嵌入 PDF、不打包字体文件。
