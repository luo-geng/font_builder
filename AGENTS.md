# AGENTS.md — 手写字体工坊（纯 Rust 核心 + GPUI Kit）

> 本文件是后续 AI 与开发者的唯一项目规范。任何架构、数据模型、预设几何或字体规则的变更都必须同步更新本文件。

## 1. 产品定位与已拍板决策

**目标**：做一个 100% 本地离线、跨 Windows / Linux / macOS 的桌面工具，让普通人把纸上的手写字变成可安装、可打字的 `.ttf` 字体。

**已拍板决策（不要擅自回退）**：
- **首期范围**：中英轻量起步。首批引导用户写约 100–500 字（英文数字标点 + 常用汉字），立刻做出能用的字体；之后通过「打字试试 → 发现缺字 → 一键生成补字 PDF」增量扩字。内置字表可含更多常用字表（如 1000/3500），但不强迫普通人一次写完几千字。
- **采集方式**：主要输入是**扫描仪导出的多页 PDF**（Flate / JPEG / CCITT G4 / JBIG2 等编码，200–600 DPI，可能有缩放和偏斜）。同时支持「写单个字 + 拍照」校样流程临时补单字（选照片 / 拖入照片 / 粘贴剪贴板截图，**字符必须由用户输入，绝不 OCR**）。
- **软件身份与署名**：作者 **骆庚**，仓库地址 **https://github.com/luo-geng/font_builder**。界面左侧栏底部常驻软件简介、作者（骆庚）和仓库地址（附一键打开与复制），顶栏和底部信息区展示应用图标。
- **GUI 栈**：`gpui-kit = "=1.1.0"`（长桥 GPUI Kit，锁定精确版本，默认后端即上游 `gpui =0.3.0`）。**只用这一个后端**，不混开 `gpui-fast` / `gpui-pre` 之外的第二渲染核心。UI 直接调用同进程的 Rust 核心 crate，禁止加 IPC/JSON 桥接层。升级 gpui-kit 必须单独立项并跑全量测试。
- **许可证与分发**：本项目代码采用 **MIT**（`LICENSE`，`Cargo.toml` workspace `license = "MIT"`）。第三方代码组件各遵其许可：GPUI / GPUI Kit 为 Apache-2.0（随包分发 `LICENSES/Apache-2.0.txt` 与 `LICENSES/ThirdParty-Notices.md`）。霞鹜文楷 **v1.530**（`LXGWWenKai-Regular.ttf` 仅 `include_bytes!` 内嵌供读轮廓，SIL OFL 1.1 + 保留字体名附加许可，见 `LICENSES/OFL-LXGWWenKai.txt`），只把轮廓画成矢量图形印在 PDF 里，**不得把修改/子集版作为独立桌面字体分发**。**严禁把本机苹方（PingFang）等非自由字体文件打包进仓库或安装包**；但**运行时读取用户本机已安装/自选的字体文件画提示字轮廓**是允许的（字体不进安装包、不嵌 PDF、不离开用户电脑）。
- **用户不会 Rust**：代码必须直白、模块小、注释解释「为什么」；所有行为靠自动化测试约束，不靠人工点界面猜。
- **分支、PR 与发版纪律（用户拍板，AI 必须遵守）**：PR 只允许合到 `dev`（`ci.yml` 的 `pull_request.branches` 限定 `[dev]`）；**往 `dev` 推送代码不触发 CI**（`ci.yml` 的 `push` 只听 `main`），测试由用户本地 `cargo test` 或在 GitHub 网页手动 `workflow_dispatch` 运行；**合并到 `main`、打版本 tag 与推送发版一律由用户本人决定和亲自执行**，AI 不得擅自合并 `main`、打版本 tag 或推 tag 发布（只有用户当次明确要求代发某版本时才执行该次发版）。打 `v*` tag 触发的 `release.yml` 自带测试与版本一致性校验，是正式发布的唯一自动测试+打包+发版通道。

## 2. 技术栈与依赖纪律

