use cpui::{BoxShadow, Color, ColorStop, Gradient, GradientShape, IconName, Rect, Theme, Ui};

/// Design tokens for the V2 Minimal Warm Healing aesthetic (`.stitch/DESIGN.md`).
/// Light Mode: 柔和晨雾奶白 (`#F6F4EF`)
/// Dark Mode:  深夜助眠深蓝黑 (`#0D111A`)
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub canvas: Color,
    pub surface: Color,
    pub well: Color,
    pub well_border: Color,
    pub raised_top: Color,
    pub raised_bottom: Color,
    pub card_rim: Color,
    pub ambient_shadow: Color,
    pub btn_shadow: Color,
    pub hairline: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_active: Color,
    pub accent_soft: Color,
    pub accent_text: Color,
    pub warning: Color,
    pub warning_soft: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub switch_off: Color,
    pub switch_off_rim: Color,
    pub switch_thumb_top: Color,
    pub switch_thumb_bottom: Color,
    pub orb_halo: Color,
    pub orb_active_core: Color,
    pub orb_active_mid: Color,
    pub orb_active_outer: Color,
    pub orb_paused_core: Color,
    pub orb_paused_mid: Color,
    pub orb_paused_outer: Color,
    pub orb_text: Color,
    pub orb_ring: Color,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            is_dark: false,
            canvas: Color::hex(0xF6F4EF),
            surface: Color::hex(0xFCFBF8),
            well: Color::hex(0xEDE9E0),
            well_border: Color::hex(0x40362A).alpha(0.08),
            raised_top: Color::hex(0xFFFFFF),
            raised_bottom: Color::hex(0xF1EEE7),
            card_rim: Color::hex(0xFFFFFF).alpha(0.92),
            ambient_shadow: Color::hex(0x40362A).alpha(0.065),
            btn_shadow: Color::hex(0x372E23).alpha(0.10),
            hairline: Color::hex(0x22252A).alpha(0.065),
            text_primary: Color::hex(0x22252A),
            text_secondary: Color::hex(0x6E706C),
            text_tertiary: Color::hex(0x9A9891),
            // Slightly deeper sage than raw #4E8A78 so white button text passes AA legibility cleanly.
            accent: Color::hex(0x3F7C6B),
            accent_hover: Color::hex(0x356B5C),
            accent_active: Color::hex(0x2E5D50),
            accent_soft: Color::hex(0xE6F1EC),
            accent_text: Color::hex(0xFFFFFF),
            warning: Color::hex(0xB97A34),
            warning_soft: Color::hex(0xF6EDE0),
            danger: Color::hex(0xC2524B),
            danger_soft: Color::hex(0xF8E9E8),
            switch_off: Color::hex(0xE5E1D7),
            switch_off_rim: Color::hex(0x40362A).alpha(0.09),
            switch_thumb_top: Color::hex(0xFFFFFF),
            switch_thumb_bottom: Color::hex(0xF3F0EA),
            orb_halo: Color::hex(0xA8D5C5).alpha(0.18),
            orb_active_core: Color::hex(0xF9F6EE),
            orb_active_mid: Color::hex(0xA8D5C5),
            orb_active_outer: Color::hex(0x8EB6D6),
            orb_paused_core: Color::hex(0xFAF8F4),
            orb_paused_mid: Color::hex(0xE2DDD3),
            orb_paused_outer: Color::hex(0xD5D0C5),
            orb_text: Color::hex(0x22252A),
            orb_ring: Color::hex(0xFFFFFF).alpha(0.45),
        }
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            canvas: Color::hex(0x0D111A),
            surface: Color::hex(0x151B28),
            well: Color::hex(0x090C13),
            well_border: Color::hex(0xEEF1F6).alpha(0.07),
            raised_top: Color::hex(0x1F283B),
            raised_bottom: Color::hex(0x171E2E),
            card_rim: Color::hex(0xFFFFFF).alpha(0.075),
            ambient_shadow: Color::hex(0x000000).alpha(0.42),
            btn_shadow: Color::hex(0x000000).alpha(0.46),
            hairline: Color::hex(0xEEF1F6).alpha(0.07),
            text_primary: Color::hex(0xEEF1F6),
            text_secondary: Color::hex(0x8F9BB0),
            text_tertiary: Color::hex(0x5E6B82),
            accent: Color::hex(0x5EB89E),
            accent_hover: Color::hex(0x6EC4AA),
            accent_active: Color::hex(0x4CA289),
            accent_soft: Color::hex(0x152E2A),
            accent_text: Color::hex(0x0A1714),
            warning: Color::hex(0xE0A864),
            warning_soft: Color::hex(0x2B2316),
            danger: Color::hex(0xE0746E),
            danger_soft: Color::hex(0x2E191B),
            switch_off: Color::hex(0x090C13),
            switch_off_rim: Color::hex(0xEEF1F6).alpha(0.10),
            switch_thumb_top: Color::hex(0xF5F7FA),
            switch_thumb_bottom: Color::hex(0xD8DEE9),
            orb_halo: Color::hex(0x4FA397).alpha(0.16),
            orb_active_core: Color::hex(0xD5F0EA),
            orb_active_mid: Color::hex(0x4FA397),
            orb_active_outer: Color::hex(0x4C69AD),
            orb_paused_core: Color::hex(0x3A465C),
            orb_paused_mid: Color::hex(0x252E42),
            orb_paused_outer: Color::hex(0x181F2E),
            orb_text: Color::hex(0x0D111A),
            orb_ring: Color::hex(0xFFFFFF).alpha(0.14),
        }
    }

    pub fn for_mode(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }

    pub fn to_theme(self) -> Theme {
        let mut t = if self.is_dark {
            Theme::dark()
        } else {
            Theme::light()
        };
        t.background = self.canvas;
        t.surface = self.surface;
        t.foreground = self.text_primary;
        t.muted = self.well;
        t.muted_foreground = self.text_secondary;
        t.border = self.hairline;
        t.border_strong = self.well_border;
        t.accent = self.accent;
        t.accent_hover = self.accent_hover;
        t.accent_active = self.accent_active;
        t.accent_foreground = self.accent_text;
        t.switch_thumb_off = self.switch_thumb_top;
        t.secondary = self.well;
        t.secondary_foreground = self.text_primary;
        t.success = self.accent;
        t.success_foreground = self.accent_text;
        t.warning = self.warning;
        t.danger = self.danger;
        t.danger_foreground = Color::hex(0xFFFFFF);
        t.ring = self.accent.alpha(0.45);
        t.shadow = self.ambient_shadow;
        t.radius_sm = 10.0;
        t.radius = 14.0;
        t.radius_lg = 28.0;
        t
    }

    pub fn card_shadow(self) -> BoxShadow {
        BoxShadow::new(26.0, self.ambient_shadow).offset(0.0, 10.0)
    }

    pub fn button_shadow(self) -> BoxShadow {
        BoxShadow::new(12.0, self.btn_shadow).offset(0.0, 4.0)
    }

    pub fn raised_gradient(self) -> Gradient {
        Gradient::linear(180.0, self.raised_top, self.raised_bottom)
    }
}

