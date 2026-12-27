# AGENTS.md — 手写字体工坊（纯 Rust 核心 + GPUI Kit）

> 本文件是 AI 与开发者的唯一项目规范。架构、数据模型、预设几何、字体规则或已拍板决策变更时必须同步更新本文件。

## 1. 产品定位与已拍板决策

**目标**：100% 本地离线、跨 Windows / Linux / macOS 的桌面工具，让普通人把纸上的手写字变成可安装打字的 `.ttf` 字体。

**已拍板决策（不要擅自回退）**：
- **轻量起步、增量扩字**：新建项目不设多档选择，统一只有一个「新建项目」动作，默认预填英文数字 62 字 + 一级字表最高频前 300 字（共 362 字，`starter_chars`）作起步，后续按《通用规范汉字表》一/二/三级逐级参考加字或经补字 PDF、单字拍照扩字。内置分层字池（`core-template/assets/charset/*.txt`，开发期由 `scripts/build_charsets.py` 生成并 `include_str!` 内嵌、经霞鹜 cmap 过滤确保提示字可印）：`hanzi_simp_common`（通规一级 3500 全集，按六亿语料字频降序）、`hanzi_tgh_level2`（二级 3000）、`hanzi_tgh_level3`（三级 1605）、`hanzi_simp_tgh_all`（通规全量 8105，即上述三级顺序拼接）、`hanzi_trad_common`（Big5 标准常用区 5401，按对应简体字频重排）、`hanzi_trad_ext`（6444，以繁体常用 5401 为前缀），外加 `ascii_alnum_set`（62 个字母数字）与 `symbol_set`（中英标点与常用符号）。字频与 OpenCC 映射数据为 Apache-2.0（见 `LICENSES/ThirdParty-Notices.md`），只内嵌纯汉字序列。
- **简繁共存一个工程，运行时不做简繁转换**：同一字体项目与 TTF 内简体字、繁体字按各自 Unicode 码点独立建条目与 cmap 映射（如「国 U+56FD」与「國 U+570B」互不覆盖）；简繁同形字（如山、人）只写一次两边共用。不拆简繁两个工程，也不内嵌简繁转换器。
- **采集方式**：主输入为扫描仪多页 PDF（Flate / JPEG / CCITT G4 / JBIG2，200–600 DPI，允许缩放偏斜）；辅以「单字 + 照片」补字（选文件 / 拖入 / 粘贴剪贴板截图）。**绝不 OCR，字符必须由用户确认或输入**。
- **GUI 栈**：仅用 `gpui-kit = "=1.1.0"`（默认后端即上游 `gpui =0.3.0`），不混开第二渲染核心（`gpui-fast`/`gpui-pre`）。UI 直接调同进程 Rust 核心 crate，禁止 IPC/JSON 桥。升级 gpui-kit 须单独立项跑全量测试。
- **代码许可与第三方许可**：代码 MIT（`Cargo.toml` workspace `license = "MIT"`）；GPUI / GPUI Kit 为 Apache-2.0（随包带 `LICENSES/Apache-2.0.txt` 与 `LICENSES/ThirdParty-Notices.md`）。
- **字体许可红线**：默认提示字体霞鹜文楷 v1.530（`LXGWWenKai-Regular.ttf` 仅 `include_bytes!` 内嵌，SIL OFL 1.1 + 保留字体名，见 `LICENSES/OFL-LXGWWenKai.txt`）。提示字只读轮廓画矢量图形印 PDF，**不嵌字体文件、不把修改/子集版作为独立字体分发**。**严禁打包苹方（PingFang）等非自由字体文件进仓库/安装包**；运行时读本机字体画提示字允许（不进安装包、不嵌 PDF、不离开本机）。
- **代码风格**：面向不懂 Rust 的用户，代码直白、模块小、注释解释「为什么」，行为靠自动化测试约束。
- **分支、PR 与发版纪律（AI 必须遵守）**：PR 只允许合到 `dev`；推 `dev` 不触发 CI；测试由用户本地 `cargo test` 或在 Actions 网页手动 `workflow_dispatch` 跑。**合并到 `main`、打 tag 发版由用户本人决定并亲自执行**，AI 不得擅自合 `main`、打 tag 或推 tag 发版（仅用户当次明确指令代发该次版本时除外）。

## 2. 技术栈与依赖纪律

- **工具链**：Rust `stable`（最低 1.100，`rust-toolchain.toml` 指定 `channel = "stable"`；GPUI 宏用到 1.100 稳定的 `str::trim_prefix`），edition 2024，Cargo workspace。CI 需先更新/安装 `stable` 防 runner 预装版本过旧。
- **核心 crate 红线**：`core-*` 纯 CPU、纯 Rust 图像算法，禁止依赖 `gpui`、OpenCV 或任何 GPU API。图像用 `image` + `imageproc`，并行用 `rayon`。
- **PDF 光栅化**：默认纯 Rust `hayro` 输出 RGB（已验证矢量模板、Flate/JPEG 图像、JBIG2 与 MuPDF IoU≈1.0、CCITT 正常）。`pdftoppm` 仅作开发对照测试，**绝不作为运行时依赖**；不引入 C++ PDFium。
- **模板 PDF**：`printpdf` 0.14（关默认 html/text_layout feature；保存设 `subset_fonts=false, image_optimization=None`）+ `qrcode` 矢量矩阵。提示字用 `ttf-parser` 读轮廓画 `DrawPolygon`（NonZero 填充，支持 `curve_to` 三次曲线），**绝不嵌入外部字体文件**（嵌字体子集在 Poppler/MuPDF 实测不兼容）。缺字逐字回退霞鹜；文件不可读整批回退并提示。用 `fontdb`（`default-features=false, features=["std","fs","memmap"]`）枚举含「中」字形的字体（排除 `.` 开头内部字体与 LastResort）。页脚仅用内置 Helvetica。
- **矢量化**：直接调 `visioncortex = "=0.9.3"` 的 `BinaryImage::to_clusters(false)` + `Cluster::to_compound_path`；`corner_threshold`/`splice_threshold` 单位是弧度**必须 `.to_radians()`**。禁用 vtracer 1.1（lineart 丢笔宽）。`ink_mask` 约定 `255=墨, 0=白`。
- **字体编译**：`kurbo`（三次转二次）+ `write-fonts` 手工组表，用 `ttf-parser` 回读校验。**禁用 `svg2ttf`**。Python Pillow/fontTools 仅限开发期核查，不作运行时依赖。
- **仓库卫生**：不提交机器私有配置、绝对路径（如旧 `.cargo/config.toml` 软链）或个人代理；代理/Cargo 镜像放用户级配置。

## 3. 字体几何与图像处理的第一性原理规则

