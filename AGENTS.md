# AGENTS.md — 手写字体工坊（纯 Rust 核心 + GPUI Kit）

> 本文件是后续 AI 与开发者的唯一项目规范。任何架构、数据模型、预设几何或字体规则的变更都必须同步更新本文件。

## 1. 产品定位与已拍板决策

**目标**：做一个 100% 本地离线、跨 Windows / Linux / macOS 的桌面工具，让普通人把纸上的手写字变成可安装、可打字的 `.ttf` 字体。

**已拍板决策（不要擅自回退）**：
- **首期范围**：中英轻量起步。首批引导用户写约 100–500 字（英文数字标点 + 常用汉字），立刻做出能用的字体；之后通过「打字试试 → 发现缺字 → 一键生成补字 PDF」增量扩字。内置字表可含更多常用字表（如 1000/3500），但不强迫普通人一次写完几千字。
- **采集方式**：主要输入是**扫描仪导出的多页 PDF**（Flate / JPEG / CCITT G4 / JBIG2 等编码，200–600 DPI，可能有缩放和偏斜）。支持把 JPG/PNG 图片拖到指定单字做手动替换（**必须用户确认字符，绝不 OCR**）。
- **GUI 栈**：`gpui-kit = "=1.1.0"`（长桥 GPUI Kit，锁定精确版本，默认后端即上游 `gpui =0.3.0`）。**只用这一个后端**，不混开 `gpui-fast` / `gpui-pre` 之外的第二渲染核心。UI 直接调用同进程的 Rust 核心 crate，禁止加 IPC/JSON 桥接层。升级 gpui-kit 必须单独立项并跑全量测试。
- **许可证与分发**：开源免费公开发布（Apache-2.0）。提示字体内嵌 **霞鹜文楷 v1.530**（`LXGWWenKai-Regular.ttf`，SIL OFL 1.1，含保留字体名附加许可，见 `LICENSES/OFL-LXGWWenKai.txt`）。提示字从原字体提取轮廓画成矢量图形印在字帖 PDF 里，**不得把修改/子集版作为独立桌面字体分发**；品牌名渲染使用未修改原字体文件。**严禁打包本机苹方（PingFang）等非自由字体**。
- **用户不会 Rust**：代码必须直白、模块小、注释解释「为什么」；所有行为靠自动化测试约束，不靠人工点界面猜。

## 2. 技术栈与依赖纪律

- **语言**：Rust **1.101.0**（由根目录 `rust-toolchain.toml` 锁定，GPUI 0.3 需要 1.101 的 `trim_prefix` 等标准库特性；本机默认 1.96 编译不过）。edition 2024，Cargo workspace。
- **核心 crate 红线**：`core-*` 全部纯 CPU、纯 Rust 图像算法，禁止依赖 `gpui`、OpenCV 或任何 GPU API。图像用 `image` + `imageproc`，并行用 `rayon`。
- **PDF 光栅化**：`PdfRasterizer` trait 默认实现用纯 Rust `hayro`（保留 RGB 输出），`pdftoppm` 仅作开发对照工具，**绝不作为用户机器运行时依赖**。实测结论（阶段 0 已通过测试）：
  - 矢量模板 PDF（内嵌霞鹜文楷子集 + 矢量框 + QR）：渲染像素精确、中文提示字正常、`rqrr` 一次解出 QR。
  - 图像型 PDF：raw 无损像素 IoU=1.000、Flate 无损 IoU=1.000、JPEG(DCT) IoU=0.999 且 QR 全解出。
  - JBIG2（pdf.js 真实样本含 JBIG2Globals）：`hayro-jbig2` 与 MuPDF 逐像素墨迹 **IoU = 1.0000**。
  - CCITT G3/G4：内置纯 Rust `hayro-ccitt` 解码，真实传真样本正常渲染。
  - 因此**无需引入 C++ PDFium**，也**不需要用户安装 poppler**（`pdftoppm` 仅开发对照）。
