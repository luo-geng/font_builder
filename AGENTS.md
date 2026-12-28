# AGENTS.md — 手写字体工坊（纯 Rust 核心 + GPUI Kit）

> 本文件只记**看代码看不出来的拍板决策、第一性原理红线与踩坑纪律**。常量数值、算法公式、UI 控件 ID 与布局细节以对应源码和其中的中文注释为准；改代码若动了下列规则，同步本文件并更新核心代码的中文注释（注释必须讲「为什么 / 约束」，让读代码的人不依赖本文档也能看懂细节）。

## 1. 已拍板决策与许可红线（不得擅自回退）

- **定位**：100% 本地离线、跨 Windows / Linux / macOS，把纸上手写字做成可安装打字的 `.ttf`。代码面向不懂 Rust 的用户：直白、小模块、注释讲原因。
- **字表分级与轻量起步**：字库按内置分级字池分批加、分批印（不设多档新建选择）。界面新建与印字帖字框默认留空由用户挑字（快捷加字跳过已写）；`starter_chars`（62 英文数字 + 一级前 300 = 362 字）仅为测试/示例与旧约定保留的纯函数常量，不作界面预填。内置字池在 `core-template/src/charset.rs`（`include_str!` 内嵌 `assets/charset/*.txt`，开发期由 `scripts/build_charsets.py` 生成并经霞鹜 cmap 过滤，字频/OpenCC 数据 Apache-2.0 见 `LICENSES/ThirdParty-Notices.md`）。
- **简繁共存一个工程，运行时不做简繁转换**：简体、繁体按各自 Unicode 码点独立建条目与 cmap（「国」「國」互不覆盖），简繁同形字写一次两边通用；不拆工程、不内嵌简繁转换器。
- **绝不 OCR**：绝不靠像素猜用户写了什么字；字符只来自字帖格子映射表（二维码/角标定位）或用户明确输入。
- **GUI 栈**：只用 `gpui-kit = "=1.1.0"`（上游 `gpui =0.3.0`），不混开 `gpui-fast`/`gpui-pre`；UI 同进程直调 `core-*`，禁 IPC/JSON 桥。升级 gpui-kit 须单独立项跑全量测试。
- **许可红线**：代码 MIT；GPUI/GPUI Kit Apache-2.0（随包带 `LICENSES/`）。默认提示字体霞鹜文楷（仅 `include_bytes!` 内嵌，SIL OFL 1.1）**只读轮廓画矢量图形印 PDF，不嵌字体文件、不分发修改/子集字体**；严禁打包苹方等非自由字体进仓库/安装包（运行时读本机字体画提示字允许，不进安装包不离开本机）。`fontdb` 枚举时排除 `.` 开头内部字体与 LastResort。PDF 页脚只用内置 Helvetica（无中文字形），中文说明用提示字轮廓、缺字回退霞鹜。
- **分支与发版纪律**：远程默认分支为 `dev`（当前仓库无远程 `main`）。PR 只合 `dev`；推 `dev` 不触发 CI（`ci.yml` 仅在目标 `dev` 的 PR、`main` push 或手动 `workflow_dispatch` 跑）。**打 tag 发版由用户本人决定并执行**，AI 不得擅自打 tag 发布（用户当次明确指令代发该次版本除外，如「发版」指令）；代发时须先跑通本地全量测试、同步 `Cargo.toml` 与 `Cargo.lock` 版本、提交推 `dev` 再打带 `v` 前缀同名 tag 推送。

## 2. 技术栈与依赖红线