pub const CARD_RADIUS: f32 = 28.0;
pub const PILL_RADIUS: f32 = 9999.0;

/// Silky multi-stop radial gradient orb with centered large tabular numeral.
/// Intentionally static when idle to preserve zero-CPU idle behavior (`AGENTS.md`).
pub fn render_orb(
    ui: &mut Ui<'_>,
    p: Palette,
    orb_size: f32,
    halo_pad: f32,
    numeral: &str,
    numeral_size: f32,
    active: bool,
) {
    let total = orb_size + halo_pad * 2.0;
    ui.stack().w(total).h(total).center().children(|ui| {
        ui.canvas(total, total)
            .pointer_events_none()
            .paint(|painter| {
                let cx = total * 0.5;
                let cy = total * 0.5;
                // Soft outer diffuse halo (multi-stop falloff so no sharp outer edge appears).
                if active {
                    let halo_rect = Rect::new(0.0, 0.0, total, total);
                    let halo_stops = [
                        ColorStop::new(p.orb_halo, 0.0),
                        ColorStop::new(p.orb_halo.alpha(0.06), 0.58),
                        ColorStop::new(p.orb_halo.alpha(0.0), 0.96),
                    ];
                    painter.fill_gradient(
                        halo_rect,
                        total * 0.5,
                        GradientShape::Radial,
                        &halo_stops,
                    );
                }

                // Soft feathered ambient glow beneath the orb instead of a sharp crescent lip.
                let shadow_pad = (halo_pad - 6.0).max(0.0);
                let shadow_size = total - shadow_pad * 2.0;
                let shadow_rect = Rect::new(shadow_pad, shadow_pad + 6.0, shadow_size, shadow_size);
                let shadow_color = if active {
                    p.orb_active_outer
                        .alpha(if p.is_dark { 0.24 } else { 0.18 })
                } else {
                    p.ambient_shadow
                };
                let shadow_stops = [
                    ColorStop::new(shadow_color, 0.0),
                    ColorStop::new(shadow_color.alpha(0.0), 0.92),
                ];
                painter.fill_gradient(
                    shadow_rect,
                    shadow_size * 0.5,
                    GradientShape::Radial,
                    &shadow_stops,
                );

                // Main silky radial gradient sphere.
                let orb_rect = Rect::new(halo_pad, halo_pad, orb_size, orb_size);
                let (core, mid, outer) = if active {
                    (p.orb_active_core, p.orb_active_mid, p.orb_active_outer)
                } else {
                    (p.orb_paused_core, p.orb_paused_mid, p.orb_paused_outer)
                };
                let stops = [
                    ColorStop::new(core, 0.0),
                    ColorStop::new(mid, 0.58),
                    ColorStop::new(outer, 1.0),
                ];
                painter.fill_gradient(orb_rect, orb_size * 0.5, GradientShape::Radial, &stops);

                // Smooth feathered upper pearl highlight kept softly inside the sphere.
                let sheen_w = orb_size * 0.72;
                let sheen_h = orb_size * 0.52;
                let sheen_rect = Rect::new(
                    halo_pad + orb_size * 0.10,
                    halo_pad + orb_size * 0.06,
                    sheen_w,
                    sheen_h,
                );
                let sheen_stops = [
                    ColorStop::new(
                        Color::hex(0xFFFFFF).alpha(if active { 0.34 } else { 0.24 }),
                        0.0,
                    ),
                    ColorStop::new(Color::hex(0xFFFFFF).alpha(0.0), 0.85),
                ];
                painter.fill_gradient(
                    sheen_rect,
                    sheen_h * 0.5,
                    GradientShape::Radial,
                    &sheen_stops,
                );

                // Hairline organic rim highlight.
                painter.circle((cx, cy), orb_size * 0.5 - 0.5, 1.0, p.orb_ring);
            });

        let text_color = if active || !p.is_dark {
            p.orb_text
        } else {
            p.text_primary
        };
        ui.column().w(total).h(total).center().children(|ui| {
            ui.text(numeral)
                .text_size(numeral_size)
                .font_light()
                .tabular_nums(true)
                .text_color(text_color);
        });
    });
}