- **语言**：Rust **稳定版（`channel = "stable"`，最低 1.100）**：由根目录 `rust-toolchain.toml` 指定 `stable`（GPUI 0.3 的宏用到了 Rust 1.100 才稳定的 `str::trim_prefix`）。CI 显式 `rustup update stable` / `rustup toolchain install stable` 保证 runner 预装 stable 不落后。edition 2024，Cargo workspace。
- **核心 crate 红线**：`core-*` 全部纯 CPU、纯 Rust 图像算法，禁止依赖 `gpui`、OpenCV 或任何 GPU API。图像用 `image` + `imageproc`，并行用 `rayon`。
- **PDF 光栅化**：`PdfRasterizer` trait 默认实现用纯 Rust `hayro`（保留 RGB 输出），`pdftoppm` 仅作开发对照工具，**绝不作为用户机器运行时依赖**。实测结论（阶段 0 已通过测试）：
  - 矢量模板 PDF（内嵌霞鹜文楷子集 + 矢量框 + QR）：渲染像素精确、中文提示字正常、`rqrr` 一次解出 QR。
  - 图像型 PDF：raw 无损像素 IoU=1.000、Flate 无损 IoU=1.000、JPEG(DCT) IoU=0.999 且 QR 全解出。
  - JBIG2（pdf.js 真实样本含 JBIG2Globals）：`hayro-jbig2` 与 MuPDF 逐像素墨迹 **IoU = 1.0000**。
  - CCITT G3/G4：内置纯 Rust `hayro-ccitt` 解码，真实传真样本正常渲染。
  - 因此**无需引入 C++ PDFium**，也**不需要用户安装 poppler**（`pdftoppm` 仅开发对照）。
- **模板 PDF**：`printpdf` 0.14（关闭默认 html/text_layout feature；保存时设 `subset_fonts=false, image_optimization=None`）+ `qrcode`（qrcode-rs）矢量矩阵绘制；提示字**只用 `ttf-parser` 读取字体文件（默认内置霞鹜文楷，也支持用户在「印字帖」选的本地 `.ttf/.otf/.ttc` 字体）的字形轮廓、画成 PDF `DrawPolygon`（含三次曲线 `curve_to`，NonZero 填充），绝不往 PDF 嵌入外部字体文件**（已实测 `printpdf 0.14` 配 subsetter 外部字体在 Poppler 报 `Unknown font tag`、在 MuPDF 显示成 `?`；矢量轮廓则全阅读器一致）。本地提示字体缺某字时**逐字回退霞鹜文楷**；`prompt_font_path` 文件不可读时整批回退霞鹜并在状态栏提示。用 `fontdb`（`default-features=false, features=["std","fs","memmap"]`）枚举本机含「中」字形的字体供下拉选择。页脚编号只用内置标准 Helvetica。
- **矢量化**：直接调用 `visioncortex = "=0.9.3"` 的 `BinaryImage::to_clusters(false)` + `Cluster::to_compound_path`（等价于 vtracer 0.6.5 的 binary cutout 核心，但不引入 vtracer 包装层的 clap 2 / image 0.23 冗余，且其顶层包装存在角度未转弧度的缺陷）。**注意底层 `corner_threshold` 与 `splice_threshold` 单位是弧度，必须 `.to_radians()` 转换**；不使用 vtracer 1.1（其 lineart 模式是单线宽中心线追踪，会丢失笔迹粗细）。输入 `ink_mask` 约定 255=墨、0=白。
- **字体编译**：`kurbo`（三次贝塞尔转二次）+ `write-fonts` 手工组装表。**禁用**低验证度的 `svg2ttf`。用 `ttf-parser` 回读校验；外部开发测试可用 Python Pillow（FreeType）/`fontTools` 做真实光栅化验证，但不作为运行时依赖。
- **跨平台仓库卫生**：仓库内**禁止提交机器私有配置**（如旧开发机 `.cargo/config.toml` 里的 `target/syslibs` 软链、`/home/...` 绝对路径——该文件已删除）。Linux 链接依赖通过系统包管理器安装（`libxkbcommon-x11-dev` 等）；用户私有 Cargo 镜像 / 代理 / CARGO_HOME 放在各自机器的用户级配置中，不写进仓库文件。

## 3. 字体几何与图像处理的第一性原理规则（核心中的核心）

1. **禁止逐字按墨迹紧框拉伸！**
   - `cell_inner_rect -> em_box` 必须是**每个预设固定的仿射映射**（scale + 基线平移），保留用户在格子里写大写小、写高写低的相对关系。
   - 字身框默认：`unitsPerEm = 1000`，基线 `y = 0`，字身上部约 `+800`，下伸约 `-200`（具体由预设 `em_box` 定义）。格子底部不对应基线——**格子内的基线参考线对应 `y = 0`**。
   - 用户的 `scale / offset_x / offset_y / advance_width` 微调在固定映射结果之上叠加。
