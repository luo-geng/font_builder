//! 纸感字帖工作室色彩 Token 与 gpui-kit 主题初始化（遵循 AGENTS.md 第 7 节）。

use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::theme::Theme;
use gpui_kit::{App, Hsla, px, rgb};

pub const PAPER: u32 = 0xF4F6F3;
pub const SHEET: u32 = 0xFFFFFF;
pub const RULE: u32 = 0xD9E1DC;
pub const PINE: u32 = 0x1F4D3A;
pub const PINE_HOVER: u32 = 0x276246;
pub const INK: u32 = 0x1E2A32;
pub const MUTED: u32 = 0x66736E;
pub const CINNABAR: u32 = 0xB4382C;
pub const WARN: u32 = 0xA86B14;
pub const CYAN_LINE: u32 = 0x9AD6D8;
pub const SOFT_PINE_BG: u32 = 0xE7F0EB;

pub fn hsl(hex: u32) -> Hsla { rgb(hex).into() }

pub fn apply_theme(cx: &mut App) {
    // 必须用 Theme::update 而非 global_mut：内部会同步 colors 与 tokens 两份存储、同步底层滚动条配色并刷新所有窗口。
    Theme::update(cx, |t| {
        let c = &mut t.colors;
        c.background = hsl(PAPER);
        c.foreground = hsl(INK);
        c.border = hsl(RULE);
        c.primary = hsl(PINE);
        c.primary_hover = hsl(PINE_HOVER);
        c.primary_active = hsl(PINE);
        c.primary_foreground = hsl(SHEET);
        c.button_primary = hsl(PINE);
        c.button_primary_hover = hsl(PINE_HOVER);
        c.button_primary_active = hsl(PINE);
        c.button_primary_foreground = hsl(SHEET);
        c.button = hsl(SHEET);
        c.button_hover = hsl(SOFT_PINE_BG);
        c.button_foreground = hsl(INK);
        c.secondary = hsl(SHEET);
        c.secondary_foreground = hsl(INK);
        c.muted = hsl(0xEEF3EF);
        c.muted_foreground = hsl(MUTED);
        c.accent = hsl(SOFT_PINE_BG);
        c.accent_foreground = hsl(PINE);
        c.ring = hsl(PINE);
        c.input = hsl(SHEET);
        c.list = hsl(SHEET);
        c.list_active = hsl(SOFT_PINE_BG);
        c.danger = hsl(CINNABAR);
        t.radius = px(4.0);
        t.radius_lg = px(6.0);
        t.shadow = false;
        t.font_size = px(13.0);
        // 默认模式随系统自动隐藏（只在滚动瞬间出现随后淡出），用户看不到滚动条位置提示；
        // 改为 Always 后内容超出视口时常驻显示，内容放得下时 Scrollbar 自身会自动隐藏。
        t.scrollbar_mode = ScrollbarMode::Always;
    });
}