1. **禁止逐字按墨迹紧框拉伸**
   - 字帖切格映射为预设固定的 `cell_inner -> em_box` 仿射变换（等比 scale + 基线平移），保留写大写小相对关系。
   - `unitsPerEm = 1000`，基线 `y = 0`（对应纸面框内 76% 处的浅灰虚线基线），字身约上 `+800`、下伸 `-200`。格子底边不对应基线。
   - 用户微调 `scale / offset_x / offset_y / advance_width` 在固定映射之上叠加。
2. **参考线掉色与 R 通道提笔画**
   - 框内三条 **浅灰虚线，基线与副线分层**：76% 下横虚线 = 落笔基线（映射 `y=0`），用 `#CCCCCC`（R=G=B=204）且虚线稍连贯；50% 横/竖虚线仅供书写参考，用 `#DCDCDC`（R=G=B=220）更浅更疏安静退后。样式常量以 `preset.rs` 为准：`GUIDE_BASELINE_RGB` / `GUIDE_BASELINE_DASH_MM=2.4` / `GUIDE_BASELINE_GAP_MM=1.0` 与 `GUIDE_RGB` / `GUIDE_DASH_MM=1.6` / `GUIDE_GAP_MM=1.4`，线宽统一 `GUIDE_WIDTH_MM=0.28`；`pdf.rs` 用 `push_dashed_line` 画断开短 `DrawLine` 段（不依赖 PDF dash 状态，保证各阅读器与打印机渲染一致），示意图 `schematic.rs` 同步画两种虚线（横 2px 高、竖 2px 宽一致）。**定位靠四角黑块、识别靠页脚 QR、切格靠固定几何内缩 5.5%，均不读这三条线**。**严禁改成低 R 深色（R≤170 左右）或纯青 `#00FFFF`**。
   - **为什么用中性浅灰而不用旧浅青 `#D8F6FA`（第一性原理）**：彩色/灰度扫描只看 R 通道，基线 R=204、副线 R=220 都远高于判墨阈值（纸白 235–245 时 `thr` 约 169–176），稳定判白消失；黑白打印机只有黑碳粉，旧浅青按亮度加权转成灰度 237.5（仅约 6.8% 黑度），低于激光半色调稳定显影能力会断线甚至整条消失（看不见基线会让字底偏离 `y=0`），或被驱动「纯黑白文本增强」二值化成黑线。改用 R=G=B 的中性浅灰后任何驱动灰度公式结果都与 R 值相同（基线约 20%、副线约 14% 黑度），打印清晰且扫描 R 不变。线宽统一保持 0.28mm（不低于激光半色调网点间距 0.2–0.3mm），不盲目调细。
   - 格内用 R 通道阈值 `R < local_bg_R × 0.72`（封顶 185，`local_bg_R` 取 85 分位数）：浅灰虚线判白消失，黑/蓝黑/铅笔/纯蓝墨水判墨。`despeckle_mask` 仅清 4 连通 ≤4px² 噪点，**救不了连通实线**，参考线不混入靠的是纸面灰度本身高于阈值。定位块与 QR 用亮度灰度图。
   - **使用边界（README 与界面提示必写）**：彩色或黑白打印机均可直接打，但黑白机必须用普通「灰度/黑白」模式，**禁用「纯黑白文本 / 线条增强 / 1-bit 二值化」打印模式**；扫描限 24-bit 彩色或 8-bit 灰度 300–600 DPI，**禁用 1-bit 黑白扫描**（会把参考线阈值化成脏线）；红/橙/粉色笔 R 高会被滤掉，禁用。测试 `core-vision/tests/mono_print_guides.rs` 模拟黑白激光半色调+网点扩大+扫描劣化验证留白格、字腔与笔画外沿零污染。
   - **单字拍照落位**：照片紧框裁剪会抹掉绝对大小，`vectorize_photo_mask` 只做中性等比映射，`photo_initial_layout(ch, neutral_bez)` 按**用户输入字符**类别定初始字高与底边（汉字 760 底 0；`.` 85 底 0；小写 x 高 460 底 0；`g/p/q/y` 总高 660 底 -190；逗号 95 底 -70；引号顶挂等），落位直接写进基准轮廓 `placed_bez`（严禁拉满统一字高）。校样滑块为 3 个（大小/高低/左右位置，**不放字间距滑块**；初值 `scale=1.0`，`ox/oy=0`），预览与提交共用 `current_final_bez` 现场按输入字符算（字宽固定取 `adv_rec`，大小/位置相对 `placed` 基准框缩放平移），返回值即滑块值，不依赖 render 副作用、不回写滑块。
