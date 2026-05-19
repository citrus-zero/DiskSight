use gpui::{Rgba, rgba};

/// 从 0xRRGGBBAA 创建颜色
pub fn hex_rgba(hex: u32) -> Rgba {
    rgba(hex)
}

/// 从 0xRRGGBB 创建颜色（自动补 alpha = ff）
pub fn hex_rgb(hex: u32) -> Rgba {
    rgba((hex << 8) | 0xff)
}

/// 从 "#RRGGBB" 或 "#RRGGBBAA" 字符串创建颜色
pub fn hex_str(s: &str) -> Option<Rgba> {
    let s = s.trim_start_matches('#');

    match s.len() {
        6 => {
            // RRGGBB
            let hex = u32::from_str_radix(s, 16).ok()?;
            Some(hex_rgb(hex))
        }
        8 => {
            // RRGGBBAA
            let hex = u32::from_str_radix(s, 16).ok()?;
            Some(hex_rgba(hex))
        }
        _ => None,
    }
}

/// 从 u8 创建（更直观）
pub fn rgb8(r: u8, g: u8, b: u8) -> Rgba {
    rgba(((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | 0xff)
}

/// 从 u8 + alpha 创建
pub fn rgba8(r: u8, g: u8, b: u8, a: u8) -> Rgba {
    rgba(((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | (a as u32))
}

/// 修改透明度
pub fn with_alpha(color: Rgba, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..color }
}

/// 变亮（简单版）
pub fn lighten(color: Rgba, amount: f32) -> Rgba {
    Rgba {
        r: (color.r + amount).min(1.0),
        g: (color.g + amount).min(1.0),
        b: (color.b + amount).min(1.0),
        a: color.a,
    }
}

/// 变暗
pub fn darken(color: Rgba, amount: f32) -> Rgba {
    Rgba {
        r: (color.r - amount).max(0.0),
        g: (color.g - amount).max(0.0),
        b: (color.b - amount).max(0.0),
        a: color.a,
    }
}