2. **参考线「掉色」（drop-out）原理与三线的职责**：
   - 框内画三条 `#D8F6FA`（RGB = 216/246/250，R/白 ≈ 0.85）浅青线（宽 0.25mm）：**76% 高度的下横线是基线**（对应 `CellToEm` 映射的字体 `y=0`），50% 横线为腰线、50% 竖线为竖中线（后两条仅供人眼写字参考比例与重心）。**四角定位靠黑块、识别靠页脚 QR、切格靠 warp 后固定毫米几何内缩 5.5%，都不检测这三条浅青线**。**严禁纯青 `#00FFFF`**。
   - 光栅化输出 RGB 后，**格子内部用 R 通道提取墨迹**：`R < local_bg_R × 0.72`（`local_bg_R` 取 85 分位数）。浅青参考线比值 ≈0.85–0.90 判白底消失，黑/蓝黑墨水/铅笔甚至纯蓝墨水（R 值都很低）判为墨。**边界与禁忌（README 与界面提示必须写明）**：① 红/橙/粉色笔 R 值高会在 R 通道被滤成白纸，严禁使用；② 1-bit 纯黑白扫描或强对比增强会把浅青线打成脏线（长横线面积远超 `despeckle_mask` 5px² 去噪阈值会混进字），推荐 24-bit 彩色或 8-bit 灰度 300–600 DPI。
   - 四角定位块与 QR 检测使用亮度灰度图。
   - **单字拍照无物理比例尺的落位规则**：单张照片紧框裁剪会抹掉点在纸上原本的大小（`.` 的墨迹在方形 mask 里同样占约 80%），因此 `vectorize_photo_mask` 只做中性等比映射，再由 `photo_initial_layout(ch, neutral_bez)` 按**用户输入字符**的 Unicode 类别给出目标高度与底边基线（汉字高 760 底贴 0；`.` 高 85 底贴 0；`o` 类 x 字高 460；`g/p/q/y` 总高 660 底 -190；逗号高 95 底 -70；引号顶挂等），把落位直接变换进基准轮廓 `placed_bez`。**严禁把单张照片统一拉满固定字高**；校样滑块在 `placed_bez` 之上叠加（初值 scale=1.0，不触发 entry.scale 的 0.2..3.0 钳制）。
3. **字宽与排版（advance width）**：
   - 汉字与全角标点默认 `advance_width = 1000`（居中放置在字身框内），保证中文对齐整齐。
   - 半角 ASCII 字母数字标点按映射后墨迹宽度 + 左右边距（约字高 6%–8%，空格除外）计算。
   - `U+0020`（空格）**无轮廓**但必须有 `advance_width`（默认 `500`）。
   - 全角 `，`（U+FF0C）和半角 `,`（U+002C）是不同码点，各自独立建条目，绝不可混同。
4. **模板安全几何（写单元测试断言，不凭手感）**：
   - A4 `210×297mm`；四角实心黑色定位方块外缘距纸边 `>= 12mm`，且**与书写框边框线保持净距，不能相连**（否则连通域粘连破坏角点检测）。
   - 提示字放在书写框外上方提示条（净高 `>= 4.5mm`），书写框内部除浅青参考线外完全空白。
   - 相邻书写框水平与垂直净间距 `>= 2.5mm`（防止墨水洇染后跨格粘连）。
   - 页脚 QR 边长 `>= 20mm`，四周留白（quiet zone）`>= 2mm`；页脚同时印人眼可读 `page_id` 和「第 x / y 页」。

## 4. 零 OCR 映射、不可变 ID 与增量存储

- **页 ID 与 QR**：
  - `page_id` 形如 `H1-20261226-<proj4>-<seq3>`（前缀对应预设代号，`proj4` 为项目短码）。
  - QR 内容紧凑编码：`HF1|<proj8>|<page_id>`（短字符串 → QR 模块少、块大、抗污损）。字符对应关系只存在 `template_map.json`，不进 QR。
  - 导入时先比对 QR 里的 `proj8` 与当前项目 `project_id` 前缀：不匹配直接判为「属于其他项目的纸」，禁止误合并。`template_map.json` 找不到 `page_id` 时也明确报错，不猜测。