3. **字宽 advance_width 与微调/标准大小规则**：汉字与全角标点 `1000`（居中）；半角按墨迹宽 + 边距（左右各 45）计算；检查器与校样面板均不提供改 `advance_width` 的「字间距」滑块（新拍照字以 `adv_rec` 落库，已有条目的字宽不被单字/批量大小微调改动）。
   - **微调范围与绕中心模型（三参数彻底解耦）**：共享范围常量以 `core-model` 的 `ADJUST_SCALE_MIN=0.02`/`ADJUST_SCALE_MAX=20.0`/`ADJUST_OFFSET_LIMIT=32000` 为准（只防 0/负缩放与 i16 溢出）；模型 `GlyphAdjustUpdate::apply_to`、`update_adjustments_batch`、`core_font::adjustment_matrix` 全部共用这些常量。**统一公式（`core_font::adjustment_matrix` / `apply_adjustment(src, scale, ox, oy)`）**：设基准轮廓墨迹中心为 `(bx, by)`，`x' = s·(x - bx) + bx + ox`、`y' = s·(y - by) + by + oy`——即 `scale` 只绕基准墨迹中心缩放，`ox/oy` 是「字中心相对基准中心的平移量」（最终字中心 = `(bx+ox, by+oy)` 与 `s` 无关），且 `(scale=1, ox=0, oy=0)` 严格等于纸面原映射。因此**拖「大小」滑块只改 `scale`，绝不需要也不允许改写 `offset_x/offset_y`**（旧的 `compensate_scale_offsets` 补偿与拖动锚点机制已彻底删除，不得恢复）；批量「大小倍率」同样只乘 `scale` 不动偏移。`photo_initial_layout` 后的校样滑块直接作用于 `placed`（提交时若已有 entry 共享参数用 `core_font::bake_into_base(final_bez, s, ox, oy)` 做精确逆折算）。界面滑块量程为大小 5%–500%、位移 ±2000。**老工程迁移**：`ProjectMeta.adjust_center_model`（`#[serde(default)]`，`Project::create` 新工程直接为 `true`）为 `false` 的老工程在 GUI `open_project_at` 里经 `core_font::migrate_center_adjust_model` 一次性等价换算（`scale==1` 不变，`scale!=1` 反解 `ox_new = ox_old + (1-s)·(adv/2 - bx)`、`oy_new = oy_old + (s-1)·by` 保持视觉轮廓不变，经 `Project::remap_adjust_offsets` 忽略 locked 改写偏移并落盘，再置标记 `true` 保证幂等只跑一次）。
   - **方格预览半角居中**：`render_hand_glyph_inner`（缩略图/检查器稿纸/校样墨层共用）把字的 `advance_width` 区间中点 `adv/2` 放在画布中心（`adv=1000` 时等价于旧 `x=500`）；因为半角矢量化墨迹在自身原点右侧 `[45, adv-45]`，若固定把 `x=500` 放中间会把英文画到格子左半边。TTF 编译与 `render_typing_strip` 仍按 origin `0` + `advance_width` 排版不变。
   - **一键统一为标准大小**：`core_vector::standard_glyph_layout(ch, base_bez)` 做等比落位（**绝不按宽度拉伸**：汉字类统一 760 高底落 `y=0`、横向墨迹中心对齐 500、宽限 880；英文/数字/标点按内置霞鹜同字符墨迹高度与基线底边乘 `0.9` 等比缩放——`i` 含点总高、`g/j` 下伸、括号跨基线、句号小点都按真实参考字比例）。`core_font::standardize_adjustment` 对基准 SVG 反解出 `(adv, ox, oy, sc)`（scale 千分位取整后反解，内存与落盘一致），只改微调参数不改 SVG 文件。注意它与保留旧表的拍照初始落位 `photo_initial_layout` 职责不同，二者共用 `place_uniform_outline` 等比落位函数。`U+0020` 空格无轮廓 `advance_width=500`，`U+3000` 全角空格无轮廓默认 `1000`。全角范围以 `is_cjk_or_fullwidth` 为准（含 `—`、`…`、弯引号、`·`）；`…` 按目标宽 860 落位，全角字最大墨迹宽限 880 防超宽压邻字。全角 `，`（U+FF0C）与半角 `,`（U+002C）独立建条目绝不混同。
4. **模板安全几何（单测断言）**：A4 `210×297mm`；四角定位块外缘距纸边 `>= 12mm` 且与书写框黑线净距不相连；提示条净高 `>= 4.5mm`（框内除浅灰虚线参考线外全空）；相邻框净间距 `>= 2.5mm`；页脚 QR 边长 `>= 20mm`、静区 `>= 2mm`，印可读 `page_id` 与页序。预设参数以 `preset.rs` 常量为准：`pen_a4` 8×9（`prompt_em_mm=4.6`）、`brush_a4` 4×5（6.0）、`patch_a4` 5×6（5.0）。提示字用固定 `prompt_em_mm` 等比缩放 + **共享基线锚定**（基线在框顶上方 `header_h_mm × PROMPT_BASELINE_ABOVE_BOX_FRAC=0.30` 处，`prompt_baseline_y_top_mm`）+ 横向墨迹中心对齐框中心，**严禁按单字墨迹下缘 `min_y` 对齐**（会把高悬的「一」拽到贴框线）；PDF 与界面示意图统一调 `Preset::prompt_glyph_affine`（纸面毫米、Y 向下），示意图取前 6 字按示意图自身列数 `cols` 取索引。**页眉书写帮助**：在两颗上定位块之间、首行提示字上方空白带，用提示字体矢量轮廓（自定义缺字回退霞鹜，不嵌字体、不用无中文的 Helvetica）画两行中文说明（`PAGE_TIP_LINE1/LINE2`、`PAGE_TIP_EM_MM=3.0`、基线 `PAGE_TIP_LINE1_Y_MM=14.6`/`PAGE_TIP_LINE2_Y_MM=20.0`），按各字 `glyph_hor_advance` 排版居中于纸面中线；单测断言所有提示墨迹 `x∈[22,188]`、`y_top∈[10.5,21.8]`、距定位块净距 `>3mm`、距首行提示字净距 `>2.5mm`。

## 4. 零 OCR 映射、不可变 ID 与增量存储

- **页 ID 与 QR**：`page_id` 形如 `H1-20261226-<proj4>-<seq3>`；QR 编码 `HF1|<proj8>|<page_id>`。导入先比对 `proj8` 与当前项目 `project_id` 前缀（不符判为其他项目的纸拒绝合并），`template_map.json` 找不到 `page_id` 明确报错不猜测。
- **追加不覆盖**：`template_map.json` 已有 `page_id` 永不改删；补字生成新 `page_id`。
- **原子持久化**：JSON 写入统一「写同目录带进程内原子序号的 `.tmp` → 旧文件复制 `.bak` → `rename` 原子替换」；`glyphs.json` 所有读-改-写入口（`merge_glyphs`/`ensure_space_glyph`/`set_active_candidate`/`update_adjustment`/`update_adjustments_batch`）必须在 `GLYPHS_WRITE_LOCK` 内串行；`update_adjustment` 委托 `update_adjustments_batch`（单锁一次读表、一次 `save_glyphs` 落盘，多选/整批调整必须走它而非逐字循环）；同一次 `merge_glyphs` 内所有新候选共用同一个 `imported_at`（避免大导入跨秒拆成碎时间批次）；`append_template_pages` 在独立的 `TEMPLATE_MAP_WRITE_LOCK` 内串行（两把锁互不嵌套）。
- **扫描方向自校正与内存上限**：纸放颠倒/侧放（90°/180°/270°）时依次旋转源页尝试定位，只在**页脚邻域**（`cx_mm∈[16,76]`、`cy_mm∈[245,295]`）解出合法 `HF1` QR 才认定正立并切格，找不到明确报错拒绝；多页分析在最多 4 线程的共享 rayon 池内逐页并行光栅化并当场按值分析，单页 RGB 用完即释放不跨页累积；默认 KeepAsCandidate / Skip 策略在矢量化前按单调规则预筛跳过注定判重的格子（Overwrite 会清旧候选属非单调，不预筛）。
- **项目目录结构**：
  ```text
  <project>/
  ├── project.json          # family_en/family_zh/ps_name/project_id/units_per_em/ascender/descender + 可选 prompt_font_path/prompt_font_index/prompt_font_label/adjust_center_model（均 #[serde(default)]）
  ├── glyphs.json           # "U+XXXX" -> { active_id, candidates: [...], advance_width, offset_x, offset_y, scale, locked（可选，#[serde(default)] 默认 false） }
  ├── kerning.json          # 可选英文字偶距：{ enabled, auto: {key: i16}, manual: {key: i16} }，manual 覆盖 auto
  ├── templates/
  │   └── template_map.json  # page_id -> { project_id, preset_id, cols, rows, page_index, cells: [{row, col, codepoint}] }
  └── glyphs/U+XXXX/<cand_id>.svg   # SVG 存文件，glyphs.json 只存相对 svg_path
  ```
  预设参数只存代码常量（`preset_id`：`pen_a4`/`brush_a4`/`patch_a4`，代码引用统一用 `PEN_A4_ID`/`BRUSH_A4_ID`/`PATCH_A4_ID` 常量），不维护易漂移的 `presets.json`。