- Rust `stable`（最低 1.100，`rust-toolchain.toml` 指定 `stable`；GPUI 宏用 `str::trim_prefix`），edition 2024；CI 先更新 stable。
- **`core-*` 纯 CPU、纯 Rust**：禁 `gpui`、OpenCV、GPU API；图像用 `image`/`imageproc`，并行用 `rayon`。
- **PDF 光栅化**：运行时只用 `hayro`（Flate/JPEG/CCITT/JBIG2）。`pdftoppm` 仅开发对照测试，**绝不作运行时依赖**，不引 PDFium。
- **模板 PDF**：`printpdf` 0.14（关默认 html/text_layout）+ `qrcode` 矢量矩阵。提示字用 `ttf-parser` 读轮廓画 `DrawPolygon`（NonZero，支持三次曲线；桥接在 `prompt_font.rs` `outline_glyph_bez`），缺字回退霞鹜，字体文件不可读整批回退并提示；保存参数 `subset_fonts=false, image_optimization=None`。**绝不嵌外部字体子集**（Poppler/MuPDF 实测不兼容）。切虚线用独立短 `DrawLine` 不依赖 PDF dash 状态（见 `pdf.rs` 注释）。
- **矢量化**：`visioncortex = "=0.9.3"` 的 `to_clusters(false)` + `to_compound_path`；角度参数是弧度**必须 `.to_radians()`**。禁用 vtracer 1.1。`ink_mask` 约定 `255=墨, 0=白`。
- **字体编译**：`kurbo` 转二次 + `write-fonts` 手工组表，`ttf-parser` 回读校验，**禁用 `svg2ttf`**。Python Pillow/fontTools 仅限开发核查。

## 3. 几何、坐标与微调的第一性原理

1. **禁逐字按墨迹紧框拉伸**：扫描切格为固定 `cell_inner -> em_box` 等比仿射，内缩比例 `INNER_INSET_FRAC`（避开黑框线与晕染），保留写大写小与字母下伸的真实比例。`unitsPerEm=1000`，基线 `y=0` 对应框内 76% 的 `GUIDE_BASELINE` 虚线，格底在下伸负值区（不是基线）。安全几何（定位块距纸边 ≥12mm 不与框线粘连、提示条净高、框间净距、QR 边长与静区）由 `core-template` 单测强制约束，常量以 `preset.rs` 为准。
2. **坐标系别二次翻转**：存盘 SVG 坐标 Y 向下（基线 `data-baseline-y` 默认 850，`svg_io.rs`），**`svg_to_bez` 已用 `baseline - y` 翻成 em Y 向上（基线 y=0）**，后续矢量映射/落位/预览/`compile.rs` 全在 em Y 向上坐标里，`SimpleGlyph::from_bezpath` 直接写入不再翻转。
3. **浅灰分层虚线 + R 通道掉色（完整推导见 `preset.rs`、`binarize.rs` 注释）**：
   - 76% 落笔基线 `#CCCCCC` 稍连贯，50% 中线/竖线 `#DCDCDC` 更浅更疏，中性浅灰 `R=G=B`。定位靠四角黑块、识别靠页脚 QR、切格靠固定几何，均不读这三条线。
   - **为何禁旧浅青或深线**：浅青按黑白驱动亮度公式只有约 6.8% 黑度会断线（或被二值化成黑线）；中性灰在任何黑白灰度公式下结果都是 R 值（约 20%/14% 黑度），彩色扫描 R 值远高于判墨阈值（`R < bg_R×0.72` 封顶 185）稳定判白消失。线宽 ≥ `GUIDE_WIDTH_MM`（0.28mm）防半色调断线；`despeckle` 只清孤立小点救不了实线。**严禁改低 R 深色（R≤170 左右）或纯青 `#00FFFF`**；定位与 QR 用亮度灰度图。
   - **用户边界（README 与界面提示必写）**：黑白打印用普通灰度、禁「纯黑白文本/线条增强/1-bit」；扫描彩色或灰度 300–600 DPI、禁 1-bit；禁红/橙/粉笔（高 R 被当纸滤掉）。测试 `core-vision/tests/mono_print_guides.rs`。
