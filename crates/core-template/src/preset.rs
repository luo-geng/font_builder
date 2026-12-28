//! 预设几何与 canonical 坐标映射。
//! 坐标约定：模板排版几何统一用「距 A4 左上角毫米数 `(x_mm, y_top_mm)`」（人看着直观）；
//! 写入 PDF 时统一用 `A4_H_MM - y_top_mm` 转成 PDF 的左下原点坐标。

pub const A4_W_MM: f64 = 210.0;
pub const A4_H_MM: f64 = 297.0;

/// 单应纠偏后的标准画布像素尺寸：A4 @ 300 DPI。
/// 无论用户用 300 还是 600 DPI 扫描，都 warp 回这张标准画布，后续切格坐标完全固定。
pub const CANONICAL_W: u32 = 2480;
pub const CANONICAL_H: u32 = 3508;

/// 副参考线颜色 `#DCDCDC`（中性浅灰，R=G=B=220，供 50% 横/竖中线）：比基线更浅更疏，安静退后不抢笔迹。
/// R=220 远高于扫描判墨阈值（约 170），彩色/灰度扫描判白消失。
pub const GUIDE_RGB: (f32, f32, f32) = (220.0 / 255.0, 220.0 / 255.0, 220.0 / 255.0);
/// 落笔基线颜色 `#CCCCCC`（中性浅灰，R=G=B=204，供 76% 横基线）：黑度约 20%，比副线深一档，人眼一眼认出落笔基准。
/// 黑白打印驱动无论按亮度还是 min 通道转灰都得 204（不会出现浅青被冲淡成 237.5 只剩 6.8% 黑度断线的问题），
/// 扫描后 R 比值约 0.83–0.88 仍高于 0.72 阈值，稳定判白消失。
pub const GUIDE_BASELINE_RGB: (f32, f32, f32) = (204.0 / 255.0, 204.0 / 255.0, 204.0 / 255.0);
/// 参考线统一线宽（mm）：0.28mm 不低于激光打印机半色调网点间距（0.2–0.3mm），保证显影不断线。
pub const GUIDE_WIDTH_MM: f64 = 0.28;
/// 副参考线虚线参数（mm）：段短、间隔大，减少与手写笔画的视觉重叠。
pub const GUIDE_DASH_MM: f64 = 1.6;
pub const GUIDE_GAP_MM: f64 = 1.4;
/// 落笔基线虚线参数（mm）：段稍长、间隔稍小，方便连续对准字底落笔。
pub const GUIDE_BASELINE_DASH_MM: f64 = 2.4;
pub const GUIDE_BASELINE_GAP_MM: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MmRect {
    pub x: f64,
    pub y_top: f64,
    pub w: f64,
    pub h: f64,
}

impl MmRect {
    pub fn right(&self) -> f64 { self.x + self.w }
    pub fn bottom(&self) -> f64 { self.y_top + self.h }
    pub fn cx(&self) -> f64 { self.x + self.w / 2.0 }
    pub fn cy(&self) -> f64 { self.y_top + self.h / 2.0 }

    /// 两矩形最近边之间的欧氏净距（重叠/接触为 0）。
    pub fn clearance_mm(&self, other: &MmRect) -> f64 {
        let dx = (self.x.max(other.x) - self.right().min(other.right())).max(0.0);
        let dy = (self.y_top.max(other.y_top) - self.bottom().min(other.bottom())).max(0.0);
        (dx * dx + dy * dy).sqrt()
    }

}

#[derive(Debug, Clone, Copy)]
pub struct Preset {
    pub id: &'static str,
    pub code: &'static str,
    pub label_zh: &'static str,
    pub cols: u16,
    pub rows: u16,
    pub header_h_mm: f64,
    pub row_gap_mm: f64,
    pub col_gap_mm: f64,
    /// 提示字的字身 em 毫米高度（矢量轮廓绘制，不嵌字体）。
    pub prompt_em_mm: f64,
}

