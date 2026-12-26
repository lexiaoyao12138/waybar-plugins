use cpui::{Color, FillRule, Path, Rect, Sizing, StrokeStyle, Style, Ui};

use crate::theme::{OmarchyTheme, with_alpha};

pub const ACTION_SIZE: u32 = 28;
pub const SECTION_HEADER_HEIGHT: u32 = 14;
pub const CHIP_HEIGHT: u32 = 26;

/// Builds a 4th-order superellipse rounded-rectangle path (`|x|^4 + |y|^4 = 1`),
/// matching `qml/qs/Commons/BorderGeometry.js` and Niri's `rounding_alpha.frag` 1:1.
pub fn superellipse_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Path {
    let r = radius.max(0.0).min(w * 0.5).min(h * 0.5);
    let mut path = Path::new();
    if r <= 0.0 || w <= 0.0 || h <= 0.0 {
        path.move_to(x, y);
        path.line_to(x + w, y);
        path.line_to(x + w, y + h);
        path.line_to(x, y + h);
        path.close();
        return path;
    }

    let steps = 48usize;
    let half_pi = std::f32::consts::FRAC_PI_2;

    // Start at top-left after corner: (x + r, y)
    path.move_to(x + r, y);
    // Top edge -> top-right corner start
    path.line_to(x + w - r, y);

    // 4 corners in clockwise order: TR, BR, BL, TL
    let corners = [
        (x + w - r, y + r, -half_pi),       // Top-Right: -90° -> 0°
        (x + w - r, y + h - r, 0.0),        // Bottom-Right: 0° -> 90°
        (x + r, y + h - r, half_pi),        // Bottom-Left: 90° -> 180°
        (x + r, y + r, std::f32::consts::PI), // Top-Left: 180° -> 270°
    ];
    let edge_ends = [
        (x + w, y + h - r), // Right edge end
        (x + r, y + h),     // Bottom edge end
        (x, y + r),         // Left edge end
    ];

    for (c_idx, &(cx, cy, start_angle)) in corners.iter().enumerate() {
        for s in 1..=steps {
            let angle = start_angle + (s as f32 / steps as f32) * half_pi;
            let dx = angle.cos();
            let dy = angle.sin();
            let norm = (dx.powi(4) + dy.powi(4)).powf(0.25);
            path.line_to(cx + r * dx / norm, cy + r * dy / norm);
        }
        if let Some(&(ex, ey)) = edge_ends.get(c_idx) {
            path.line_to(ex, ey);
        }
    }
    path.close();
    path
}

/// Paints the Omarchy superellipse card surface (fill + 1px accent border).
/// Niri's `geometry-corner-radius R` renders a 4th-order superellipse whose tangent span
/// is ~1.56 * R (measured 28.0px for R=18 on Niri 4K).
pub fn paint_superellipse_card(ui: &mut Ui<'_>, w: f32, h: f32, theme: &OmarchyTheme) {
    let r = theme.window_corner_radius * 1.56;
    let bg = theme.popup_bg();
    let border = theme.popup_border();
    ui.canvas(w, h).pointer_events_none().paint(move |p| {
        let fill_path = superellipse_rect_path(0.0, 0.0, w, h, r);
        p.fill_path(&fill_path, FillRule::NonZero, bg);
        let stroke_path = superellipse_rect_path(
            0.5,
            0.5,
            (w - 1.0).max(0.0),
            (h - 1.0).max(0.0),
            (r - 0.5).max(0.0),
        );
        p.stroke_path(&stroke_path, StrokeStyle::new(1.0), border);
    });
}

pub fn panel_separator(ui: &mut Ui<'_>, theme: &OmarchyTheme) {
    ui.container(
        Style::row()
            .w(Sizing::FILL)
            .h(1.0)
            .bg(theme.separator_color()),
    );
}

pub fn panel_section_header(ui: &mut Ui<'_>, theme: &OmarchyTheme, title: &str) {
    ui.text(title)
        .text_size(11.0)
        .line_height(SECTION_HEADER_HEIGHT as f32)
        .font_bold()
        .text_color(theme.fg_darker(1.5));
}