- **追加不覆盖**：`template_map.json` 的已有 `page_id` 永不修改、永不删除（已打印的纸永远有效）。缺字补字生成全新 `page_id`。
- **原子持久化**：所有 JSON（`project.json` / `glyphs.json` / `template_map.json`）写入流程统一为「写同目录 `.tmp` → 旧文件复制为 `.bak` → `rename` 原子替换」。
- **目录与数据单一来源**：
  ```text
  <project>/
  ├── project.json          # family_en, family_zh, ps_name, project_id, units_per_em, ascender, descender, 及可选 prompt_font_path / prompt_font_index / prompt_font_label（#[serde(default)]，None=内置霞鹜）
  ├── glyphs.json           # "U+4E2D" -> { active_id, candidates: [...], advance_width, offset_x, offset_y, scale }
  ├── templates/
  │   └── template_map.json  # page_id -> { project_id, preset_id, cols, rows, page_index, cells: [{row, col, codepoint}] }
  └── glyphs/
      └── U+4E2D/<cand_id>.svg   # SVG 只存文件，glyphs.json 里只存相对路径 svg_path，不重复内嵌 SVG 文本
  ```
  - 预设参数是代码里的版本化常量（`preset_id` 如 `pen_a4` / `brush_a4` / `patch_a4`），不再维护一份容易和代码漂移的 `presets.json`。
- **项目保存位置与补字冲突策略**：
  - 新建项目的默认保存父目录用 `dirs::document_dir()`（退 `dirs::home_dir()`）下的 `手写字体工坊`，**绝不退到系统临时目录**；「起名字」页在点创建前显示最终完整路径预览（与实际创建共用 `logic::unique_project_dir`），用户可点「更改位置」自选目录。`StudioApp.save_dir` 是唯一字段（不留 override 兼容层）。
  - 扫描 PDF 导入默认策略 **Keep as Candidate**（保留为候选，绝不默认覆盖用户手写成果），可选 Overwrite / Skip。拍照补字收进时按用户拍板：**存为新候选并立即设为当前选用显示**（`KeepAsCandidate` 合并后 `set_active_candidate`），旧候选完整保留；`glyphs.json` 的 `advance_width/offset_x/offset_y/scale` 是字符级共享参数，拍照 SVG 存 `placed_bez` 原样、校样滑块写进 `update_adjustment`，使预览、缩略图、打字预览、TTF 编译完全一致。
  - 每个候选记录 `source_pdf_sha256` 和 `page_id`；同一 PDF 同一页重复导入自动跳过，不重复生成候选。
  - 用户切换 `active_id` 时**保留**已调好的 `advance_width / offset_x / offset_y / scale`。

## 5. TTF 编译硬性规则

- **Glyph ID 0 必须是 `.notdef`**：画一个简单矩形方框轮廓，保证字体加载器认可。
- **坐标翻转**：SVG/矢量处理坐标 Y 向下，TrueType 基线坐标 Y 向上；翻转 Y 并在固定字身映射里确定 `y=0` 基线，四舍五入为 `i16` 并做范围钳制/报错检查。
- **二次曲线转换**：`kurbo` 三次转二次后，相邻两个 off-curve 点之间必须插入**隐含 on-curve 中点**（TrueType 规定），on-curve 点设置 `FLAG_ON_CURVE`。
- **轮廓方向（非零环绕 non-zero winding）**：外轮廓与内孔轮廓方向相反（如外轮廓在 Y-up 坐标下顺时针、内轮廓逆时针），保证 `o`、`口`、`日` 空心。测试必须用「点在多边形（非零环绕数）」验证字腔中心点不被填充。
- **表完整性**：`cmap`（format 4 覆盖 BMP + format 12 覆盖全 Unicode）、`glyf`、`loca`、`hmtx`、`hhea`、`head`、`maxp`、`name`、`OS/2`、`post`（format 3）。`OS/2.fsType = 0`（可安装嵌入）。`name` 同时提供平台 `(3,1)`（UTF-16BE，中文系统用）和 `(1,0)` 记录，含中文家族名、英文家族名与合法无空格 ASCII PostScript 名。`hhea.ascender/descender` 与 `OS/2` 的 typo/win ascender/descender 合理一致，避免 Windows 文字顶部裁切。

## 6. 工作区 Crate 划分

- `crates/core-model/`：项目 schema、原子 IO、`template_map` 追加管理、`glyphs.json` 候选合并与去重。无算法重依赖。
- `crates/core-template/`：预设几何、字符去重与内置字表、页 ID 与 QR 编码、`prompt_font`（本机中文字体枚举与本地字体读取）、PDF 生成（提示字只画轮廓 + 逐字回退）。
- `crates/core-vision/`：`PdfRasterizer`（默认 `hayro`）、四角定位块检测、四点单应与 warp、`rqrr` 解码、R 通道二值化与去噪、切格、单图二值化导入。
- `crates/core-vector/`：调用 visioncortex 提轮廓 → 固定 `cell_inner -> em_box` 仿射变换（扫描格）或中性映射 + `photo_initial_layout`（单字拍照）→ SVG 写出与 kurbo 路径模型（供打字预览与编译共用）。
- `crates/core-font/`：路径 → 二次曲线 → `write-fonts` 组装 TTF；计算动态字宽；提供纯轮廓排版预览数据。
- `crates/app-gui/`：`gpui-kit = "=1.1.0"` 桌面应用（`photo_sheet.rs` 单字拍照校样面板、`prompt_font_ui.rs` 提示字体选择面板），严格遵循下方 UI 视觉规范。