/// 固定全局页面布局常量（mm）。
/// 四角定位块边长与外缘距纸边距离：12mm 避开家用激光/喷墨打印机四周约 5–10mm 的物理不可打印区；
/// 且定位块与书写框黑线之间留净距，保证定位连通域不会被框线粘连、切格时不会被误认成手迹。
pub const MARKER_SIZE_MM: f64 = 8.0;
pub const MARKER_EDGE_INSET_MM: f64 = 12.0;
/// 书写网格活动区：与页眉定位块/页眉说明、页脚二维码之间都留净距（净距由模板单测断言）。
pub const GRID_X_MIN_MM: f64 = 22.0;
pub const GRID_X_MAX_MM: f64 = 188.0;
pub const GRID_Y_TOP_MM: f64 = 24.0;
pub const GRID_Y_BOTTOM_MM: f64 = 258.0;
/// 切格内缩比例（框边长 5.5%）：切格按纠偏后的固定几何内缩，不读虚线；内缩避开 0.35mm 黑外框与线宽晕染，防外框混进笔画。
pub const INNER_INSET_FRAC: f64 = 0.055;
pub const BOX_BORDER_MM: f64 = 0.35;

/// 落笔基线在方框高度方向的位置（距框顶 76%，不是框底）：基线下方预留 24% 给 g/y 等字母下伸与标点尾部，
/// 字体映射时基线精确对应 `y_em = 0`、格底对应负值下伸区，保留写大写小相对关系。
pub const BASELINE_FRAC_IN_BOX: f64 = 0.76;
/// 提示字共享基线在框顶上方的高度占提示条高度 `header_h_mm` 的比例（0.30 时硬笔为 1.8mm）。
pub const PROMPT_BASELINE_ABOVE_BOX_FRAC: f64 = 0.30;

/// 页眉书写帮助文字：画在四角定位块之间、首行提示字上方（全部用字体矢量轮廓画，不嵌字体）。
/// 位置几何经 `pdf.rs` 单测断言：距定位块净距 >3mm，距首行提示字净距 >2.5mm，不侵入格内与提示条。
pub const PAGE_TIP_EM_MM: f64 = 3.0;
pub const PAGE_TIP_LINE1_Y_MM: f64 = 14.6;
pub const PAGE_TIP_LINE2_Y_MM: f64 = 20.0;
pub const PAGE_TIP_LINE1: &str = "写法：字底对齐框内偏下稍深的横虚线（落笔基线），字写在格子中间，大小按自然手感。";
pub const PAGE_TIP_LINE2: &str = "格内虚线扫描后都会自动消失；请用黑笔或蓝黑笔，勿用红笔，扫描选彩色或灰度。";

/// 预设 ID 字符串常量（`Preset::id` 与 JSON `preset_id` 字段值共用同一来源）。
pub const PEN_A4_ID: &str = "pen_a4";
pub const BRUSH_A4_ID: &str = "brush_a4";
pub const PATCH_A4_ID: &str = "patch_a4";

pub const PEN_A4: Preset = Preset {
    id: PEN_A4_ID, code: "H1", label_zh: "硬笔格", cols: 8, rows: 9,
    header_h_mm: 6.0, row_gap_mm: 3.0, col_gap_mm: 2.8, prompt_em_mm: 4.6,
};
pub const BRUSH_A4: Preset = Preset {
    id: BRUSH_A4_ID, code: "B1", label_zh: "毛笔格", cols: 4, rows: 5,
    header_h_mm: 8.0, row_gap_mm: 3.5, col_gap_mm: 3.2, prompt_em_mm: 6.0,
};
/// 补字格预设（5×6=30 格）：已退出界面纸样选择（补字统一用硬笔格，空格扫描自动跳过无需专用小纸），
/// 但**必须保留在 `all_presets()` 与 `get_preset` 里**——扫描入库按 `template_map.json` 的 `preset_id` 查几何，
/// 用户已打印的 `patch_a4` 字帖还要靠它正常识别切格。
pub const PATCH_A4: Preset = Preset {
    id: PATCH_A4_ID, code: "P1", label_zh: "补字格", cols: 5, rows: 6,
    header_h_mm: 7.0, row_gap_mm: 3.2, col_gap_mm: 3.0, prompt_em_mm: 5.0,
};