4. **微调三参数绕墨迹中心解耦（公式与迁移推导见 `core-font/src/convert.rs`）**：`adjustment_matrix` 使 `scale` 只绕基准墨迹中心缩放、`ox/oy` 为与缩放无关的中心平移量，`(1,0,0)` 等于纸面原映射。因此**拖「大小」只改 `scale` 绝不改写 `offset_x/offset_y`**（禁恢复已删的 `compensate_scale_offsets` 或锚点机制），批量大小只乘 `scale` 不改偏移。`adjustment_matrix` 是预览/编译/Kerning/画布命中的唯一公式，范围常量统一用 `core-model` 的 `ADJUST_*`；界面滑块量程另收（大小 5%–500%）。老工程 `adjust_center_model=false` 在 `open_project_at` 经 `migrate_center_adjust_model` 一次性等价换算（幂等标记 `true`）。
   - 拍照校样只有 3 个滑块（大小/高低/左右位置，**无字间距滑块**）直接作用于 `placed`；提交已有 entry 用 `bake_into_base` 逆折算抵消共享微调。检查器同样不提供改 `advance_width` 的滑块。
   - 方格预览 `render_hand_glyph_inner` 把 `adv/2` 放画布中心让半角居中；TTF 与 `render_typing_strip` 按 origin 0 排版。
5. **字宽与落位分工**：全角 `advance_width` 1000 居中、半角墨迹宽加边距（`is_cjk_or_fullwidth` / `natural_advance_for_ink`）；全角 `，` 与半角 `,` 独立建条目绝不混同。`advance_width/offset_x/offset_y/scale` 是**字符级共享参数**，切 `active_id` 保留，微调只改参数不改 SVG。`photo_initial_layout`（照片紧框丢失尺度，按字符类别落位）与 `standard_glyph_layout`（按霞鹜参考比例拉齐标准大小）职责不同，共用 `place_uniform_outline` 等比落位（`vector.rs` 详注），绝不横向拉伸。`reset_adjust_for` 先把最终轮廓烘焙回选用候选 SVG 再清零微调并恢复自然字宽（保持视觉不变）。

## 4. 零 OCR 映射、持久化并发与 Kerning

- **不可变映射与幂等**：QR 编码 `HF1|<proj8>|<page_id>`，导入先比 `proj8`（不符拦截）再查 `template_map.json`（查不到明确报错不猜）。`template_map.json` 已有 `page_id` 永不改删；预设几何只存代码常量不维护 `presets.json`。界面可选纸样只给硬笔格 `PEN_A4` 与毛笔格 `BRUSH_A4`（`page_print.rs` 只遍历这两种，补字统一用硬笔格）；**`PATCH_A4` 与 `get_preset("patch_a4")` 必须保留在 `all_presets()` 中**，因为 `core-vision/src/import.rs` 按 `template_map` 的 `preset_id` 查 `get_preset` 切格，删掉会导致已印的补字格纸报「未知的字帖预设」收不进来。候选记 `source_pdf_sha256`/`page_id`，同源重复导入跳过；默认 **Keep as Candidate**（可选 Overwrite / Skip）。拍照补字收进后 `set_active_candidate` 立即显示新写法且保留旧候选。
- **锁与原子写（`project.rs`/`storage.rs`）**：JSON 统一 `.tmp`（带原子序号）→ `.bak` → `rename`。`glyphs.json` 所有读-改-写必须在 `GLYPHS_WRITE_LOCK` 内串行；批量调整走 `update_adjustments_batch` 单锁一次落盘（`update_adjustment` 委托它，禁循环单字写盘）；`template_map` 用独立的 `TEMPLATE_MAP_WRITE_LOCK`，两锁互不嵌套。同一次 `merge_glyphs` 共享同一 `imported_at` 防跨秒碎批次。
- **扫描性能与方向**：放反/侧放依次旋转，只在页脚邻域解出合法 QR 才认定正立（`import.rs`）。最多 4 线程 rayon 逐页光栅化按值分析、用完即释放；KeepAsCandidate/Skip 矢量化前按单调规则预筛判重格，Overwrite 非单调不预筛。
- **项目目录**：`project.json`（可选字段均 `#[serde(default)]`）、`glyphs.json`、`kerning.json`、`templates/template_map.json`、`glyphs/U+XXXX/<cand_id>.svg`（字段见 `types.rs`）。默认保存父目录 `logic::default_projects_root()`（系统文档目录下「手写字体工坊」），**绝不落系统临时目录**；`StudioApp.save_dir` 是唯一字段。
- **Kerning**：
  - 独立存 `kerning.json`（不塞进 `glyphs.json`），key `"U+XXXX U+XXXX"` 单空格分隔；`auto`/`manual` 两层，`manual` 覆盖 `auto`（含 0），重算只刷 `auto`；`enabled=false` 不生效。无文件返回 `Ok(空表)` 不主动写；主备皆坏返回 `Err` 防覆盖。界面修改先 `save_kerning` 成功再改内存并递增 `kerning_rev`；预览/导出统一用 `active_char_pairs()`。
  - **导出用 OpenType `GPOS`（`kern` feature + PairPos format 1）而非老式 `kern` 表**（Mac CoreText 只认 GPOS）：调整放左字 `x_advance`，不改 `hmtx` 字宽，无有效非零对不写表（结构约束见 `gpos.rs` 注释；用 HarfBuzz `hb-shape` 对比开关 kern 验证）。自动估算 `core-font/src/kerning.rs`（`auto_kern_pairs`）只算已收集字符相关对，打字预览与 TTF 同步生效。