/// Delicate circular micro-skeuomorphic tactile icon button.
pub fn tactile_circle_btn(
    ui: &mut Ui<'_>,
    p: Palette,
    icon: IconName,
    size: f32,
    icon_size: f32,
    aria_label: &str,
) -> bool {
    let (_, resp) = ui
        .stack()
        .w(size)
        .h(size)
        .rounded(PILL_RADIUS)
        .bg_gradient(p.raised_gradient())
        .border(1.0, p.card_rim)
        .box_shadow(p.button_shadow())
        .center()
        .hover(|s| s.bg(p.raised_top))
        .active(|s| s.bg(p.well))
        .children_with_response(|ui| {
            ui.icon(icon).size(icon_size).text_color(p.text_primary);
            let _ = aria_label;
        });
    resp.clicked()
}

#[derive(Debug, Clone, Copy)]
pub struct PillOpts {
    pub dot: Option<Color>,
    pub primary: bool,
    pub disabled: bool,
    pub fill_w: bool,
    pub height: f32,
}

impl Default for PillOpts {
    fn default() -> Self {
        Self {
            dot: None,
            primary: false,
            disabled: false,
            fill_w: false,
            height: 40.0,
        }
    }
}

/// Tactile raised capsule pill button (secondary warm mist or primary sage).
pub fn tactile_pill_btn(ui: &mut Ui<'_>, p: Palette, label: &str, opts: PillOpts) -> bool {
    let mut row = ui
        .row()
        .h(opts.height)
        .px(18.0)
        .gap(8.0)
        .rounded(PILL_RADIUS)
        .items_center()
        .justify_center()
        .border(
            1.0,
            if opts.primary {
                p.accent.alpha(0.35)
            } else {
                p.card_rim
            },
        )
        .box_shadow(p.button_shadow());

    if opts.fill_w {
        row = row.w_fill();
    }
    row = if opts.primary {
        row.bg(p.accent)
            .hover(|s| s.bg(p.accent_hover))
            .active(|s| s.bg(p.accent_active))
    } else {
        row.bg_gradient(p.raised_gradient())
            .hover(|s| s.bg(p.raised_top))
            .active(|s| s.bg(p.well))
    };
    if opts.disabled {
        row = row.opacity(0.5);
    }

    let (_, resp) = row.children_with_response(|ui| {
        if let Some(dot) = opts.dot {
            ui.canvas(8.0, 8.0).pointer_events_none().paint(|painter| {
                painter.rounded(Rect::new(0.0, 0.0, 8.0, 8.0), 4.0, dot);
            });
        }
        ui.text(label)
            .text_size(13.5)
            .font_medium()
            .text_color(if opts.primary {
                p.accent_text
            } else {
                p.text_primary
            });
    });
    !opts.disabled && resp.clicked()
}