/// 全部已知预设（含仅用于兼容旧纸入库的 PATCH_A4）；界面可选纸样列表见 app-gui `page_print.rs` 的 `render_preset_cards_row`（`[PEN_A4, BRUSH_A4]`）。
pub fn all_presets() -> [Preset; 3] { [PEN_A4, BRUSH_A4, PATCH_A4] }

pub fn get_preset(id: &str) -> Option<Preset> {
    all_presets().into_iter().find(|p| p.id == id)
}

impl Preset {
    pub fn capacity(&self) -> usize { self.cols as usize * self.rows as usize }

    pub fn pitch_w_mm(&self) -> f64 { (GRID_X_MAX_MM - GRID_X_MIN_MM) / self.cols as f64 }
    pub fn pitch_h_mm(&self) -> f64 { (GRID_Y_BOTTOM_MM - GRID_Y_TOP_MM) / self.rows as f64 }

    /// 方形书写框边长：取列槽宽扣净距与行槽高扣提示条/行距后的较小值，保证格子方正不拉伸笔形。
    pub fn box_side_mm(&self) -> f64 {
        (self.pitch_w_mm() - self.col_gap_mm).min(self.pitch_h_mm() - self.header_h_mm - self.row_gap_mm)
    }

    pub fn inner_inset_mm(&self) -> f64 { self.box_side_mm() * INNER_INSET_FRAC }


    /// 书写框外框（正方形，在列槽内水平居中）。
    pub fn box_rect_mm(&self, row: u16, col: u16) -> MmRect {
        let side = self.box_side_mm();
        let slot_x = GRID_X_MIN_MM + col as f64 * self.pitch_w_mm();
        let slot_y = GRID_Y_TOP_MM + row as f64 * self.pitch_h_mm();
        MmRect {
            x: slot_x + (self.pitch_w_mm() - side) / 2.0,
            y_top: slot_y + self.header_h_mm,
            w: side,
            h: side,
        }
    }

    /// 提示字共享基线（距纸面顶部的毫米数）：位于书写框顶上方 `header_h_mm * PROMPT_BASELINE_ABOVE_BOX_FRAC` 处。
    pub fn prompt_baseline_y_top_mm(&self, row: u16, col: u16) -> f64 {
        self.box_rect_mm(row, col).y_top - self.header_h_mm * PROMPT_BASELINE_ABOVE_BOX_FRAC
    }

    /// 提示字放置仿射：字体单位（Y 向上、基线 y=0）→ 纸面毫米坐标（距左上角、Y 向下）。
    /// 固定 prompt_em_mm 等比缩放 + 所有提示字共享同一条基线（保留「一」悬空、下伸字母下沉等相对高低），
    /// 横向按墨迹中心 `ink_cx_units` 对齐书写框中心。PDF 与界面示意图必须共用此函数。
    pub fn prompt_glyph_affine(&self, row: u16, col: u16, ink_cx_units: f64, upem: f64) -> kurbo::Affine {
        let k = self.prompt_em_mm / upem;
        let b = self.box_rect_mm(row, col);
        let tx = b.cx() - ink_cx_units * k;
        let ty = self.prompt_baseline_y_top_mm(row, col);
        kurbo::Affine::new([k, 0.0, 0.0, -k, tx, ty])
    }

    /// 避黑边框的方形内切框（切格与字身映射的实际工作区域）。
    pub fn inner_crop_mm(&self, row: u16, col: u16) -> MmRect {
        let b = self.box_rect_mm(row, col);
        let inset = self.inner_inset_mm();
        MmRect { x: b.x + inset, y_top: b.y_top + inset, w: b.w - 2.0 * inset, h: b.h - 2.0 * inset }
    }