- **TTF 关键约束（`compile.rs`）**：GID 0 `.notdef` 矩形框非空；`cmap` 4+12、`fsType=0`、`name` 同时含 `(3,1)` 与 `(1,0)`、`hhea` 与 `OS/2` 上下伸一致防 Windows 裁切；非零环绕且外轮廓与内孔反向保证 `o`/`口`/`日` 字腔空心（点内测试断言）。

## 5. Crate 分工

- `core-model`：schema、原子 IO、写锁与 `glyphs.json` 合并/微调、字宽/全角规则、`kerning.json`、`recent.rs`（最近列表 + `remove_project_folder` 护栏）。无重依赖（不引 `dirs`）。
- `core-template`：预设几何、字表、页 ID/QR、提示字轮廓读取、PDF 生成。GUI 示意图 `app-gui/src/schematic.rs` 与 PDF 共用 `Preset::prompt_glyph_affine`。
- `core-vision`：`hayro` 光栅化、角标单应纠偏与方向自校正、QR、R 通道二值化、切格。
- `core-vector`：轮廓追踪与固定/中性映射、落位、SVG 读写、`groups.rs` 笔画块拆分。
- `core-font`：TTF/GPOS 组装、自动 Kerning、微调矩阵与迁移/标准化、并行收集 `GlyphInput`。
- `app-gui`：`gpui-kit` 桌面端，按页面/弹层拆小模块（`page_*.rs`、`project_manager.rs`、`photo_sheet.rs`、`prompt_font_ui.rs`、`kerning_ui.rs`、`stroke_edit.rs`），纯逻辑在 `logic.rs`，共享状态在 `studio.rs`，按钮助手在 `ui_parts.rs`，缓存在 `lru.rs`。

## 6. UI 视觉规范与交互铁律（写 UI 前重读）

