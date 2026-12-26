use cpui::{Color, FontSet, FontSpec, Theme};

/// Omarchy visual design tokens matching `qml/qs/Commons/Style.qml` & `Color.qml` 1:1.
#[derive(Debug, Clone)]
pub struct OmarchyTheme {
    pub background: Color,
    pub foreground: Color,
    pub accent: Color,
    pub urgent: Color,
    pub muted: Color,
    pub font_family: String,
    pub font_base_size: f32,
    pub window_corner_radius: f32,
    pub popup_shadow_softness: f32,
    pub popup_shadow_offset_y: f32,
    pub popup_shadow_color: Color,
    pub gaps_out: f32,
    pub bar_height: i32,
}

impl Default for OmarchyTheme {
    fn default() -> Self {
        Self {
            background: Color::hex(0x1a1b26),
            foreground: Color::hex(0xa9b1d6),
            accent: Color::hex(0x7aa2f7),
            urgent: Color::hex(0xf7768e),
            muted: Color::hex(0x565f89),
            font_family: "SF Mono".to_string(),
            font_base_size: 13.0,
            window_corner_radius: 18.0,
            popup_shadow_softness: 28.0,
            popup_shadow_offset_y: 12.0,
            popup_shadow_color: with_alpha(Color::hex(0x000000), 0xc2 as f32 / 255.0),
            gaps_out: 8.0,
            bar_height: 32,
        }
    }
}

impl OmarchyTheme {
    pub fn load_live() -> Self {
        let colors = waybar_backends::config::load_theme_colors();
        let cfg = waybar_backends::config::load_config();
        Self {
            background: Color::hex(colors.background),
            foreground: Color::hex(colors.foreground),
            accent: Color::hex(colors.accent),
            urgent: Color::hex(colors.urgent),
            muted: Color::hex(colors.muted),
            bar_height: cfg.bar_height,
            ..Self::default()
        }
    }

    pub fn popup_shadow_extent(&self) -> i32 {
        (self.popup_shadow_softness * 1.5).ceil() as i32
    }

    pub fn popup_shadow_top(&self) -> i32 {
        self.popup_shadow_extent() - self.popup_shadow_offset_y as i32
    }

    pub fn popup_shadow_bottom(&self) -> i32 {
        self.popup_shadow_extent() + self.popup_shadow_offset_y as i32
    }

    pub fn panel_top_padding(&self) -> i32 {
        self.bar_height.min(self.popup_shadow_top()).max(0)
    }

    /// `Color.qml`: `popups.background` = `rgba(background, 0.98)`
    pub fn popup_bg(&self) -> Color {
        with_alpha(self.background, 0.98)
    }

    /// `Color.qml`: `popups.border` = `rgba(accent, 0.32)`
    pub fn popup_border(&self) -> Color {
        with_alpha(self.accent, 0.32)
    }

    pub fn normal_fill(&self) -> Color {
        with_alpha(self.foreground, 0.04)
    }

    pub fn hover_fill(&self) -> Color {
        with_alpha(self.foreground, 0.10)
    }

    pub fn selected_fill(&self) -> Color {
        with_alpha(self.accent, 0.18)
    }

    pub fn normal_border(&self) -> Color {
        with_alpha(self.foreground, 0.28)
    }

    pub fn separator_color(&self) -> Color {
        with_alpha(self.foreground, 0.12)
    }

    /// Matches Qt's `Qt.darker(foreground, factor)` (divides RGB by factor).
    pub fn fg_darker(&self, factor: f32) -> Color {
        let f = factor.max(0.01);
        Color {
            r: (self.foreground.r / f).clamp(0.0, 1.0),
            g: (self.foreground.g / f).clamp(0.0, 1.0),
            b: (self.foreground.b / f).clamp(0.0, 1.0),
            a: self.foreground.a,
        }
    }

    pub fn font_set(&self) -> FontSet {
        let mut fonts = FontSet::default();
        fonts.ui = vec![
            FontSpec::Name(self.font_family.clone()),
            FontSpec::Name("JetBrainsMono Nerd Font".into()),
            FontSpec::Name("Noto Sans CJK SC".into()),
            FontSpec::Name("DejaVu Sans".into()),
        ];
        fonts.mono = fonts.ui.clone();
        fonts
    }

    pub fn to_cpui_theme(&self) -> Theme {
        let mut t = Theme::dark();
        t.background = self.background;
        t.surface = self.popup_bg();
        t.foreground = self.foreground;
        t.muted_foreground = self.fg_darker(1.5);
        t.accent = self.accent;
        t.accent_hover = with_alpha(self.accent, 0.85);
        t.accent_foreground = self.background;
        t.border = self.popup_border();
        t.border_strong = with_alpha(self.foreground, 0.35);
        t.ring = self.accent;
        t.selection = with_alpha(self.accent, 0.35);
        t.radius_sm = 0.0;
        t.radius_lg = self.window_corner_radius;
        t
    }
}

pub fn with_alpha(mut color: Color, alpha: f32) -> Color {
    color.a = alpha.clamp(0.0, 1.0);
    color
}