    pub fn baseline_y_top_mm(&self, row: u16, col: u16) -> f64 {
        let b = self.box_rect_mm(row, col);
        b.y_top + b.h * BASELINE_FRAC_IN_BOX
    }

    /// 内切框对应的 canonical 像素方形区域 `(x0, y0, side_px)`。
    pub fn inner_crop_canon_px(&self, row: u16, col: u16) -> (u32, u32, u32) {
        let r = self.inner_crop_mm(row, col);
        let sx = CANONICAL_W as f64 / A4_W_MM;
        let sy = CANONICAL_H as f64 / A4_H_MM;
        ((r.x * sx).round() as u32, (r.y_top * sy).round() as u32, (r.w * sx).round() as u32)
    }

    /// 基线在内切图像素坐标系中的 y（向下为正）。映射到字体 y_em = 0。
    pub fn baseline_canon_in_inner(&self, row: u16, col: u16) -> f64 {
        let inner = self.inner_crop_mm(row, col);
        let v_mm = self.baseline_y_top_mm(row, col) - inner.y_top;
        v_mm / inner.h * (self.inner_crop_canon_px(row, col).2 as f64)
    }

    /// 四角实心定位块，固定顺序：左上 TL、右上 TR、右下 BR、左下 BL（毫米矩形）。
    pub fn marker_rects_mm(&self) -> [MmRect; 4] {
        let m = MARKER_SIZE_MM;
        let a = MARKER_EDGE_INSET_MM;
        let b = A4_W_MM - a - m;
        let b_y = A4_H_MM - a - m;
        [
            MmRect { x: a, y_top: a, w: m, h: m },
            MmRect { x: b, y_top: a, w: m, h: m },
            MmRect { x: b, y_top: b_y, w: m, h: m },
            MmRect { x: a, y_top: b_y, w: m, h: m },
        ]
    }

    /// 四个角定位块中心点的 canonical 像素坐标，顺序与 `marker_rects_mm` 一致（TL, TR, BR, BL）。
    pub fn marker_centers_canon_px(&self) -> [(f64, f64); 4] {
        self.marker_rects_mm().map(|r| {
            (r.cx() / A4_W_MM * CANONICAL_W as f64, r.cy() / A4_H_MM * CANONICAL_H as f64)
        })
    }

    /// 页脚二维码净区（不含 quiet zone）毫米位置。
    pub fn qr_rect_mm(&self) -> MmRect {
        MmRect { x: 34.0, y_top: 263.0, w: 24.0, h: 24.0 }
    }
}

/// 固定 cell_inner -> em_box 映射后的坐标参数（供 core-vector、core-font、GUI 预览共用）。
/// 输入是「内切方形图像素坐标 (u, v)，左上原点，v 向下」，输出 TrueType 基线坐标（Y 向上，y_em=0 是纸面基线）。
#[derive(Debug, Clone, Copy)]
pub struct CellToEm {
    pub scale: f64,
    pub inner_side_px: f64,
    pub baseline_v_px: f64,
}

impl CellToEm {
    pub fn for_cell(preset: &Preset, row: u16, col: u16) -> Self {
        // 内切正方形边长映射为 1000 字体单位（内切高 1000，字身框基线在 baseline_v 处对应 0）。
        let inner_px = preset.inner_crop_canon_px(row, col).2 as f64;
        Self {
            scale: 1000.0 / inner_px,
            inner_side_px: inner_px,
            baseline_v_px: preset.baseline_canon_in_inner(row, col),
        }
    }

    pub fn to_em(&self, u_px: f64, v_px: f64) -> (f64, f64) {
        // x 以 1000 字宽中心（+500）为中心，y 以纸面基线为 0（向上为正），符合 TrueType 左原点基线坐标。
        let x = (u_px - self.inner_side_px / 2.0) * self.scale + 500.0;
        let y = (self.baseline_v_px - v_px) * self.scale;
        (x, y)
    }
}