- **意象与色板**：硬笔练习簿与文具桌面，用户笔迹为主角。禁奶油米色+赤陶橙、金融后台风、SaaS 卡片墙、全大写眉标、`01/02` 装饰编号、装饰性 `→` 箭头。色板见 `theme.rs`（`paper #F4F6F3`、`sheet #FFFFFF`、`rule #D9E1DC`、`pine #1F4D3A`、`ink #1E2A32`、`muted #66736E`、`SOFT_PINE_BG #E7F0EB`；`#B4382C` 朱砂仅错误/删除警示/缺字点缀；`#9AD6D8` 浅青只用于屏幕校样参考线）。圆角面板 6/控件 4/字格 3，辅助文字 ≥12px；窗口默认 `1200×780`（最小 `1060×680`）。
- **组件与滚动条踩坑**：
  - `Button` 放纵向 `flex_col` 会被 stretch 成全宽灰条：自然宽按钮放横向 flex 行（或 `.items_start()`）并加 `.flex_none()`。给 `Button` 塞多行子视图会被单行内容区裁切：多行改用单行 `toggle_btn` 或单行横向 `div`（参考 `prompt_font_ui.rs` 行）。
  - 左栏导航只有三步（`Step::{Print, Import, Library}`：印字帖、收手迹、看字导出），用 `nav_step_btn` 书签样式（**固定 36px 等高**，禁在选中项下插行撑高其他导航）。
  - 全局 `scrollbar_mode = Always`（`theme.rs`）。裸 `overflow_y_scroll()` / `uniform_list` 不画滚动条：必须持久 `ScrollHandle` 同时 `.track_scroll` 和 `.vertical_scrollbar`（`uniform_list` 的 `track_scroll` 在 `UniformList` 上、`vertical_scrollbar` 在外层 `div` 上）并配右侧 `.pr(px(12.))`。内容不溢出时自动隐藏。回归 `tests/scrollbars.rs`。
- **文案与署名**：滑块叫「大小 / 高低 / 左右位置」，候选叫「第 1 次 / 第 2 次」；按钮与反馈复用同一动词（「生成字帖 PDF」→「字帖 PDF 已生成」，补字统一「收进字库」）；错误不道歉，直说原因和下一步。左栏底部固定为小贴士按钮 + 产品标识/简介 + 一行 `justify_between`（左「反馈：」+ GitHub/邮箱图标，右「作者：」+ 主页图标 + 骆庚，12px `INK`）。主页 `https://u-map.cn`、仓库 `https://github.com/luo-geng/font_builder`、邮箱 `rogan.luo@qq.com`；点邮箱复制后原地显示松绿「已复制邮箱…」1.6 秒还原（seq 防旧定时器覆盖），不常驻邮箱地址。
- **项目入口与多项目管理（2026-12 拍板，替代旧「三处新建入口」）**：
  - **新建项目唯一入口在顶栏右上角**（`btn-top-new-project`）弹 `render_new_project_modal`（`project_manager.rs`）：打开不改 `step`、不关当前项目，取消按钮（`btn-cancel-new-project`）任何情况都在且原地返回；创建失败原因显示在模态框内 `new_project_notice`（背板遮住全局状态条）；规范字表链接 `TGH_OFFICIAL_URL`（gov.cn 原文）用 `cx.open_url` 打开，不往 PDF 塞链接。「印字帖」快捷加字旁另有 `btn-open-tgh-print`。
  - **改当前项目名字放在顶栏左侧内联输入框（不设 `Step::Name`、不设 `page_name.rs`、不设 `nav-起名字`）**：`render_top_bar` 放「中文/英文」标签 + 固定宽 `rename_zh`/`rename_en` 输入框（包 `w(126)`/`w(134)` 的 `flex_none` 容器）+ `btn-save-project-names`「保存名称」（无变化/全空/未打开项目时禁用）。改名用独立输入缓冲 `rename_zh/rename_en`（禁与新建表单 `name_zh/name_en` 共用；打开/新建项目经 `pending_rename_sync` 在 render 写回）。回车保存靠 `PressEnter` 订阅置 `pending_name_save` 在 render 执行（订阅 flush 无 `Window`）。GPUI 普通 div 不可聚焦、点空白不会自动失焦：中英文输入组外包 `on_mouse_down_out` 显式 `window.blur`（点组外空白释放焦点），保存成功 `save_project_names` 里也 `window.blur`（失败不 blur 方便改完重试）。保存走 `Project::update_names`：原子写成功才换内存 `self.project`（并同步内存最近列表名字），重算 `ps_name` 但**绝不改 `project_id`**；写盘失败保持旧名并在下方状态条报错（顶栏下状态条可见）。宽度预算按最小 1060px 窗口内不溢出设计（顶栏不再放 `step.hint()`）。新建项目模态框取消回到原步骤（现在只有三步）。
  - **顶栏「打开项目」弹项目管理面板**：列出持久化最近列表（`logic::default_recent_store_path()` 存系统配置目录 `recent_projects.json`，与项目文件夹解耦）。先 `save_recent` 落盘成功再改内存（未 `ensure_recent_loaded` 读盘前禁止拿内存空表覆盖磁盘文件）。支持一次多选文件夹添加（`multiple: true`）与勾选批量处理。
    - **单窗口一次编辑一个项目**：点行在当前窗口打开；切换前必须先 `persist_live_adjust` 把旧项目未落盘微调写回旧项目（已在 `open_project_at` 开头做）再 `attach_project`。记入最近列表只走界面动作调 `record_recent_current`（底层 `create_project_at` 不写列表文件，防测试与内部调用污染）。
    - **「移除记录」只删列表不动磁盘**；**「删除文件夹…」**在面板内原地二次确认（列完整路径），用 `core_model::remove_project_folder` 删除（护栏：无 `project.json` 拒删、HOME/文档/工作目录等保护路径拒删、当前打开的项目跳过）。一次只开一个弹层，背板 `.occlude()`，模态内滚动条三件套齐全。