- **保存位置**：默认父目录用 `dirs::document_dir()`（退 `dirs::home_dir()`）下 `手写字体工坊`，**绝不落系统临时目录**；创建前用 `logic::unique_project_dir` 预览完整路径，`StudioApp.save_dir` 为唯一字段（不留 override 兼容层）。
- **冲突、幂等与微调归属**：
  - 扫描导入默认 **Keep as Candidate**（可选 Overwrite / Skip），不默认覆盖用户成果。
  - 拍照补字收进：合并新候选后 `set_active_candidate` **立即显示新写法**，旧候选完整保留可切回。
  - 每个候选记 `source_pdf_sha256` 与 `page_id`；同源重复导入自动跳过。`advance_width/offset_x/offset_y/scale` 是**字符级共享参数**：拍照存 `placed_bez` 原始 SVG、校样滑块写 `update_adjustment`（已有 entry 的非默认 `scale/offset` 用逆仿射抵消保持旧候选与 TTF 一致），切换 `active_id` 保留这些参数。
  - **Kerning 存储规则**：独立存 `kerning.json`（绝不塞进以 `"U+XXXX"` 为键的 `glyphs.json`），key 用 `"U+XXXX U+XXXX"` 单空格分隔（禁逗号分隔防英文逗号本身入对歧义）；`auto` 与 `manual` 两层，`manual` 覆盖 `auto`（含 `manual=0` 明确归零），重算推荐只刷新 `auto` 不冲手动值；`enabled=false` 时不生效。老项目无 `kerning.json` 时 `load_kerning` 返回 `Ok(默认空表)` 且不主动写文件；文件损坏先回退 `.bak`，主备皆坏返回 `Err` 防覆盖备份。界面改 Kerning 走原子副本 `save_kerning` 成功后才更新内存 `self.kerning` 并递增 `kerning_rev`；预览与导出取生效表统一调 `KerningData::active_char_pairs()`（内含 `enabled` 判断）。

## 5. TTF 编译硬性规则

- **GID 0 为 `.notdef`**：画简单矩形方框轮廓。
- **坐标翻转**：SVG Y 向下转 TrueType Y 向上，固定字身映射定 `y=0` 基线，四舍五入 `i16` 并做范围钳制/报错。
- **二次曲线**：`kurbo` 三次转二次后相邻 off-curve 之间插隐含 on-curve 中点；on-curve 点设 `FLAG_ON_CURVE`。
- **非零环绕方向**：外轮廓与内孔方向相反，保证 `o`/`口`/`日` 空心（测试用非零环绕点内判定验字腔中心）。
- **微调参数与候选关系**：`advance_width/offset_x/offset_y/scale` 是字符级共享参数；批量/标准大小只改这些参数、不动基准 SVG 与 `active_id`。
- **恢复默认语义**：`reset_adjust_for` 先把当前最终轮廓烘焙回选用候选 SVG 再清零 `scale/offset`（保持屏幕看到的形状不变、不撤旧参数出错），自然字宽全角 1000、半角 `墨迹宽 + 90`（不硬压 500）。
- **表完整性**：`cmap`（format 4 + 12）、`glyf`、`loca`、`hmtx`、`hhea`、`head`、`maxp`、`name`、`OS/2`（`fsType = 0`）、`post`（format 3）。`name` 含 `(3,1)` UTF-16BE 与 `(1,0)` 记录（中英文家族名、无空格 ASCII PS 名）。`hhea` 与 `OS/2` typo/win ascender/descender 合理一致防 Windows 裁切。
- **Kerning 表（`GPOS`）**：英文字偶距用 **OpenType `GPOS`**（不用老式 `kern` 表，Mac CoreText 优先/只认 GPOS）：`kern` feature、`PairPos` format 1、脚本 `DFLT` + `latn`（升序，`LangSys` `required_feature_index=0xFFFF`）；调整量放左字 `valueRecord1.x_advance`（后续字整体平移不错位），`valueRecord2` 全空 format 0；`PairSet` 按 `second_glyph` 升序、`pair_sets` 顺序与 `Coverage` 一致；无有效非零对时不写 `GPOS`；绝不改 `hmtx` 字宽。测试用 HarfBuzz `hb-shape`（本机已装，对比开 kern 与 `--features=-kern` 的 `x_advance`）验证真实排版生效。
- **自动 Kerning 估算**：`core_font::auto_kern_pairs` 按各字经 `apply_adjustment` 后的最终 em 轮廓，在左右字垂直墨迹重叠高度区间均匀采 8 条横线量共同有墨行的间隙中位数求收紧量，并约束最紧行重叠不超 15 units；只做 ASCII 字母对白名单标点搭配（ASCII 撇号引号与字母、圆括号、全角句逗号叹问号 `，。！？` 与弯引号 `”’` 的中文挤压；高低错位搭配按「左字右缘到右字左缘目标水平净空」计算，全角目标 50、半角 45）；只计算已收集目标字符涉及的对；界面入口在「看字导出」打字条右侧「英文间距微调」（不加第 5 步），打字预览 `render_typing_strip` 与 TTF `GPOS` 同步生效。

## 6. 工作区 Crate 划分

- `core-model`：schema、原子 IO、`template_map` 追加、`glyphs.json` 合并去重、`kerning.json` 存取、字宽/全角判定规则（`is_cjk_or_fullwidth`/`default_advance_fallback`/`natural_advance_for_ink`）（无重算法依赖）。
- `core-template`：预设几何、字表、页 ID/QR、`prompt_font` 本机字体读取与 `outline_glyph_bez`（唯一 ttf-parser→kurbo 轮廓桥接）、PDF 生成（轮廓矢量 + 逐字回退）。
- `core-vision`：`hayro` 光栅化、四角定位与单应 warp、`rqrr`、R 通道二值化去噪、切格、单图二值化。
- `core-vector`：visioncortex 轮廓 → 固定映射（扫描）或中性映射 + `photo_initial_layout`（拍照）→ SVG / `BezPath`。
- `core-font`：路径转二次 → `write-fonts` 组装 TTF（`gpos.rs` 组 GPOS）、`kerning.rs` 自动 Kerning 估算、动态字宽、`apply_adjustment` 与 `adjustment_matrix`（绕基准墨迹中心模型，预览/编译/Kerning/画布命中唯一来源）、`bake_into_base`（校样提交逆折算）、`migrate_center_adjust_model`（老工程一次性等价迁移）、`standardize_adjustment`、`collect_project_glyphs`（rayon 并行读 SVG 直接产出 `GlyphInput`）。
- `app-gui`：`gpui-kit = "=1.1.0"` 桌面应用（`photo_sheet.rs` 校样面板、`prompt_font_ui.rs` 提示字体选择面板、`kerning_ui.rs` 字偶距面板、`lru.rs` `LruMap` 有界淘汰缓存）。