## 7. UI 视觉规范（经 `frontend-design` 设计，写 UI 前重读）

- **意象**：硬笔书法练习簿与文具桌面，用户自己的笔迹是绝对主角。禁止奶油米色+赤陶橙 AI 默认配色、金融后台风、SaaS 卡片墙、全大写英文眉标、装饰性 `→` 箭头。
- **色彩 Token**：背景 `paper #F4F6F3`、面板 `sheet #FFFFFF`、细线 `rule #D9E1DC`、主色 `pine #1F4D3A`（松绿）、正文 `ink #1E2A32`、次要 `muted #66736E`、错误/缺字点缀 `#B4382C`（朱砂，极少用）、浅青参考线 `#9AD6D8`。
- **布局**：推荐窗口 `1200×780`（最小 `1060×680`）；顶栏 `52px`；左侧步骤栏 `216px`（四个步骤用状态圆点，不用大号 01/02 装饰）；表单内容左对齐且最大宽 `720px`。
- **排版细节**：正文系统无衬线 13–14px，页面标题 22px，辅助说明 12px（不小于 12px）；圆角分级（面板 6 / 控件 4 / 字格 3）；间距按 4px 步进；边框分层代替重阴影。
- **说人话文案**：滑块叫「大小 / 高低 / 左右位置 / 字间距」（不用术语）；候选叫「第 1 次 / 第 2 次」；按钮写动作（「生成字帖 PDF」），反馈复用同一动词（「字帖 PDF 已生成」）。错误不道歉、不含糊，直接告诉原因和下一步怎么做。
- **退出行为（用户拍板：不要菜单栏退出菜单、不要界面额外退出按钮）**：`main.rs` 启动时调 `setup_quit_behavior(cx)`（`lib.rs`）：`on_window_closed`（必须 `.detach()` 保活 `Subscription`）检测 `cx.windows().is_empty()` 后 `cx.quit()`，使 macOS 左上角红叉 / Windows·Linux 右上角 × 关闭最后窗口即退出整个进程；`bind_keys` 绑定 `cmd-q`（Mac）与 `ctrl-q`（Win/Linux）到 `QuitApp` action 调 `cx.quit()`。启动时窗口创建回调里 `window.activate_window()` 确保窗口获得焦点、快捷键能落进本应用。已在 macOS 真机用 `agent-desktop` 验证点 `Close` 和 `Cmd+Q` 后进程确实退出。
- **性能预算**：字形网格禁止每帧解析 SVG——用 `96×96` 缩略图 LRU 缓存（上限 1500 张约 54MB），仅检查器和打字预览画矢量路径；PDF/图像/vtracer/字体编译必须在后台线程执行（`cx.background_executor().spawn`），需要 Window 建控件的结果放 `pending_*` 字段在下次 `render` 开头消费，主线程只收结果刷新。手机照片先等比缩到最长边 1200 再二值化/矢量化。
- **单字拍照校样台（经 `frontend-design` 设计）**：入口在「收手迹」页（「拍照补一个字」按钮 + 拖 JPG/PNG 进来）与「看字导出」检查器（「拍照重写这个字」按钮，自动预填当前字符，打开同一个校样面板）。校样面板布局：左列「写的是什么字」输入框（1 个字符）+ 原照片缩略图 + 「选择照片」「粘贴截图或照片」；右列带浅青基线稿纸预览 + 大小/高低/左右位置/字间距四滑块 + 「恢复推荐位置」；底部「跟旁边的范字比比大小和高低」横条（内置提示字「山」「河」陪衬排同一基线）；底部动作统一叫「收进字库」（不根据场景改名「替换」）。输入非 1 个可手写字符时在面板内红字提示原因、不关面板、不入库。HEIC 不引入外部解码库，明确报错并指引截图粘贴。
- **动效规范（克制、回应动作、有固定终点）**：只用 GPUI 自带的 `.with_animation(id, Animation::new(...).with_easing(...), ...)`（`gpui_kit::*` 已导出，默认 `oneshot` 只播一次，原生尊重系统 `reduce_motion`）。只允许这三处：① **落墨显影**：校样稿纸上的笔迹墨层 280ms `ease_out_quint` 从 0.08→1.0 淡入（纸底与浅青参考线不动，笔迹第 0 帧就在基线上不位移）；② **铺纸入场**：校样/字体选择覆盖层打开时 200–220ms 淡入，**关闭立即消失不播动画**；③ **定位回执**：收进字库跳到「看字导出」时左栏进度条 320ms 宽度过渡 + 网格刚补的那格松绿细边框 900ms 渐隐（`just_added_char` 切换选中即清除）。**禁止**四步切换内容区加过渡、禁止循环动画、禁止每帧重光栅化或解析 SVG 做动画（只动图片层的 `opacity` 或进度条宽度）、禁止把业务落盘放在动画结束回调里。
- **应用图标规范**：`assets/icon.svg` 为矢量源（松绿圆角底 + 微斜 -7° 白纸 + 浅青腰线与基线 + 浓墨手写单层前倾 `ɑ` 带挑尾；内孔与外轮廓必须**反向绕行**保证非零环绕镂空——曾因同向绕行变实心黑团，改 SVG 后必须导出目检 16/32/64px 小尺寸）。改完运行 `cargo run -p core-vector --example export_icon -- assets/icon.svg assets` 重新生成 `icon.png`（1024²）与 `icon.ico`（多尺寸），三者一并提交。