- **看字导出核心铁律（布局细节读 `page_library.rs`）**：
  - **无书写进度概念 vs 操作引导**：禁进度条、「书写进度」、字帖已排格数等汇总；`refresh_from_project` 只读 `glyphs.json` 不读 `template_map.json`。操作步骤引导固定在**左侧栏三步导航按钮下方**（`lib.rs` 调 `ui_parts::sidebar_steps(self.step.side_steps())`：细横线 +「这一步怎么做」+ 3 条 12px 一行短句 `Step::side_steps`），**不放在各页顶部占主内容高度**，也不在 `steps_col` 行间插行撑高导航（导航仍固定 36px 等高）；文案改动时保持每条短到在 216px 侧栏内不折行、不挤压底部小贴士与作者栏。只教点哪里，**绝不打勾、不显示完成状态或字数进度**。
  - **印字帖「要手写的字」默认留空且不加多余按钮（2026-12 拍板）**：`StudioApp::new` 初始 `chars_input` 为 `""`；界面新建（`create_project` 传 `Vec::new()`）、打开、清空后字框都为空，**绝不自动预填，空框下也不放一键填入按钮**（空态只放一行 `muted_text` 引导去打字或用下方快捷加字）。切换项目经 `pending_chars_clear` 在 render 清回空（避免甲项目剩下的字串到乙项目）；显式 `set_chars_text` 须清掉 `pending_chars_clear`。**快捷加字 `append_new_chars` 走 `pick_new_chars` 跳过字库已写字**（填入的字不含已写过的字，手动打字重写由用户决定）；框空时禁用 `btn-generate-pdf`。印字帖右侧底部不放大段打印提示（打印要点放左栏小贴士弹层或简短状态里，避免和步骤重复）。
  - 看字导出「打字试试」右侧按钮 `btn-make-patch` 是 **「一键加入印字帖」**（`add_missing_to_print_input`）：把句子缺字（`compute_missing`）与现有 `chars_input` 经 `dedupe_writable` 合并去重后写回输入框并跳 `Step::Print`（未打开项目也可用），**不直接生成 PDF**。左列固定工具条保持 `flex_none`、字格弹性 `flex_1` 防小窗口挤压。
  - **网格全集规则**：`logic::library_pool_chars`（每码点一次，含未写「缺」字浅灰参照），筛选 `Filter` 中「繁体」只列 `TRAD_ONLY_SET` 繁体专属字（简繁同形不重复进繁体）。列表缓存按 rev/筛选/批次/搜索失效，缩略图只在 `uniform_list` 可见行按需生成走 LRU。
  - **选择只有一份 `selected_chars: BTreeSet<char>`**，禁「多选模式」开关或独立单选字段（`single_selected_char()` 恰好 1 个时推导）；缺字永不进选择集。顶部 `render_selection_bar` 只管选择（`btn-select-all` 跳过锁定字、清空、计数）；右侧固定 292px `render_side_panel` 在 0/1/N 选中都保留同一组恒定控件（唯一的 `btn-standardize-selected` 与 `btn-toggle-lock` + 三滑块 `s_*`/`b_*`），0/N 时不显示单字画布与候选行，字格位置不重排。多选批量回写走 `sync_selected_slider_ui`（只同步滑块绝不清选择）。
  - **搜索唯一数据源是 `search_input`**（禁存 `search_query` 镜像字段，直接读 InputState 值进缓存 key）：非空跨全库解析 `logic::parse_search_chars`（含缺字、不受分类/批次挡），保留 `selected_chars` 支持分批搜索处理，清空恢复原筛选。
  - **点空白取消选择**：网格面板 `on_click` 调 `clear_selection`，字格 `on_click` 先 `app.stop_propagation()` 再切换勾选。
  - **锁定硬保护**：模型层 `update_adjustments_batch` 对已锁且未显式解锁条目整项跳过并返回 `skipped_locked`；UI 批量预过滤锁定字并提示跳过数、锁按钮只在右侧一处（全锁显示「解锁选中」）、只选 1 个锁定字时滑块与恢复默认禁用。