## 7. UI 视觉规范（写 UI 前重读）

- **意象与禁令**：硬笔练习簿与文具桌面，用户笔迹为主角。禁奶油米色+赤陶橙默认配色、金融后台风、SaaS 卡片墙、全大写英文眉标、装饰性 `→` 箭头。
- **色彩 Token**：`paper #F4F6F3` 背景、`sheet #FFFFFF` 面板、`rule #D9E1DC` 细线、`pine #1F4D3A` 主色、`ink #1E2A32` 正文、`muted #66736E` 次要、`#B4382C` 朱砂（仅错误/缺字点缀）、`#9AD6D8` 浅青参考线（仅用于屏幕校样稿纸/检查器画布，纸面参考线为浅灰虚线基线 `#CCCCCC`、副线 `#DCDCDC`）。
- **滚动条**：全局 `scrollbar_mode = ScrollbarMode::Always` 在 `theme.rs` 设定（默认 `Scrolling` 在 macOS 自动隐藏下几乎看不见）；GPUI 裸 `overflow_y_scroll()` 与 `uniform_list` 自身不画滚动条，新增滚动区必须把持久 `ScrollHandle` / `UniformListScrollHandle` 同时 `.track_scroll(&handle)` 和 `.vertical_scrollbar(&handle)`（`component::scroll::ScrollableElement`），右侧配 `pr(px(12.))` 给滑块留位；`uniform_list` 的 `.track_scroll` 加在 `UniformList` 上、`vertical_scrollbar` 加在外层容器 `div` 上，内容不溢出时 `Scrollbar` 自动隐藏。回归测试 `tests/scrollbars.rs`。
- **布局与排版**：窗口推荐 `1200×780`（最小 `1060×680`）；顶栏 `52px`、左侧栏 `216px`（四步导航不加大号 01/02 装饰）、表单左对齐最大宽 `720px`。正文 13–14px、标题 22px、辅助文字 `>=12px`；圆角分级（面板 6 / 控件 4 / 字格 3）；间距 4px 步进；边框分层代替重阴影。左栏四步导航用 `nav_step_btn` 书签样式（选中浅松绿底 + 左侧松绿胶囊条 + 自定义子视图左对齐，**固定 36px 等高**，步骤 hint 放顶栏副标题，严禁在选中项下动态插行撑高其它导航）；`Button` 放进纵向 `flex_col` 默认会被交叉轴 stretch 成全宽灰条，自然宽按钮一律放进横向 `flex`/`flex_wrap` 行容器（或 `.items_start()`）并加 `.flex_none()`；给 `Button` 塞自定义多行子视图会被其单行内容区裁切，多行格子改用标准 `toggle_btn` 单行按钮。「印字帖」采用左「字」右「纸与打印」工作台布局：左列输入框 + 四行标签对齐的加字网格（`英文数字 / 简体 / 繁体 / 符号`），右列纸样卡正下方紧跟全宽主按钮 `btn-generate-pdf`（首屏常驻，小窗口也不被埋）。
- **文案与署名**：滑块叫「大小 / 高低 / 左右位置 / 字间距」，候选叫「第 1 次 / 第 2 次」；按钮与反馈复用同一动词（「生成字帖 PDF」→「字帖 PDF 已生成」，补字统一叫「收进字库」）；错误不道歉，直说原因与下一步。作者骆庚、仓库 `https://github.com/luo-geng/font_builder`、建议反馈邮箱 `rogan.luo@qq.com`：界面左栏底部常驻软件简介、反馈与作者合并为一行 `justify_between` 左右两组（左：`反馈：` + GitHub 图标直达 `issues` 页 + 邮箱图标点击复制邮箱；右：`作者：` + 主页小房子图标点击打开 `https://u-map.cn` + `骆庚`；12px `INK` 墨色，图标按钮 22×22；点邮箱后该行固定行高原地显示松绿「已复制邮箱：rogan.luo@qq.com」1.6 秒还原，不常驻邮箱地址与单独复制按钮）。
- **新建项目入口、分类字库与文案**：
  - **新建项目入口三处**（不得只在 `project.is_none()` 时出现）：顶栏常驻「新建项目」（`btn-top-new-project`）与「打开项目」（`btn-top-open-project`）；未打开项目时「起名字」页的新建表单；已打开项目时「起名字」页的「新建项目」（`btn-name-new-project`）。进入新建表单用 `show_new_project_form` 切换（不关当前 `project`），已打开项目时表单顶部提供「返回当前项目」（`btn-cancel-new-project`）取消；`attach_project` 成功后复位 `show_new_project_form = false`。
  - **无书写进度概念**：工程字库默认就是分类分级全套字，**与是否生成过字帖、`template_map.json` 格子数无关**。界面严禁出现书写进度条、「目标」「书写进度」「已写好 X / 字帖已排 Y」「当前 K 格」等进度或格数汇总；左栏只显示当前项目名与四步导航，项目信息页只列名称与位置，`refresh_from_project` 只读 `glyphs.json` 不读 `template_map.json`（不存 `printed_chars` / `progress_anim`）。单格状态用视觉区分即可：已写格显示手迹缩略图，未写格显示浅灰参照字与右下角小「缺」标。
  - **「看字导出」按分类分级展示**：网格全集由 `logic::library_pool_chars(&glyphs)` 提供——顺序拼接去重 `ascii_alnum_set`（62）→ `hanzi_simp_common`（一级 3500）→ `hanzi_tgh_level2`（二级 3000）→ `hanzi_tgh_level3`（三级 1605）→ `hanzi_trad_ext`（繁体 6444）→ `symbol_set`，末尾再追加字库中已写但不在内置池的其它字符（如拍照补的字），**每个码点只出现一次**（约 1.1 万字）。筛选按钮 `Filter::{All, AlphaNum, Level1, Level2, Level3, Trad, Symbol}`（标签：全部/英文数字/一级/二级/三级/繁体/符号）：一/二/三级按对应简体通规字池成员判定（`LazyLock<HashSet>` O(1) 查询）、繁体只匹配**繁体专属字**（`TRAD_ONLY_SET` = `hanzi_trad_ext` 去掉通规简体 8105 字池后的 3035 字）、英文数字为 ASCII 字母数字、符号为非汉字非标点空白；简繁同形字（如山、人）只在一/二/三级简体分级中出现，不在「繁体」里重复展示（不引入简繁转换表）。「全部」列表缓存只在 `glyphs_rev`、`filter` 或 `selected_batch` 变化时重算，缩略图仅在 `uniform_list` 可见行按需生成并走 LRU。
  - **「印字帖」加字分类与官方字表链接**：快捷加字按四行标签对齐网格（标签列宽 60px：`英文数字 / 简体 / 繁体 / 符号`）——英文数字（`ascii_alnum_set` 62）、简体按官方三级（`一级 +100`/`一级 +300` 用 `hanzi_simp_common`，`二级 +100` 用 `hanzi_tgh_level2`，`三级 +100` 用 `hanzi_tgh_level3`）、繁体（`常用 +100`/`常用 +300` 用 `hanzi_trad_common`，`扩展 +100` 用 `hanzi_trad_ext`）、符号（`symbol_set` 与 `zh_punctuation_set`），全走 `append_new_chars` 复用去重与连点累加；「清空输入框」（`qa-clear`）放在输入框标题行右侧。**规范汉字表参考链接**：新建表单与「印字帖」快捷加字标题右侧均提供入口（`btn-open-tgh-name` / `btn-open-tgh-print`），用 `cx.open_url` 打开中国政府网官方原文 `https://www.gov.cn/zwgk/2013-08/19/content_2469793.htm`（常量 `TGH_OFFICIAL_URL`），不往 PDF 页脚塞中文或长链接（页脚仅 Helvetica 且受 QR/定位几何约束）。新建项目按钮 id 统一用 `btn-create-small` 调无参 `create_project`（预填 `starter_chars` = 62 英文数字 + 一级字频前 300 共 362 字，不设多档选择）。