## 8. 验证红线

- **合成往返测试（必须通过）**：生成字帖 PDF → 光栅化 → 在 canonical 书写框内绘制参考字体墨迹（模拟手写，按基线位置放置）→ 施加 **2°–5° 旋转、95%/102% 缩放、轻微透视、阴影梯度、椒盐噪声** → 封装为扫描式图像 PDF（覆盖 Flate/JPEG/CCITT/JBIG2 编码）→ 完整走 `core-vision`（QR + 四点 deskew + 二值化）→ `core-vector` → `core-font` → TTF。断言：
  1. 所有测试码点 `cmap` 映射精确，`page_id` 正确；
  2. GID 0 为 `.notdef` 非空，其余非空格字形非空；
  3. `o`、`口`、`日` 字腔中心不被非零环绕填充（空心保留）；
  4. `.` 的高度远小于 `中`（未做紧框拉伸），`g`/`y` 下伸到基线以下，汉字方向正立；
  5. 全角 `，` 与半角 `,` 分别映射到不同 GID；多 PDF 合并、重复导入幂等、冲突默认保留候选、补字追加新 ID 不改动历史条目。
- 核心测试命令：`cargo test -p core-model -p core-template -p core-vision -p core-vector -p core-font`（无需 GPU/窗口）。
- GUI 改动：跑 `gpui_kit::test` 无头交互测试 + 本机真实窗口截图审查。

## 9. 已验证的 GPUI / 构建踩坑经验（后续改动必须遵守）

- **主题改色必须用 `Theme::update(cx, |t| ...)`，禁止只改 `Theme::global_mut`**：主题同时缓存 `colors` 与 `tokens` 两份颜色，直接改 `colors` 不会同步到按钮/组件读取的 token，主色会变成默认黑色。
- **测试文件严禁 `use gpui_kit::*;`**：`#[gpui_kit::test]` 宏展开后生成裸 `#[test]`，若测试作用域通配导入了同名宏 `test`，`#[test]` 会解析回宏自身导致无限递归展开（调大 `recursion_limit` 会让 rustc 栈溢出 SIGSEGV）。测试文件一律显式导入具体类型（不带 `test` 宏）。
- **`#[gpui_kit::test]` 内触发窗口点击用 `cx.update_window(any_handle, |_, window, app| ...)`**：第三参即 `&mut App`，不要再用 `WindowHandle<Root>::update` 包住（会重入借用 Root 实体 panic）。
- **后台耗时任务统一走 `cx.background_executor().spawn(async move { job() })` 再在前台 `cx.spawn` 里 await**：真机跑后台线程池不卡 UI；无头测试走测试调度器保证确定性（绝不要自己 `std::thread::spawn` + oneshot 桥接到 GPUI，会触发测试调度器跨线程 panic）。不要用外部 `futures` oneshot 桥。
- **`window.click(id, cx)` 只能点已注册测试路径的元素**：`Button` 自动注册，`div().id(...)` 默认不进测试索引。需要被自动化点击的入口优先用 `Button`（左侧四步导航已用 Button）。
- **界面预览图是预乘 alpha 的 BGRA**：用 `core-vector` 非零环绕光栅器渲染到 `RgbaImage` 后，合成函数 `blend_px` 必须同时更新 alpha（否则透明底缩略图全透明看不见），再转 BGRA 预乘封装 `RenderImage` 交给 `img()` 显示。打字排版条的 em 坐标映射必须乘像素缩放系数，不能只做平移。
- **预览图片缓存**：网格缩略图（96×96）按 `候选ID+微调参数` 缓存；检查器稿纸与打字条按参数版本号缓存，只有变化时才重画，不要每帧光栅化全部轮廓。
- **测试不得污染真实 HOME**：所有点「新建项目」的测试必须先设 `save_dir = tmp.path()...`（曾有测试未设导致往真实 `~/手写字体工坊` 写文件夹，已修）。
- **后台完成→Window 交接**：`spawn_bg` 回调没有 `&mut Window`，`InputState`/`SliderState` 创建放 `pending_photo_open` 由 `render` 开头 `flush_pending_photo_open` 消费；无头测试等待时用 `cx.wait_for(..., |w, app| { w.render_frame(app); ... })` 在谓词里推进 render，且不要在 `wait_for` 谓词里再借用外部 `cx`（借用冲突）。
- **`with_animation` 的 id 即动画实例状态键**：id 不变时跨 render 复用起始时间不重启；换照片需重播显影就把 sha 前几位拼进动画 id。GPUI `Entity::update`（强引用）返回闭包返回值（不返回 `Result`，不要乱接 `.ok()`）。