- **模板 PDF**：`printpdf` 0.14（关闭默认 html/text_layout feature，避免拉入 azul/rust-fontconfig；保存时设 `subset_fonts=false, image_optimization=None`）+ `qrcode`（qrcode-rs）矢量矩阵绘制；提示中文字**只用 `ttf-parser` 读取霞鹜文楷字形轮廓、画成 PDF `DrawPolygon`（NonZero 填充的矢量图形），绝不往 PDF 嵌入外部字体文件**（已实测 `printpdf 0.14` 配 subsetter 外部字体在 Poppler 报 `Unknown font tag` 整片不显示、在 MuPDF 显示成 `?`，只有 hayro 能显示；矢量轮廓则全阅读器一致）。页脚编号只用内置标准 Helvetica。
- **矢量化**：直接调用 `visioncortex = "=0.9.3"` 的 `BinaryImage::to_clusters(false)` + `Cluster::to_compound_path`（等价于 vtracer 0.6.5 的 binary cutout 核心，但不引入 vtracer 包装层的 clap 2 / image 0.23 冗余，且其顶层包装存在角度未转弧度的缺陷）。**注意底层 `corner_threshold` 与 `splice_threshold` 单位是弧度，必须 `.to_radians()` 转换**；不使用 vtracer 1.1（其 lineart 模式是单线宽中心线追踪，会丢失笔迹粗细）。输入 `ink_mask` 约定 255=墨、0=白。
- **字体编译**：`kurbo`（三次贝塞尔转二次）+ `write-fonts` 手工组装表。**禁用**低验证度的 `svg2ttf`。用 `ttf-parser` 回读校验；外部开发测试可用 Python Pillow（FreeType）/`fontTools` 做真实光栅化验证，但不作为运行时依赖。
- **Linux 本机链接说明**：GPUI Linux 链接需要 `libxkbcommon-x11`。本机未装 `libxkbcommon-x11-dev`（无 sudo 密码），已在 gitignored 的 `target/syslibs/` 放置指向系统 `libxkbcommon-x11.so.0` 的软链，并由 `.cargo/config.toml` 的 `target.x86_64-unknown-linux-gnu.rustflags = ["-L","native=target/syslibs"]` 生效。新机器优先直接安装 `libxkbcommon-x11-dev`。
- **网络与构建**：Cargo 已配阿里云 sparse 镜像（`CARGO_HOME=/home/luoooo/data/rust/cargo`）；国外资源走 SOCKS5 `socks5://127.0.0.1:30808`（`NO_PROXY=mirrors.aliyun.com`），不把个人代理写进仓库文件。编译产物留在 `/home/luoooo/data`（空间充足），不要把 target 放到 `/tmp`。

## 3. 字体几何与图像处理的第一性原理规则（核心中的核心）

1. **禁止逐字按墨迹紧框拉伸！**
   - `cell_inner_rect -> em_box` 必须是**每个预设固定的仿射映射**（scale + 基线平移），保留用户在格子里写大写小、写高写低的相对关系。
   - 字身框默认：`unitsPerEm = 1000`，基线 `y = 0`，字身上部约 `+800`，下伸约 `-200`（具体由预设 `em_box` 定义）。格子底部不对应基线——**格子内的基线参考线对应 `y = 0`**。
   - 用户的 `scale / offset_x / offset_y / advance_width` 微调在固定映射结果之上叠加。