/// Plush micro-skeuomorphic recessed pill toggle switch (`50×30`).
pub fn tactile_switch(ui: &mut Ui<'_>, p: Palette, on: bool, disabled: bool, label: &str) -> bool {
    let w = 50.0;
    let h = 30.0;
    let thumb_d = 24.0;
    let pad = 3.0;
    let resp = ui.canvas(w, h).aria_label(label).paint(|painter| {
        let track = Rect::new(0.0, 0.0, w, h);
        let bg = if on { p.accent } else { p.switch_off };
        let bg = if disabled { bg.alpha(0.55) } else { bg };
        painter.rounded(track, h * 0.5, bg);

        // Subtle inner cavity shading along the top edge.
        let cavity_shade = Color::hex(0x000000).alpha(if p.is_dark { 0.30 } else { 0.08 });
        painter.line((h * 0.45, 1.5), (w - h * 0.45, 1.5), 1.5, cavity_shade);

        // Soft lower rim stroke when OFF so recessed cavity stays distinct.
        if !on {
            painter.line(
                (h * 0.5, h - 1.0),
                (w - h * 0.5, h - 1.0),
                1.0,
                p.switch_off_rim,
            );
        }

        let tx = if on { w - thumb_d - pad } else { pad };
        let ty = pad;
        let thumb_shadow = Rect::new(tx, ty + 1.5, thumb_d, thumb_d);
        painter.rounded(
            thumb_shadow,
            thumb_d * 0.5,
            Color::hex(0x000000).alpha(if p.is_dark { 0.34 } else { 0.14 }),
        );

        let thumb = Rect::new(tx, ty, thumb_d, thumb_d);
        let thumb_stops = [
            ColorStop::new(p.switch_thumb_top, 0.0),
            ColorStop::new(p.switch_thumb_bottom, 1.0),
        ];
        painter.fill_gradient(
            thumb,
            thumb_d * 0.5,
            GradientShape::Linear(180.0),
            &thumb_stops,
        );
    });
    !disabled && resp.clicked()
}

/// Soft whisper hairline divider inside `28px` organic sheets.
pub fn sheet_divider(ui: &mut Ui<'_>, p: Palette, inset_x: f32) {
    ui.row().w_fill().px(inset_x).children(|ui| {
        ui.row().w_fill().h(1.0).bg(p.hairline).children(|_| {});
    });
}

/// Tiny solid status dot (`8px`).
pub fn status_dot(ui: &mut Ui<'_>, color: Color, size: f32) {
    ui.canvas(size, size)
        .pointer_events_none()
        .paint(|painter| {
            painter.rounded(Rect::new(0.0, 0.0, size, size), size * 0.5, color);
        });
}

/// Soft capsule badge (`随机 MAC`, `孤立 IP`, `规则 #12`, etc.).
pub fn soft_pill(ui: &mut Ui<'_>, text: &str, fg: Color, bg: Color) {
    ui.row()
        .px(8.0)
        .py(3.0)
        .rounded(PILL_RADIUS)
        .bg(bg)
        .items_center()
        .children(|ui| {
            ui.text(text).text_size(11.0).font_medium().text_color(fg);
        });
}