- **字帖预设几何当前定版**（数值以 `preset.rs` 为准）：`pen_a4` = 8 列 × 9 行（提示条 6mm，提示字身 `prompt_em_mm=4.6mm`）；`brush_a4` = 4×5（提示条 8mm，字身 6.0mm）；`patch_a4` = 5×6（提示条 7mm，字身 5.0mm）。提示字可见性测试（`prompt_visibility.rs`）同时通过 hayro 和（本机已装 `pdftoppm` 时）Poppler 无 `Syntax Error` 检查；`spike_raster.rs` 的第 0 格必须固定放汉字 `'中'`（曾因取 `zh_punctuation_set()` 首字逗号导致采样像素不足误报）。

- **安装包构建（本地与 CI 共用三脚本，不交叉打包）**：
  - **Linux**：`scripts/package_linux.sh <bin> <ver/tag> <out_dir>` **只产 `.deb` 与 `.rpm`，不含 `.tar.gz`**；CI 固定 `ubuntu-22.04`（glibc 2.35，兼容 Debian 12/13 与新 Ubuntu）+ `REQUIRE_RPM=1`（安装 `rpm` 提供 `rpmbuild`）。RPM `License:` 写 `MIT`，`%files` 里 doc 目录写整个 `/usr/share/doc/$NAME`（勿写死单个 OFL 文件名，否则新增 `Apache-2.0.txt` 会报 unpackaged file 失败）。脚本在无任何打包工具的平台（如 Mac）上直接非零退出，不静默产空目录。
  - **macOS**：`scripts/package_macos.sh <bin> <ver/tag> <out.dmg>` 产 `.app`（用系统 `sips` + `iconutil` 从 `assets/icon.png` 生成 `AppIcon.icns` 并写 `CFBundleIconFile`）+ ad-hoc 签名 + 含 `Applications` 链接的 `.dmg`（只用系统自带命令）。仅提供 Apple Silicon arm64 预编译，**不打包 Intel Mac**。
  - **Windows**：`scripts/installer_windows.nsi` + `scripts/package_windows.ps1`（`makensis`）产 NSIS 安装器 `handwriting-font-studio-windows-x86_64-setup.exe`，**不发 `.zip`**。**用户拍板：默认管理员模式安装**（`RequestExecutionLevel admin` 弹 UAC，`InstallDir "$PROGRAMFILES64\HandwritingFontStudio"（不含空格路径，用户要求安装目录简单无空格）` 即 `C:\Program Files\...`，`SetRegView 64`），所有账户可用：卸载项写 **`HKLM`**（不用 HKCU），快捷方式用 **`SetShellVarContext all`**（安装与卸载两段都要写）放到公共桌面/开始菜单，卸载只删程序文件不动项目数据。`package_windows.ps1` 的 `param` 必须显式声明 `$BinPath`（漏声明时 CI 传的 `-BinPath` 会落入 `$args` 被忽略、错找 `target\release`）。`.nsi` 与含中文的 `.ps1` 必须保存为 **UTF-8 with BOM**（`Unicode true`），且 `.ps1` 统一 LF 换行，否则 NSIS / Windows PowerShell 5.1 中文乱码。
  - **版本号单一真源（禁止多处写死）**：根目录 `Cargo.toml` 的 `[workspace.package] version` 是唯一版本源头（所有 crate 用 `version.workspace = true`）。界面左下角版本号用 `env!("CARGO_PKG_VERSION")`；三个打包脚本的版本参数默认 `auto` 或传非法值时都从 `Cargo.toml` 读 `version`（不再硬编码 `0.1.0` 兜底）；`release.yml` 打包前校验 `tag == v<workspace.version>`（不一致立即失败拒绝发布，防止界面与包版本漂移），打包传给脚本的统一是 `$CARGO_VER`（手动 `workflow_dispatch` 也用 `Cargo.toml` 版本）。升版本只改 `Cargo.toml` 一处 + 打 `v同版本` tag（流程见 README「版本号怎么同步」）。
  - **GitHub runner 标签时效（2026 年实测）**：`macos-14` 标签已从官方 runner-images 标准池退役（触发后 1 秒报 `macos-14-arm64-us-default is not supported` 直接 cancelled）。Apple Silicon arm64 统一用 **`macos-latest`**（当前即 arm64 macOS 主池，容量最大且不随版本退役；`macos-15` 实测排队 8 分钟仍未分到 runner，`macos-15-intel` 是 x64 不要误用）。改标签以 `actions/runner-images` README 表格为准。
  - **CI 打包实测踩坑补充**：① `windows-latest`（Windows Server 2025）镜像**不预装 NSIS**（只预装 Chocolatey、Inno Setup、WiX 3.14），CI 不联网下载 NSIS（实测 SourceForge 多镜像跳转返回不同内容导致 SHA256 失败），改为直接解压**仓库内置的官方原样 `third_party/nsis-3.10.zip`**（2.2MB，来源与许可证见 `third_party/README.md`），解压前**强制校验固定 SHA256**（`fcdce322...ad110`），再把根目录 `makensis.exe` 启动器目录加入 `GITHUB_PATH`，再跑 `package_windows.ps1`（脚本内对 `ProgramFiles`/`C:\tools` 也有 `makensis.exe` 递归兜底查找）；② `.nsi` 二进制路径由 `package_windows.ps1` 通过 `/DBIN_FILE=<绝对路径>` 传入（默认 `${REPO_DIR}\target\release\...`），禁止在 `.nsi` 写死 `target\release`（CI 在 `target/<triple>/release`）；③ `upload-artifact` 的非 Linux 包路径必须写 `dist/${{ matrix.pkg_name }}`（打包脚本输出到 `dist/`，少写 `dist/` 会报 `if-no-files-found: error`）；④ **禁止把 `cargo test` 与 `cargo build --release` 塞回同一 job 串行**（实测 dev-deps 导致 feature 指纹不同，test 编完 build 仍重编一遍依赖，白多花 12 分钟）；`release.yml` 固定为 `test`（debug `cargo test` 三平台并行）与 `build`（直接 `cargo build --release` + 三平台打包并行）两个独立 job 同时跑，`publish` 必须 `needs: [test, build]` 且 `refs/tags/` 才执行（手动 `workflow_dispatch` 时 `publish` 自动 skipped，绝不发 Release）；`Swatinem/rust-cache` 锁定完整 commit SHA `d1527c8f67ef9af357290475d4af4b0fab8f12e0`（只缓存第三方依赖、不缓存 workspace 业务代码）；GitHub cache 7 天未访问强制过期属平台规则不可关闭，靠并行结构兜底慢发版冷编译速度（约 10 来分钟）；⑤ **NSIS 语法铁律**：`SetRegView` 是运行时指令**只能写在 `Section`/`Function` 内**（放全局会报 `command SetRegView not valid outside Section or Function`），`File` 重命名选项必须写带等号的 `File /oname=目标名 源路径`；`release.yml` 顶层权限 `contents: read`，仅 `publish` job 单独授 `contents: write`；⑥ **`publish` job 的 `gh release` 必须加 `checkout` 且传 `--repo`**：不 checkout 目录里没 `.git`，`gh release create` 直接报 `fatal: not a git repository`；`create` 与 `upload` 分开写（先 `view` 判断存在与否），不要 `create ... || upload ...` 把创建失败的真错误掩盖成 upload 失败。

  - **macOS runner 磁盘容量**：`macos-latest`（macOS 26）镜像预装 Xcode 与 iOS 模拟器运行时后磁盘余量很紧，Rust release 构建后再 `hdiutil` 可能报 `create failed - No space left on device`（随镜像波动时好时坏）。`release.yml` 在 macOS 编译前必须执行「清理模拟器运行时与未选中旧版 Xcode」步骤并打印 `df -h`。