- **校样与删除杂笔**：拍照校样 3 滑块 + 恢复推荐 +「山、河」范字对比（入口在「收手迹」与检查器「拍照重写」），非单字符面板内报错，HEIC 指引截图粘贴（照片先缩最长边 1200 再二值化）。「删除杂笔」人工点选（`groups.rs` 外轮廓+直接内孔分组，删块连带内孔不填死字腔），**不按面积自动删、拦截删空、只改当前选用候选 SVG 不动共享微调**，会话内可撤销一步，切字/候选/关检查器自动退出，画布坐标反算用 `render_img::canvas_px_to_base_point`。
- **动效与退出**：只用 GPUI 原生 `.with_animation(..., Animation::new(...).with_easing(...))`（`oneshot` 尊重 reduce_motion），只限三处：① 落墨显影（墨层透明度过渡、纸线不动、第 0 帧在基线上）；② 覆盖层打开淡入（关闭立即消失）；③ 新字格松绿细框回执渐隐（`just_added_char` 切换即清）。禁步骤过渡/循环动画/每帧重解析做动画/动画回调里落盘。退出走 `setup_quit_behavior`（`main.rs` 调并 `activate_window()`）+ `on_window_closed`（`Subscription` `.detach()`，最后窗口关闭才 `cx.quit()`）+ `cmd-q`/`ctrl-q` 绑定 `QuitApp`，**不加菜单或界面退出按钮**。
- **图标**：改 `assets/icon.svg`（内孔与外轮廓反向绕行保证非零环绕镂空）后跑 `cargo run -p core-vector --example export_icon -- assets/icon.svg assets` 同步 `icon.png`/`icon.ico`。

## 7. 验证红线与工程踩坑

### 测试
- **合成往返测试必须通过**：生成 PDF → 光栅化 → 按基线画手迹 → 加旋转/缩放/轻透视/阴影/椒盐噪声 → 封装 Flate/JPEG/CCITT/JBIG2 图像 PDF → 识别切格 → 矢量化 → 编译 TTF，断言：① cmap 与 `page_id` 精确；② `.notdef` 与非空格字形非空；③ `o`/`口`/`日` 字腔空心；④ `.` 远小于 `中`、`g`/`y` 下伸、汉字正立；⑤ 全角 `，` 与半角 `,` 不同 GID、多 PDF 合并、重复幂等、默认留候选、补字不改历史。
- **命令**：核心 `cargo test -p core-model -p core-template -p core-vision -p core-vector -p core-font`；GUI 改动跑 `cargo test -p app-gui` 并用 `agent-desktop` 真机截图审查（含最小 1060×680 窗口弹层不超高、按钮不裁切）。