2. **参考线「掉色」（drop-out）原理**：
   - 字帖框内只画**高 R 浅青色基线与中心线**：固定用 `#D8F6FA`（RGB = 216/246/250，R/白 ≈ 0.85）。**严禁纯青 `#00FFFF`（R=0 在 R 通道里就是黑线！）**。黑边框在切格内缩时排除（内缩比例 5.5% 格宽（基线位于框高 76% 处），线宽 0.35mm 远在切线之外）。
   - 光栅化输出 RGB 后，**格子内部用 R 通道提取墨迹**：用比例阈值 `R < local_bg_R × 0.72`（local_bg_R 用大窗口中位数/分位数估计局部纸色）：浅青参考线 R 与纸色比值 ≈0.85–0.90 被保留为白底，黑/蓝黑墨水/铅笔比值 ≈0.2–0.4 判为墨迹。参考线天然消失，且抗阴影梯度，不会堵死 `口`/`o` 孔洞。
   - 四角定位块与 QR 检测使用亮度灰度图。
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
  ├── project.json          # family_en, family_zh, ps_name, project_id, units_per_em, ascender, descender
  ├── glyphs.json           # "U+4E2D" -> { active_id, candidates: [...], advance_width, offset_x, offset_y, scale }
  ├── templates/
  │   └── template_map.json  # page_id -> { project_id, preset_id, cols, rows, page_index, cells: [{row, col, codepoint}] }
  └── glyphs/
      └── U+4E2D/<cand_id>.svg   # SVG 只存文件，glyphs.json 里只存相对路径 svg_path，不重复内嵌 SVG 文本
  ```
  - 预设参数是代码里的版本化常量（`preset_id` 如 `pen_a4` / `brush_a4` / `patch_a4`），不再维护一份容易和代码漂移的 `presets.json`。
- **冲突与幂等**：
  - 默认策略 **Keep as Candidate**（保留为候选，绝不默认覆盖用户手写成果）。可选 Overwrite / Skip。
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
- `crates/core-template/`：预设几何、字符去重与内置字表、页 ID 与 QR 编码、字帖子集化与 PDF 生成。
- `crates/core-vision/`：`PdfRasterizer`（默认 `hayro`）、四角定位块检测、四点单应与 warp、`rqrr` 解码、R 通道二值化与去噪、切格、单图二值化导入。
- `crates/core-vector/`：按预设调用 `vtracer` → 固定 `cell_inner -> em_box` 仿射变换 → SVG 写出与 kurbo 路径模型（供打字预览与编译共用）。
- `crates/core-font/`：路径 → 二次曲线 → `write-fonts` 组装 TTF；计算动态字宽；提供纯轮廓排版预览数据。
- `crates/app-gui/`：`gpui-kit = "=1.1.0"` 桌面应用，严格遵循下方 UI 视觉规范。

## 7. UI 视觉规范（经 `frontend-design` 设计，写 UI 前重读）

- **意象**：硬笔书法练习簿与文具桌面，用户自己的笔迹是绝对主角。禁止奶油米色+赤陶橙 AI 默认配色、金融后台风、SaaS 卡片墙、全大写英文眉标、装饰性 `→` 箭头。
- **色彩 Token**：背景 `paper #F4F6F3`、面板 `sheet #FFFFFF`、细线 `rule #D9E1DC`、主色 `pine #1F4D3A`（松绿）、正文 `ink #1E2A32`、次要 `muted #66736E`、错误/缺字点缀 `#B4382C`（朱砂，极少用）、浅青参考线 `#9AD6D8`。
- **布局**：推荐窗口 `1200×780`（最小 `1060×680`）；顶栏 `52px`；左侧步骤栏 `216px`（四个步骤用状态圆点，不用大号 01/02 装饰）；表单内容左对齐且最大宽 `720px`。
- **排版细节**：正文系统无衬线 13–14px，页面标题 22px，辅助说明 12px（不小于 12px）；圆角分级（面板 6 / 控件 4 / 字格 3）；间距按 4px 步进；边框分层代替重阴影。
- **说人话文案**：滑块叫「大小 / 高低 / 左右位置 / 字间距」（不用术语）；候选叫「第 1 次 / 第 2 次」；按钮写动作（「生成字帖 PDF」），反馈复用同一动词（「字帖 PDF 已生成」）。错误不道歉、不含糊，直接告诉原因和下一步怎么做。
- **性能预算**：字形网格禁止每帧解析 SVG——用 `96×96` 缩略图 LRU 缓存（上限 1500 张约 54MB），仅检查器和打字预览画矢量路径；PDF/图像/vtracer/字体编译必须在后台线程执行，主线程只收结果刷新。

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
- **本地预览打包**：开发机无 sudo 密码时，`target/syslibs/` 放置 `libxkbcommon-x11.so` 本地软链供链接；本地手测包在 `dist-local/`（已 gitignore，打包副本用 `strip` 去掉调试符号，避免 680MB 单文件）。

- **字帖预设几何当前定版**：`pen_a4` = 8 列 × 9 行（72 格/页，书写框约 17mm 方形，提示条 6mm，提示字身 `prompt_em_mm=5.0mm`）；`brush_a4` = 4×5（提示条 8mm，字身 6.4mm）；`patch_a4` = 5×6（提示条 7mm，字身 5.4mm）。提示字可见性测试（`prompt_visibility.rs`）强制同时通过 hayro 和 Poppler `pdftoppm` 无 `Syntax Error` 渲染检查。

- **安装包构建**：Linux 的 `.deb` / `.rpm` / `.tar.gz` 统一由 `scripts/package_linux.sh` 生成（CI 与本地共用同一脚本，CI 设 `REQUIRE_RPM=1` 并安装 `rpm` 包提供 `rpmbuild`）。预编译只提供 macOS arm64（Apple Silicon），**不打包 macOS Intel（x86_64-apple-darwin）**。
