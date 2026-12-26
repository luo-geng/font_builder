# 里程碑与执行清单

## 阶段 0：地基与技术风险验证（Spike）
- [x] Cargo workspace 与 `gpui-kit = "=1.1.0"` 依赖拉通，`cargo check --workspace` 通过
- [x] `app-gui` 最小窗口（松绿纸感主题 + 一个测试按钮）与 `gpui_kit::test` 无头交互测试跑通，本机窗口冒烟不崩
- [x] `printpdf 0.14` + `subsetter` 内嵌霞鹜文楷中文 + `qrcode` 矢量 QR 生成 PDF，`hayro` 光栅化出 RGB 像素正确
- [x] `hayro` 对 Flate / JPEG / CCITT G4 / JBIG2 图像 PDF 支持矩阵实测（不足则向用户汇报，不私加 C++ 依赖）
- [x] `vtracer` 二值化模式确认 `口` 出内外双轮廓且参数可调

## 阶段 1：纯 Rust 核心闭环 + 合成往返测试
- [x] `core-model`：schema、原子写+备份、`template_map` 只追加、候选合并三策略与 SHA-256 幂等去重
- [x] `core-template`：三套预设几何（边距/净距/QR 静区单测断言）、内置字表、页 ID/QR 编码、PDF 导出
- [x] `core-vision`：`hayro` 光栅化、四角定位块检测、单应 warp、QR `rqrr` 解码与项目归属校验、R 通道去浅青线二值化、切格与单图导入
- [x] `core-vector`：`vtracer` 预设参数、固定 cell_inner→em_box 映射（不拉伸紧框）、SVG 输出
- [x] `core-font`：`kurbo` 转二次（含隐含中点）+ `write-fonts` 出 TTF（`.notdef`、cmap 4/12、中英 name、字宽规则、`fsType=0`）
- [x] 合成往返测试全绿（含 `o`/`口`/`日` 空心、`.`/`中` 比例、`g`/`y` 下伸、全/半角区分、多 PDF/幂等/冲突/Patch 断言）
- [x] Pillow(FreeType) 外部实渲染 PNG 人工核查

## 阶段 2：GPUI Kit 四步工作台（遵循 AGENTS.md 第 7 节 UI 规范）
- [x] 整体骨架：顶栏 + 左侧四步导航（状态圆点）+ 纸感主题 token 覆盖
- [x] ① 起名字（欢迎样张纸、中英文名、字量单选大卡）
- [x] ② 印字帖（左选字右纸样预览、快速加字、预设纸样单选、打印提醒、导出 PDF）
- [x] ③ 收手迹（拖放/选择多 PDF、后台线程进度、页状态与切片预览、冲突三选一、确认入库）
- [x] ④ 看字导出（虚拟网格缩略图 LRU、单字检查器滑块/候选切换/换图确认、打字试试实时预览与一键补字、导出 TTF）
- [x] `gpui_kit::test` 交互测试 + 真实窗口逐页截图用 frontend-design 自检

## 阶段 3：开源发布与三平台 CI
- [x] LICENSE、README（使用步骤、打印扫描指南、未签名放行说明）、关于页 OFL 声明
- [x] GitHub Actions：Linux/Windows/macOS 核心测试 + release 打包（NSIS setup.exe / app+icns+dmg / deb+rpm，Rust 用 stable）。已通过 `workflow_dispatch` 在 GitHub 三平台 runner 实测构建打包全绿（Run #51994842685，四份成品已下载回 Mac 验货；未打 tag、未发布 Release）。

## 增量体验完善（本次已落地）
- [x] Rust 改用 `stable` 稳定工具链（CI 同步更新）；清理机器私有 `.cargo/config.toml` 与 `/home/...` 文档残留
- [x] 新建项目起始页可自选保存位置（路径实时预览 + 更改位置按钮），修复测试污染真实 `~/手写字体工坊` 的问题
- [x] 字帖提示字支持系统默认中文字体与本机任意 `.ttf/.otf/.ttc` 字体（仅画矢量轮廓不嵌 PDF，逐字回退霞鹜文楷），示意图同步预览
- [x] 「写单个字 + 拍照」校样面板（字符+照片输入、零 OCR、滑块微调、范字对比、保留旧候选且显示新写法）与克制动效（落墨显影 / 铺纸入场 / 定位回执）
- [x] 重画手写风应用图标并接入 Linux/macOS icns/Windows ICO；界面左栏底部常驻软件简介、作者（骆庚）与仓库地址
- [x] 代码许可证改为 MIT（保留 GPUI Apache-2.0 声明与霞鹜文楷 OFL 文本）