- **退出行为**：`main.rs` 启动调 `setup_quit_behavior` 与 `window.activate_window()` 前置激活。原生关闭按钮（Mac 左上红叉 / 其他右上 ×）在 `on_window_closed`（`Subscription` 必须 `.detach()`）检测 `windows().is_empty()` 后 `cx.quit()`；`cmd-q`/`ctrl-q` 绑定 `QuitApp` 调 `cx.quit()`。**不加菜单退出项，不加界面退出按钮**。
- **时间批次与统一选择模型（「看字导出」）**：时间批次主键 `BatchKey { source_sha, imported_at }`（同一来源文件同一次合并入库为一批；同秒不同 PDF 靠 sha 区分，重导同 PDF 靠时间区分），`collect_batches` 按 `imported_at` 倒序、统计批内去重字符数、区分「扫描/拍照」标签（本地 `MM-DD HH:MM` 用 `jiff` 格式化），`library_batches` 缓存随 `glyphs_rev` 失效；批次筛选与分类 `Filter` 正交叠加（字符属于某批 = 任一候选匹配该批 key）。**选择只有一份集合 `selected_chars: BTreeSet<char>`，严禁再加「多选模式」开关或独立单选字段**（`single_selected_char()` 在恰好选 1 字时推导返回）：点击已手写字格即 `toggle_char_selection` 切换勾选（左上常驻勾选框，选中松绿底+松绿框；缺字格不进选择集合，提示未写不参与），未写「缺」字永不进 `selected_chars` 保证计数=实际修改数。**选择与调整分区（顶部只管选，右侧恒管调）**：网格正上方 `render_selection_bar` 是**纯选择条**（只放 `btn-select-all`「全选当前」（加选当前筛选/搜索下已手写且未锁定的字）与 `btn-clear-selection`「清空」及右侧计数文字，**不放任何调整参数或统一按钮**）。右侧固定 292px 调整栏 `render_side_panel` 在 **0 / 1 / N 选中时都保留同一组控件与恒定位置**：共用按钮组 `render_unified_buttons`（`btn-standardize-selected`「统一为标准大小」+ `btn-toggle-lock`「锁定选中 / 解锁选中」，**全应用只在右侧这一处实例**，作用于 `selected_chars`）+「大小 / 高低 / 左右位置」3 个滑块——恰好选 1 字用 `s_scale/s_offx/s_offy`（实时预览、松手落盘），0 个或 ≥2 个用 `b_scale/b_offx/b_offy`（松手按倍率/增量应用到全部未锁定选中字后复位，无可改非锁定字时 `Slider::disabled` 置灰但控制条照常显示）。多选（≥2）与 0 选中时**不显示单字画布、候选行与长段说明文字**（只保留短标题与一行提示），单字专属按钮（删除杂笔/恢复默认/拍照重写）只在选 1 字时出现；严禁再引入 `multi_select` 开关、`btn-toggle-batch-tune` 折叠隐藏滑块或把统一按钮散回顶部。网格列数只按窗口宽度计算，选中状态变化不引起字格重排。选某批次的推荐路径：左上方点批次筛选 → `btn-select-all`（都在左上选择区）→ 右侧调整栏 `btn-standardize-selected`。批量滑块同步回写走 `sync_selected_slider_ui`（只同步滑块值、绝不清空 `selected_chars`）。
- **字符搜索、空白取消与锁定保护（「看字导出」）**：
  - **搜索**：搜索框 `search_input`（筛选行最右侧，placeholder「搜字：输入字或 U+XXXX」，非空时旁边显示「搜索中」与 `btn-clear-search`「清除」）是搜索文本的**唯一数据源**——严禁再存 `search_query` 镜像字段（`InputState::set_value` 可静默写入不发事件，订阅只负责 `cx.notify()`，`filtered_library(cx)` 直接读 `search_input` 值并以字符串进缓存 key）。搜索文本非空时**跨全字库搜索**（不受分类与批次筛选挡住），由 `logic::parse_search_chars` 解析（去重保序、忽略空白/逗号分隔、支持 `U+XXXX` 码点，非空时网格直接按该字序列出，含未写缺字；清空搜索自动恢复原分类/批次筛选）。搜索期间 `selected_chars` 保留，支持「搜一组→选/调/锁→再搜下一组」。
  - **点空白取消选择**：网格滚动面板 `div#library-grid-panel` 挂 `on_click` 在 `selected_chars` 非空时调 `clear_selection`（清选择但不清搜索/批次筛选）；每张字格的 `on_click` 必须先调 `app.stop_propagation()`（`App::stop_propagation` 设 `propagate_event=false`，Bubble 阶段拦截冒泡）再切换勾选，防止点字格被外层立刻清掉。测试用真实 `MouseDownEvent/MouseUpEvent` 验证点卡累加、点两卡间隙与右侧空白清空。
  - **锁定硬保护**：`GlyphEntry.locked`（`#[serde(default)]`）持久化在 `glyphs.json`；`GlyphAdjustUpdate.locked: Option<bool>` 控制锁/解锁，专用批量入口 `Project::set_locked_batch`。`update_adjustments_batch` 返回 `(changed, skipped_locked)`，对**已 `locked` 且本次未显式 `locked == Some(false)` 解锁**的条目整项跳过（单字 `update_adjustment` 也走它返回 `false`）——从模型层保证统一/批量调整绝不影响锁定字。UI 规则：唯一锁按钮在右侧调整栏共用按钮组 `render_unified_buttons` 里（`btn-toggle-lock`，选中全锁显示「解锁选中」，否则「锁定选中」）；「全选当前」跳过锁定字；手动单击锁定字可勾选（方便查看/解锁），但所有批量方法预过滤锁定字并在状态提示「已跳过 N 个锁定字」，无可改非锁定字时主按钮禁用；锁定字格右上角浅松绿小「锁」角标；只选中 1 个锁定字时右侧滑块（`Slider::disabled`）与「恢复默认」禁用、滑块订阅与 `persist_live_adjust` 也跳过锁定字，显示先解锁提示。