### GPUI 与测试踩坑（必须遵守）
- 主题改色用 `Theme::update(cx, ...)`（禁只改 `Theme::global_mut`，两份缓存会不同步）。
- 测试文件**严禁 `use gpui_kit::*;`**（`#[gpui_kit::test]` 展开含裸 `#[test]`，通配导入 `test` 宏无限递归致栈溢出），显式导入不带 `test` 的类型。
- 测试点击/改窗口用 `cx.update_window(any_handle, |_, window, app| ...)`（第三参即 `&mut App`，别再包 `WindowHandle::update` 致重入借用 panic）。`window.click(id, cx)` 只能点已注册的 `Button`（`div().id()` 不进索引；自定义行用 `Button` 实现）；断言按钮不存在用 `window.try_find(id).is_none()`。
- 后台任务走 `cx.background_executor().spawn` + 前台 `cx.spawn` await，禁自起 `std::thread::spawn` + oneshot（无头测试跨线程 panic）。`spawn_bg` 回调无 `&mut Window`，建输入框/滑块放 `pending_*` 在 `render` 开头消费。
- 无头 `wait_for` 里用 `|w, app| { w.render_frame(app); ... }` 推进，谓词内勿借外部 `cx`。
- **测试严禁写真实 HOME/用户目录**：所有无头测试必须把 `save_dir` **和 `recent_store_path`** 指到临时目录（`StudioApp::new` 默认 `recent_store_path` 是真实配置目录）。
- `Entity::update`/`AsyncApp::update` 直接返回闭包值（非 `Result`，勿乱接 `.ok()`）。模态背板 `.occlude()`；缓存用 `LruMap` 只淘汰最久未用项，不整表 clear；`RgbaImage` 合成同步更新 alpha；缩略图只在可见行生成。

### 打包与 CI（细节脚本头注释已写）
- **产物**：Linux 仅 `.deb` + `.rpm`（Ubuntu 22.04 构建兼容 glibc 2.35 以上，`REQUIRE_RPM=1` 无工具直接失败，RPM `%files` doc 写整个目录）；macOS 仅 arm64 `.dmg`；Windows 仅 NSIS `-setup.exe`。**无 zip、无 tar.gz**，Release 直接传原始包。
- **macOS Runner**：用 `macos-latest`（`macos-14` 已退役、`macos-15` 常堵）；编译前清模拟器与旧 Xcode 防 `hdiutil` 空间不足；arm64 容量超时取消只 rerun failed jobs；重下产物按名称/ID 直取并校验 HTTP 状态（attempt 后 ID 可能变）。
- **Windows**：管理员 UAC 装无空格目录 `HandwritingFontStudio`、HKLM 卸载项与 `SetShellVarContext all`、卸载不动项目数据。`.nsi`/`.ps1` 必须 **UTF-8 with BOM**（`.ps1` LF，编辑后用字节校验 `EF BB BF`）；NSIS 用仓库 `third_party/nsis-3.10.zip`（CI 强校验 SHA256）。
- **版本号与发版流水线**：根 `Cargo.toml` `[workspace.package] version` 是唯一版本源（界面 `env!("CARGO_PKG_VERSION")`、打包 `auto` 读它）；`release.yml` 校验 `tag == v<version>`。`test`（独立机 debug test）与 `build`（独立机 release + 打包）**并行 job**，严禁同 job 串行（dev-deps feature 不同会重编依赖）。`publish` `needs: [test, build]` 且仅 `refs/tags/` 执行（含 `checkout@v4`、`--repo`，`create` 先 `view` 判断与 `upload --clobber` 分开写，手动触发绝不发 Release）；顶层 `contents: read` 仅 `publish` 授 `write`；非 Linux 产物路径带 `dist/`；**不加 cancel-in-progress**。`rust-cache` 锁完整 commit SHA 只缓存第三方依赖（GitHub 缓存 7 天过期不可关，流水线靠并行结构不依赖缓存提速）。