/// Borderless icon button matching `qml/qs/Ui/PanelActionButton.qml` (transparent at rest, subtle hover fill).
pub fn panel_action_button(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    icon: &str,
    highlighted: bool,
) -> bool {
    let fg = if highlighted {
        theme.accent
    } else {
        theme.foreground
    };
    let hover_bg = theme.hover_fill();
    let (_, resp) = ui
        .container(
            Style::row()
                .size(ACTION_SIZE as f32, ACTION_SIZE as f32)
                .items_center()
                .justify_center(),
        )
        .hover(|s| s.bg(hover_bg))
        .children_with_response(|ui| {
            ui.text(icon).text_size(14.0).text_color(fg);
        });
    resp.clicked()
}

/// Borderless text/glyph action button (e.g. °C / °F in weather footer).
pub fn panel_text_action_button(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    label: &str,
    highlighted: bool,
) -> bool {
    let fg = if highlighted {
        theme.accent
    } else {
        theme.foreground
    };
    let hover_bg = theme.hover_fill();
    let (_, resp) = ui
        .container(
            Style::row()
                .h(28.0)
                .px(8.0)
                .items_center()
                .justify_center(),
        )
        .hover(|s| s.bg(hover_bg))
        .children_with_response(|ui| {
            ui.text(label).text_size(12.0).text_color(fg);
        });
    resp.clicked()
}

pub fn panel_chip_button(
    ui: &mut Ui<'_>,
    theme: &OmarchyTheme,
    label: &str,
    selected: bool,
) -> bool {
    let fg = if selected {
        theme.accent
    } else {
        theme.foreground
    };
    let bg = if selected {
        theme.selected_fill()
    } else {
        theme.normal_fill()
    };
    let hover_bg = theme.hover_fill();
    let border = if selected {
        with_alpha(theme.accent, 0.75)
    } else {
        theme.normal_border()
    };
    let (_, resp) = ui
        .container(
            Style::row()
                .px(10.0)
                .h(CHIP_HEIGHT as f32)
                .items_center()
                .justify_center()
                .bg(bg)
                .border(1.0, border),
        )
        .hover(|s| s.bg(hover_bg))
        .children_with_response(|ui| {
            ui.text(label).text_size(12.0).text_color(fg);
        });
    resp.clicked()
}

pub fn capsule_progress_bar(ui: &mut Ui<'_>, track: Color, fill: Color, fraction: f32) {
    ui.canvas(Sizing::FILL, 8.0)
        .pointer_events_none()
        .paint(move |p| {
            let (w, h) = p.size();
            p.rounded(Rect::new(0.0, 0.0, w, h), h * 0.5, track);
            if fraction <= 0.0 {
                return;
            }
            let width = (w * fraction).max(2.0).min(w);
            let height = width.min(h);
            let inset = (h - height) * 0.5;
            p.rounded(Rect::new(inset, inset, width, height), height * 0.5, fill);
        });
}

/// Flat 6px horizontal progress bar matching `plugins/clock/qml/Panel.qml` (`radius = 0`).
pub fn flat_progress_bar(ui: &mut Ui<'_>, fg: Color, fill_color: Color, fraction: f32) {
    let frac = fraction.clamp(0.0, 1.0);
    let track_bg = with_alpha(fg, 0.12);
    ui.canvas(Sizing::FILL, 6.0)
        .pointer_events_none()
        .paint(move |p| {
            let (w, h) = p.size();
            p.rect(Rect::new(0.0, 0.0, w, h), track_bg);
            let fw = (w * frac).round().max(0.0);
            if fw > 0.0 {
                p.rect(Rect::new(0.0, 0.0, fw, h), fill_color);
            }
        });
}

/// Interactive slider matching `PanelSlider.qml`.
pub fn panel_slider(ui: &mut Ui<'_>, value: &mut f32, min: f32, max: f32) -> bool {
    let before = *value;
    ui.slider(value, min..=max).w_fill();
    (*value - before).abs() > 1e-4
}

/// Toggle switch matching `ToggleSwitch.qml`.
pub fn panel_toggle(ui: &mut Ui<'_>, checked: &mut bool, label: &str) -> bool {
    let before = *checked;
    ui.switch(checked, label);
    *checked != before
}