- **校样面板交互**：入口在「收手迹」页（按钮/拖图/粘贴照片）与检查器「拍照重写这个字」（预填当前字）。左列字符输入（1 字符）+ 原图小图 + 选图/粘贴按钮；右列基线稿纸 + 三滑块（大小/高低/左右位置，无字间距） + 恢复推荐位置；底部范字「山、河」同基线对比横条；非单字符在面板内红字报错不关面板。HEIC 明确报错并指引截图粘贴。
- **单字「删除杂笔」（检查器 `btn-toggle-stroke-edit` 入口）**：用于清除扫描带进来的孤立墨点/杂画——不按面积自动删（会误删汉字真点），改为人工点选。纯几何拆块在 `core-vector/src/groups.rs`：按包含深度奇偶把闭合轮廓分成「偶数深度主外轮廓 + 它的直接奇数深度内孔」为一块（`stroke_groups` / `hit_stroke_group`（带容差、同距取面积小块）/ `remove_stroke_groups`），所有块构成全部轮廓的划分；删块连带内孔一起删，绝不把字腔填死。`StudioApp.stroke_edit: Option<StrokeEditSession>`（会话含 `ch/selected/undo`，切字/切候选/重置/关检查器自动退出）：模式下检查器下方换成 `btn-delete-strokes`/`btn-undo-stroke-delete`/`btn-exit-stroke-edit` 控件（原滑块暂时隐藏避免面板超高），画布点击用 `render_img::canvas_px_to_base_point`（渲染显示矩阵 × `adjustment_matrix(base_bez, …)` 的逆）把画布局部像素换回基准 SVG 坐标命中（`on_prepaint` 记录 `inspector_stroke_canvas_bounds`，点击冒泡到 `div#inspector-stroke-canvas` 的 `on_click`），`render_stroke_edit_paper` 把选中块以朱砂 `#B4382C` 叠加标红。删除只改**当前选用候选**的 SVG 文件（`atomic_write` 自动留 `.svg.bak`），**不改 entry 的 scale/offset/advance 与其它候选**，并同步刷新 `bez_cache`/该键 `thumb_cache` 与 `glyphs_rev`；**拦截把整字删空**（空 `d` 的 SVG 读不回且会变成空字形）；会话内 `btn-undo-stroke-delete` 可一步撤销上次删除（撤销用后即清空）。
- **动效规范**：仅用 GPUI 原生 `.with_animation(id, Animation::new(...).with_easing(...), ...)`（默认 `oneshot` 自动尊重系统 `reduce_motion`）。只限三处：① 落墨显影（280ms 笔迹墨层透明度 0.08→1.0，纸与线不动、位置第 0 帧即在基线上）；② 铺纸入场（覆盖层打开 200–220ms 淡入，**关闭立即消失**）；③ 定位回执（新字格松绿细框 900ms 渐隐，`just_added_char` 切换选中即清）。禁四步切换过渡、禁循环动画、禁每帧重光栅化/解析 SVG 做动画、禁把落盘放动画回调。
- **图标规范**：源文件 `assets/icon.svg`（松绿底 + 微斜纸 + 浅青线 + 手写前倾 `ɑ`，此处浅青为图标装饰色，与纸面浅灰虚线参考线无关；内孔与外轮廓**反向绕行**保证非零环绕镂空）。改后跑 `cargo run -p core-vector --example export_icon -- assets/icon.svg assets` 同步重生成 `icon.png`、`icon.ico` 一并提交，并目检小尺寸。

## 8. 验证红线

- **合成往返测试（必须通过）**：生成字帖 PDF → 光栅化 → canonical 框内画模拟手迹（按基线）→ 施加 2°–5° 旋转、95%/102% 缩放、轻透视、阴影梯度、椒盐噪声 → 封装图像 PDF（Flate/JPEG/CCITT/JBIG2）→ `core-vision` → `core-vector` → `core-font` → TTF。断言：
  1. `cmap` 码点映射与 `page_id` 精确；
  2. GID 0 `.notdef` 非空、其余非空格字形非空；
  3. `o`/`口`/`日` 字腔中心不被填充；
  4. `.` 远小于 `中`、`g`/`y` 下伸基线下、汉字正立；
  5. 全角 `，` 与半角 `,` 映射不同 GID；多 PDF 合并、重复导入幂等、默认保留候选、补字不改历史条目。
- **测试命令**：核心 `cargo test -p core-model -p core-template -p core-vision -p core-vector -p core-font`；GUI 改动跑 `cargo test -p app-gui`（`gpui_kit::test` 无头交互）+ 真机窗口截图审查（可用 `agent-desktop`）。

## 9. 已验证踩坑与工程纪律（后续必须遵守）

### GPUI 与测试
- 主题改色用 `Theme::update(cx, |t| ...)`，禁只改 `Theme::global_mut`（`colors` 与 `tokens` 两份缓存不同步）。
- 测试文件**严禁 `use gpui_kit::*;`**（`#[gpui_kit::test]` 展开含裸 `#[test]`，通配导入 `test` 宏会无限递归展开致 rustc 栈溢出）；一律显式导入不带 `test` 的类型。
- 测试点击用 `cx.update_window(any_handle, |_, window, app| ...)`（第三参即 `&mut App`，不要再包 `WindowHandle::update` 导致重入借用 panic）。
- `window.click(id, cx)` 只能点已注册元素：`Button` 自动注册，`div().id(...)` 不进测试索引——需自动点击的入口优先用 `Button`（字体列表行即因此用 `Button` 自定义子视图实现左对齐）。
- 后台任务走 `cx.background_executor().spawn` + 前台 `cx.spawn` await（禁自起 `std::thread::spawn` + oneshot 桥，无头测试会跨线程 panic）。`spawn_bg` 回调无 `&mut Window`，建 `InputState`/`SliderState` 放 `pending_*` 字段由 `render` 开头消费。
- 无头测试 `wait_for` 里用 `|w, app| { w.render_frame(app); ... }` 推进渲染，谓词内勿再借用外部 `cx`；测试点「新建」前必须设 `save_dir` 到临时目录（严禁写真实 HOME）。
- 强引用 `Entity::update` / `AsyncApp::update` 返回闭包结果（不返回 `Result`，勿乱接 `.ok()`）。`with_animation` 的 id 即状态键（同 id 不重启，换图重播把 sha 前几位拼进 id）。
- 覆盖层/模态框最外层背板加 `.occlude()` 防点击穿透；网格缩略图只在 `uniform_list` 可见行闭包内经 `weak.update` 按需生成（不在外层循环全量生成）；缓存用 `LruMap` 满容量只淘汰最久未用项，不整表 clear。
- `RgbaImage` 合成必须更新 alpha（预乘 BGRA 转换前提）；打字条 em 映射乘像素缩放系数。网格缩略图 LRU ≤1500、检查器/打字条按参数缓存，不每帧重画。手机照片先缩到最长边 1200 再二值化矢量化。

### 打包脚本与产物格式（本地与 CI 共用脚本，不交叉打包）
- **产物约定**：Linux 仅 `.deb` + `.rpm`（**无 `.tar.gz`**）；macOS 仅 Apple Silicon `.dmg`（含 `.app` + `Applications` 链接，**不打 Intel**）；Windows 仅 NSIS `-setup.exe`（**无 `.zip`**）。GitHub Release 附件直接是这四个原始包。
- **Linux（`scripts/package_linux.sh`）**：`ubuntu-22.04` 构建（glibc 2.35，兼容 Debian 12/13 与新版 Ubuntu，GitHub 无官方 `debian-13` runner）+ `REQUIRE_RPM=1`。RPM `License: MIT`、`%files` 里 doc 写整个目录 `/usr/share/doc/$NAME`（写死单文件会因新增 `Apache-2.0.txt` 报 unpackaged file 失败）。无打包工具环境直接非零退出不产空目录。
- **macOS（`scripts/package_macos.sh`）**：用系统 `sips`/`iconutil` 从 `assets/icon.png` 生成 `AppIcon.icns` 并写 `CFBundleIconFile`，ad-hoc 签名后 `hdiutil` 出包。本地无第三方依赖。
- **Windows（`package_windows.ps1` + `installer_windows.nsi`）**：
  - 默认管理员 UAC（`RequestExecutionLevel admin`）装无空格目录 `$PROGRAMFILES64\HandwritingFontStudio`，卸载项写 `HKLM`、快捷方式用 `SetShellVarContext all`（安装与卸载段都写），卸载不动项目数据。`SetRegView 64` **只能写在 `Section`/`Function` 内**（全局报错），卸载注册表视图保持 64。
  - `.nsi` 与 `.ps1` 均存 **UTF-8 with BOM**（`Unicode true`），`.ps1` 用 LF 换行防 PowerShell 5.1 乱码。`File /oname=` 必须带等号；`param` 显式声明 `$BinPath`（漏声明 CI 参数会落入 `$args` 被忽略），并通过 `/DBIN_FILE=<绝对路径>` 传二进制路径，**禁止在 `.nsi` 写死 `target\release`**。
  - NSIS 来源：仓库内置官方原样 `third_party/nsis-3.10.zip`（2.2MB，SHA256 `fcdce322...ad110`，说明见 `third_party/README.md`），CI 解压前强制校验 SHA256 并把根目录 `makensis.exe` 目录加进 `GITHUB_PATH`（不用 choco 也不联网下载 SourceForge——镜像返回不一致）。

### CI、缓存与发版配置
- **版本号单一真源**：根 `Cargo.toml` `[workspace.package] version` 是唯一版本源。界面用 `env!("CARGO_PKG_VERSION")`，打包脚本版本参数默认 `auto`（非法输入也回退读 `Cargo.toml`，不写死 `0.1.0`）；`release.yml` 校验 `tag == v<workspace.version>` 不一致即拒发，打包统一传 `$CARGO_VER`。
- **`release.yml` 结构（全云端构建）**：`test`（独立机 debug `cargo test`）与 `build`（独立机直接 `cargo build --release` + 打包）**并行 job**，`publish` `needs: [test, build]` 且仅 `refs/tags/` 执行（手动 `workflow_dispatch` 只出测试产物绝不发 Release）。**禁止把 test 和 build 塞同一 job 串行**（dev-deps 使 feature 指纹不同，build 会重编一遍依赖多花十几分钟）。
- **`publish` 写法**：必须含 `actions/checkout@v4` 且 `gh release` 带 `--repo`（无 `.git` 目录会报 `fatal: not a git repository`）；`create`（先 `view` 判断）与 `upload --clobber` 分开写，不用 `create || upload` 掩盖真错误。顶层权限 `contents: read`，仅 `publish` job 授 `contents: write`。非 Linux `upload-artifact` 路径带 `dist/` 前缀（`dist/${{ matrix.pkg_name }}`）。**不给 `release.yml` 加 cancel-in-progress 并发取消**。
- **Runner 标签与缓存规则（2026 年底实测）**：Apple Silicon 用 `macos-latest`（`macos-14` 已退役秒取消；`macos-15` 池常拥堵；`macos-15-intel` 是 x64）。macOS 镜像余盘紧，`build` 在**编译前**执行「清模拟器运行时与未选中旧 Xcode + `df -h`」防 `hdiutil` 报 `No space left on device`。macOS arm64 池容量不足会排队 15 分钟被自动取消（注解 `capacity constraints`），用 `rerun-failed-jobs` 只补跑失败腿（已通过平台产物在 attempt 后可能换 ID，下载以 `/actions/artifacts` 按名称/ID 直取并校验 HTTP 状态，勿把 curl 超时当空列表）。
- **`rust-cache` 规则**：锁定完整 commit SHA `d1527c8f67ef9af357290475d4af4b0fab8f12e0`（`v2` 标签对应提交，防标签篡改），默认只缓存第三方依赖不缓存业务代码。GitHub cache **7 天未访问强制过期属平台规则不可关闭**，流水线不依赖缓存提速（并行结构保证过期冷编译约 10 分钟），缓存只作 7 天内补跑加速。
