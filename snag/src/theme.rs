//! Visual language for Snag: a flat, monospace, high-contrast surface with
//! pill-shaped choice groups, plus the small custom widgets that draw it.

use eframe::egui;
use egui::{
    Align, Color32, CornerRadius, FontFamily, FontId, Layout, Rect, Response, Sense, Stroke,
    TextStyle, Ui, Vec2,
};

use crate::motion;
use crate::settings::{Accent, ThemeMode};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub well: Color32,
    pub line: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub good: Color32,
    /// Not broken, but it wants attention before it will work.
    pub warn: Color32,
    pub bad: Color32,
}

fn accent_color(accent: Accent, dark: bool) -> Color32 {
    match accent {
        Accent::Mono => {
            if dark {
                Color32::from_rgb(0xf2, 0xf2, 0xf2)
            } else {
                Color32::from_rgb(0x18, 0x18, 0x18)
            }
        }
        Accent::Blue => Color32::from_rgb(0x5b, 0x8d, 0xff),
        Accent::Purple => Color32::from_rgb(0xa4, 0x7b, 0xff),
        Accent::Green => Color32::from_rgb(0x4a, 0xd6, 0x8f),
        Accent::Orange => Color32::from_rgb(0xff, 0x9d, 0x4d),
        Accent::Pink => Color32::from_rgb(0xff, 0x6f, 0xb5),
    }
}

pub fn palette(theme: ThemeMode, accent: Accent) -> Palette {
    let dark = theme != ThemeMode::Light;
    let a = accent_color(accent, dark);
    // Mono accent needs inverted foreground; coloured accents read on near-black.
    let on_accent = if accent == Accent::Mono {
        if dark {
            Color32::from_rgb(0x0b, 0x0b, 0x0b)
        } else {
            Color32::from_rgb(0xfa, 0xfa, 0xfa)
        }
    } else {
        Color32::from_rgb(0x0b, 0x0b, 0x0b)
    };

    match theme {
        ThemeMode::Dark => Palette {
            bg: Color32::from_rgb(0x08, 0x08, 0x08),
            panel: Color32::from_rgb(0x0e, 0x0e, 0x0e),
            card: Color32::from_rgb(0x16, 0x16, 0x16),
            well: Color32::from_rgb(0x1e, 0x1e, 0x1e),
            line: Color32::from_rgb(0x26, 0x26, 0x26),
            text: Color32::from_rgb(0xe8, 0xe8, 0xe8),
            dim: Color32::from_rgb(0x8c, 0x8c, 0x8c),
            faint: Color32::from_rgb(0x5a, 0x5a, 0x5a),
            accent: a,
            on_accent,
            good: Color32::from_rgb(0x5c, 0xd2, 0x9a),
            warn: Color32::from_rgb(0xe8, 0xb3, 0x4a),
            bad: Color32::from_rgb(0xff, 0x6b, 0x6b),
        },
        ThemeMode::Dim => Palette {
            bg: Color32::from_rgb(0x14, 0x15, 0x17),
            panel: Color32::from_rgb(0x1a, 0x1c, 0x1f),
            card: Color32::from_rgb(0x22, 0x25, 0x29),
            well: Color32::from_rgb(0x2b, 0x2f, 0x34),
            line: Color32::from_rgb(0x34, 0x39, 0x3f),
            text: Color32::from_rgb(0xe4, 0xe7, 0xea),
            dim: Color32::from_rgb(0x96, 0x9d, 0xa6),
            faint: Color32::from_rgb(0x66, 0x6d, 0x76),
            accent: a,
            on_accent,
            good: Color32::from_rgb(0x5c, 0xd2, 0x9a),
            warn: Color32::from_rgb(0xe0, 0xae, 0x52),
            bad: Color32::from_rgb(0xff, 0x7b, 0x7b),
        },
        ThemeMode::Light => Palette {
            bg: Color32::from_rgb(0xf7, 0xf7, 0xf7),
            panel: Color32::from_rgb(0xff, 0xff, 0xff),
            card: Color32::from_rgb(0xf1, 0xf1, 0xf1),
            well: Color32::from_rgb(0xe7, 0xe7, 0xe7),
            line: Color32::from_rgb(0xd8, 0xd8, 0xd8),
            text: Color32::from_rgb(0x16, 0x16, 0x16),
            dim: Color32::from_rgb(0x60, 0x60, 0x60),
            faint: Color32::from_rgb(0x90, 0x90, 0x90),
            accent: a,
            on_accent,
            good: Color32::from_rgb(0x1e, 0x8f, 0x5f),
            warn: Color32::from_rgb(0x9a, 0x6b, 0x0a),
            bad: Color32::from_rgb(0xc4, 0x3a, 0x3a),
        },
    }
}

/// Apply the palette to egui's global style. Everything is monospace on purpose.
pub fn apply(ctx: &egui::Context, p: &Palette, scale: f32) {
    let mut style = (*ctx.global_style()).clone();

    let mono = FontFamily::Monospace;
    style.text_styles = [
        (TextStyle::Heading, FontId::new(19.0, mono.clone())),
        (TextStyle::Body, FontId::new(14.0, mono.clone())),
        (TextStyle::Monospace, FontId::new(13.0, mono.clone())),
        (TextStyle::Button, FontId::new(14.0, mono.clone())),
        (TextStyle::Small, FontId::new(12.0, mono)),
    ]
    .into();

    let v = &mut style.visuals;
    v.dark_mode = p.text.r() > 0x80;
    v.override_text_color = Some(p.text);
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.well;
    v.faint_bg_color = p.card;
    v.window_stroke = Stroke::new(1.0_f32, p.line);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.selection.bg_fill = p.accent.linear_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0_f32, p.text);
    v.hyperlink_color = p.accent;

    for (w, fill) in [
        (&mut v.widgets.noninteractive, p.card),
        (&mut v.widgets.inactive, p.card),
        (&mut v.widgets.hovered, p.well),
        (&mut v.widgets.active, p.well),
        (&mut v.widgets.open, p.well),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0_f32, p.line);
        w.corner_radius = CornerRadius::same(10);
        w.fg_stroke = Stroke::new(1.0_f32, p.text);
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.dim);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);

    // Tooltips: the toasts' dark card, a thin line and a soft shadow, shown
    // after a short pause so they answer a question rather than flicker
    // past on the way to something else.
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if v.dark_mode { 110 } else { 40 }),
    };
    style.interaction.tooltip_delay = 0.35;
    style.spacing.tooltip_width = 320.0;
    style.spacing.menu_margin = egui::Margin::symmetric(12, 9);

    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.slider_width = 220.0;

    // Snag draws its own light or dark palette whatever the system says,
    // so both of egui's styles get it.
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
    // The interface scale is a zoom on top of the screen's own scaling.
    // Setting pixels per point instead divided by the screen's scaling,
    // which happened to come out right only while that was not known yet:
    // on a 150% screen Snag drew at two thirds of its size.
    ctx.set_zoom_factor(scale.clamp(0.75, 2.0));
}

// --- widgets ---------------------------------------------------------------

/// One pill. Selected pills invert: accent fill, accent-appropriate text.
/// Tell a screen reader what a hand painted widget is.
///
/// egui works this out for itself from the text of its own widgets, but these
/// are rectangles and glyphs drawn straight onto the canvas, so without this
/// they reach assistive software as unlabelled shapes.
fn announce(response: &Response, kind: egui::Role, enabled: bool, label: &str) {
    let label = label.to_string();
    response.widget_info(|| egui::WidgetInfo::labeled(kind, enabled, label.clone()));
}

/// The same, for something that is either on or off.
fn announce_selected(
    response: &Response,
    kind: egui::Role,
    enabled: bool,
    selected: bool,
    label: &str,
) {
    let label = label.to_string();
    response.widget_info(|| egui::WidgetInfo::selected(kind, enabled, selected, label.clone()));
}

/// How far a pill's text sits from its edge. Shared so that a label
/// introducing a row of pills can leave the same gap and keep the rhythm.
pub const PILL_PAD_X: f32 = 14.0;

/// The dim word in front of a row of pills ("quality", "take", "preset").
///
/// Pills carry their own padding, so text to text they sit a pill's padding
/// apart on each side. A bare label has none, which left the first pill
/// visibly tighter to its label than the pills were to each other. This puts
/// the missing padding back.
pub fn row_label(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(egui::RichText::new(text).size(12.0).color(p.dim));
    ui.add_space(PILL_PAD_X - ui.spacing().item_spacing.x);
}

pub fn pill(ui: &mut Ui, p: &Palette, text: &str, selected: bool, enabled: bool) -> Response {
    let font = FontId::new(14.0, FontFamily::Monospace);
    // Laid out without a colour of its own, so the colour can be decided
    // once the hover state is known and moved between two values.
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let padding = Vec2::new(PILL_PAD_X, 8.0);
    let size = galley.size() + padding * 2.0;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(size.x, size.y.max(30.0)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered() && enabled;
        let hover_t = motion::on_off(ui.ctx(), response.id.with("hover"), hovered, motion::HOVER);
        let select_t = motion::on_off(
            ui.ctx(),
            response.id.with("select"),
            selected,
            motion::SWITCH,
        );

        let fill = motion::mix(
            motion::mix(Color32::TRANSPARENT, p.well, hover_t),
            p.accent,
            select_t,
        );
        let text_color = if enabled {
            motion::mix(p.text, p.on_accent, select_t)
        } else {
            p.faint
        };
        // A pressed pill sinks a pixel, the cheapest way to make a click
        // feel like it landed on something.
        let rect = if response.is_pointer_button_down_on() {
            rect.shrink(1.0)
        } else {
            rect
        };
        ui.painter().rect_filled(rect, CornerRadius::same(9), fill);
        let pos = rect.center() - galley.size() * 0.5;
        ui.painter().galley(pos, galley, text_color);
    }

    announce_selected(&response, egui::Role::Button, enabled, selected, text);

    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A group of mutually exclusive pills, wrapping when the row runs out of width.
pub fn pill_group<T: PartialEq + Copy>(
    ui: &mut Ui,
    p: &Palette,
    value: &mut T,
    options: &[T],
    label: impl Fn(&T) -> &'static str,
) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(p.card)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            ui.horizontal_wrapped(|ui| {
                for opt in options {
                    if pill(ui, p, label(opt), *value == *opt, true).clicked() {
                        *value = *opt;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Like [`pill_group`], but always one row: when the pills are wider than the
/// space, the row scrolls sideways (the mouse wheel does it too) and fades out
/// at whichever edge has more behind it. For tabs, where a second row reads
/// as a second set of choices.
pub fn pill_strip<T: PartialEq + Copy>(
    ui: &mut Ui,
    p: &Palette,
    value: &mut T,
    options: &[T],
    label: impl Fn(&T) -> &'static str,
) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(p.card)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            let id = ui.scope_id().with("pill_strip");
            // Where a wheel turn last frame asked the row to be.
            let wanted: Option<f32> = ui.data_mut(|d| d.remove_temp(id.with("wanted")));
            let mut area = egui::ScrollArea::horizontal()
                .id_salt(id)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            if let Some(x) = wanted {
                area = area.horizontal_scroll_offset(x);
            }
            let out = area.show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.horizontal(|ui| {
                    for opt in options {
                        let selected = *value == *opt;
                        let r = pill(ui, p, label(opt), selected, true);
                        if r.clicked() {
                            *value = *opt;
                            changed = true;
                            r.scroll_to_me(Some(Align::Center));
                        }
                    }
                });
            });

            // A plain wheel turn moves a sideways-only row sideways: nobody
            // reaches for shift to scroll a row of tabs.
            let hovered = ui.rect_contains_pointer(out.inner_rect);
            let overflow = out.content_size.x - out.inner_rect.width();
            if hovered && overflow > 0.0 {
                let wheel = ui.input(|i| i.smooth_scroll_delta);
                if wheel.y != 0.0 && wheel.x == 0.0 {
                    let x = (out.state.clamped_offset().x - wheel.y).clamp(0.0, overflow);
                    ui.data_mut(|d| d.insert_temp(id.with("wanted"), x));
                    ui.ctx().request_repaint();
                }
            }

            // The fades: a strip of the frame's own colour, opaque at the
            // edge and clear inwards, over whichever side hides more pills.
            let rect = out.inner_rect;
            let x = out.state.clamped_offset().x;
            let fade = 36.0_f32.min(rect.width() * 0.25);
            let painter = ui.painter_at(rect);
            let strip = |from_left: bool| {
                let steps = 12;
                for i in 0..steps {
                    let t = i as f32 / steps as f32;
                    let w = fade / steps as f32;
                    let x0 = if from_left {
                        rect.left() + t * fade
                    } else {
                        rect.right() - (t * fade) - w
                    };
                    let band = Rect::from_min_size(
                        egui::pos2(x0, rect.top()),
                        Vec2::new(w + 0.5, rect.height()),
                    );
                    painter.rect_filled(band, CornerRadius::ZERO, p.card.gamma_multiply(1.0 - t));
                }
            };
            if x > 1.0 {
                strip(true);
            }
            if overflow - x > 1.0 {
                strip(false);
            }
        });
    changed
}

/// A flat rectangular button used for actions rather than choices.
pub fn action_button(
    ui: &mut Ui,
    p: &Palette,
    text: &str,
    primary: bool,
    enabled: bool,
) -> Response {
    let font = FontId::new(14.0, FontFamily::Monospace);
    // Measured first, painted later: the text colour depends on the hover state,
    // which is not known until the rect has been allocated.
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
    let size = Vec2::new(galley.size().x + 30.0, 34.0);
    let (rect, response) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered() && enabled;
        let hover_t = motion::on_off(ui.ctx(), response.id.with("hover"), hovered, motion::HOVER);
        let (fill, fg) = match (primary, enabled) {
            (_, false) => (p.card, p.faint),
            (true, true) => (
                motion::mix(p.accent, p.accent.linear_multiply(0.82), hover_t),
                p.on_accent,
            ),
            (false, true) => (motion::mix(p.card, p.well, hover_t), p.text),
        };
        let rect = if response.is_pointer_button_down_on() {
            rect.shrink(1.0)
        } else {
            rect
        };
        ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
        if !primary {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(10),
                Stroke::new(1.0_f32, p.line),
                egui::StrokeKind::Inside,
            );
        }
        ui.painter()
            .text(rect.center(), egui::Align2::CENTER_CENTER, text, font, fg);
    }

    announce(&response, egui::Role::Button, enabled, text);

    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// The sliding switch used for every boolean setting.
pub fn toggle(ui: &mut Ui, p: &Palette, on: &mut bool) -> Response {
    let size = Vec2::new(46.0, 26.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let t = motion::on_off(ui.ctx(), response.id, *on, motion::SWITCH);
        let track = motion::mix(p.well, p.accent, t);
        let radius = rect.height() * 0.5;
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius.round() as u8), track);
        if !*on {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(radius.round() as u8),
                Stroke::new(1.0_f32, p.line),
                egui::StrokeKind::Inside,
            );
        }
        let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        let knob_color = motion::mix(p.text, p.on_accent, t);
        ui.painter().circle_filled(
            egui::pos2(knob_x, rect.center().y),
            radius - 4.0,
            knob_color,
        );
    }

    announce_selected(&response, egui::Role::CheckBox, true, *on, "");

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A ticked box with a label after it, for lists where a switch per row
/// would be too heavy. The whole row is the click target.
pub fn checkbox(ui: &mut Ui, p: &Palette, on: &mut bool, label: &str) -> Response {
    let box_size = 16.0;
    let text = egui::RichText::new(label).size(12.5).color(p.text);
    let galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        ui.available_width() - box_size - 8.0,
        egui::TextStyle::Body,
    );
    let height = galley.size().y.max(box_size) + 6.0;
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let hover_t = motion::on_off(
            ui.ctx(),
            response.id.with("hover"),
            response.hovered(),
            motion::HOVER,
        );
        let tick_t = motion::on_off(ui.ctx(), response.id.with("tick"), *on, motion::HOVER);
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            motion::mix(Color32::TRANSPARENT, p.card, hover_t),
        );
        let box_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + box_size * 0.5 + 2.0, rect.center().y),
            Vec2::splat(box_size),
        );
        // The box fills and the tick draws itself on from the same run of
        // the animation, so ticking a row reads as one movement.
        ui.painter().rect_filled(
            box_rect,
            CornerRadius::same(4),
            motion::mix(Color32::TRANSPARENT, p.accent, tick_t),
        );
        if tick_t < 1.0 {
            ui.painter().rect_stroke(
                box_rect,
                CornerRadius::same(4),
                Stroke::new(1.0_f32, motion::mix(p.line, Color32::TRANSPARENT, tick_t)),
                egui::StrokeKind::Inside,
            );
        }
        if tick_t > 0.0 {
            let c = box_rect.center();
            let ink = p.on_accent.gamma_multiply(tick_t);
            let short = egui::pos2(c.x - 1.0, c.y + 3.0);
            ui.painter().line_segment(
                [egui::pos2(c.x - 4.0, c.y), short],
                Stroke::new(2.0_f32, ink),
            );
            ui.painter().line_segment(
                [short, egui::pos2(c.x + 4.5, c.y - 3.5)],
                Stroke::new(2.0_f32, ink),
            );
        }
        let text_pos = egui::pos2(
            box_rect.right() + 8.0,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, p.text);
    }

    announce_selected(&response, egui::Role::CheckBox, true, *on, label);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A labelled toggle row: title on the left, switch on the right, note beneath.
pub fn toggle_row(ui: &mut Ui, p: &Palette, title: &str, note: &str, on: &mut bool) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(p.card)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(title).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // The switch itself carries no text, so the row's title is
                    // the only thing that can name it out loud.
                    let switch = toggle(ui, p, on);
                    announce_selected(&switch, egui::Role::CheckBox, true, *on, title);
                    if switch.changed() {
                        changed = true;
                    }
                });
            });
        });
    if !note.is_empty() {
        note_text(ui, p, note);
    }
    changed
}

pub fn section_title(ui: &mut Ui, p: &Palette, title: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(title).size(17.0).color(p.text).strong());
    ui.add_space(4.0);
}

pub fn note_text(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add_space(2.0);
    ui.label(egui::RichText::new(text).size(12.0).color(p.dim));
    ui.add_space(8.0);
}

pub fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(p.card)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, add)
        .inner
}

/// The Snag mark, tinted with the current theme's text colour. The artwork is
/// white, so a multiply tint recolours it exactly.
pub fn logo(ui: &mut Ui, p: &Palette, size: f32, texture: Option<&egui::TextureHandle>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let Some(texture) = texture else {
        return;
    };
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        p.text,
    );
}

/// What a page shows when it has nothing to list: the mark in faint grey,
/// what is missing, how it gets filled, and a button that goes and does it.
/// Centred in the space left, so an empty page reads as empty on purpose
/// rather than as one that failed to load. Answers whether the button was
/// clicked.
pub fn empty_state(
    ui: &mut Ui,
    p: &Palette,
    texture: Option<&egui::TextureHandle>,
    title: &str,
    hint: &str,
    action: Option<&str>,
) -> bool {
    let mut clicked = false;
    // Roughly the block's own height, so centring it puts it in the middle.
    let block = if action.is_some() { 210.0 } else { 160.0 };
    let above = ((ui.available_height() - block) * 0.42).max(24.0);
    ui.add_space(above);
    ui.vertical_centered(|ui| {
        let size = 64.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        if let Some(texture) = texture {
            ui.painter().image(
                texture.id(),
                rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                p.faint.gamma_multiply(0.7),
            );
        }
        ui.add_space(14.0);
        ui.label(egui::RichText::new(title).size(15.0).color(p.text));
        ui.add_space(4.0);
        ui.label(egui::RichText::new(hint).size(12.0).color(p.dim));
        if let Some(action) = action {
            ui.add_space(18.0);
            clicked = action_button(ui, p, action, false, true).clicked();
        }
    });
    clicked
}

/// A grey stand-in for something still loading, with a soft light passing
/// over it. Every skeleton on screen shares one sweep, keyed on the clock, so
/// a card's blocks shimmer together rather than each on its own beat.
pub fn skeleton(ui: &mut Ui, p: &Palette, size: Vec2, radius: u8) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(radius), p.well);
        // The sweep travels across the whole window's width, so blocks
        // side by side are lit one after the other, like one light moving.
        let t = ui.input(|i| i.time) as f32;
        let screen = ui.ctx().content_rect();
        let span = screen.width() + 400.0;
        let centre = screen.left() - 200.0 + (t * 0.55).fract() * span;
        let half = 140.0;
        let steps = 16;
        for i in 0..steps {
            let a = i as f32 / steps as f32;
            let x0 = centre - half + a * half * 2.0;
            let w = half * 2.0 / steps as f32;
            // Brightest in the middle of the band, nothing at its edges.
            let strength = 1.0 - (a * 2.0 - 1.0).abs();
            let band = Rect::from_min_max(
                egui::pos2(x0, rect.top()),
                egui::pos2(x0 + w + 0.5, rect.bottom()),
            )
            .intersect(rect);
            if band.width() > 0.0 {
                painter.rect_filled(
                    band,
                    CornerRadius::ZERO,
                    p.line.gamma_multiply(0.55 * strength * strength),
                );
            }
        }
        // Rounded corners again over the band's square ends.
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius),
            Stroke::new(2.0_f32, p.card),
            egui::StrokeKind::Outside,
        );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
    response
}

/// What a badge is saying, which decides its colour.
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    /// A plain fact: grey on grey.
    Neutral,
    /// Something is happening now: grey, with a dot that breathes.
    Live,
    Good,
    Warn,
    Bad,
}

/// A small pill stating a status or a fact. Coloured only where colour
/// means something (done, failed, needs a look); everything else stays in
/// the theme's greys.
pub fn badge(ui: &mut Ui, p: &Palette, text: &str, tone: Tone) -> Response {
    let font = FontId::new(11.5, FontFamily::Monospace);
    let ink = match tone {
        Tone::Neutral => p.dim,
        Tone::Live => p.text,
        Tone::Good => p.good,
        Tone::Warn => p.warn,
        Tone::Bad => p.bad,
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let dot = if tone == Tone::Live { 12.0 } else { 0.0 };
    let size = Vec2::new(galley.size().x + 16.0 + dot, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let fill = match tone {
            Tone::Neutral | Tone::Live => p.well,
            _ => ink.gamma_multiply(0.14),
        };
        ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
        if tone == Tone::Live {
            let t = ui.input(|i| i.time) as f32;
            let pulse = 0.45 + 0.55 * ((t * 2.6).sin() * 0.5 + 0.5);
            ui.painter().circle_filled(
                egui::pos2(rect.left() + 11.0, rect.center().y),
                3.0,
                p.text.gamma_multiply(pulse),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        let pos = egui::pos2(
            rect.left() + 8.0 + dot,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(pos, galley, ink);
    }
    announce(&response, egui::Role::Label, true, text);
    response
}

/// A thin progress bar with the accent fill.
pub fn progress_bar(ui: &mut Ui, p: &Palette, fraction: f32, indeterminate: bool) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter()
        .rect_filled(rect, CornerRadius::same(3), p.well);

    if indeterminate {
        // A short bar sweeping back and forth while we have no percentage.
        let t = ui.input(|i| i.time) as f32;
        let span = rect.width() * 0.25;
        let travel = (rect.width() - span).max(0.0);
        let x = ((t * 0.6).sin() * 0.5 + 0.5) * travel;
        let bar = Rect::from_min_size(
            egui::pos2(rect.left() + x, rect.top()),
            Vec2::new(span, rect.height()),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(3), p.accent);
        ui.ctx().request_repaint();
    } else if fraction > 0.0 {
        // yt-dlp reports in jumps, and a bar that jumps looks like it is
        // struggling. This one is always on its way to the last number it
        // was given, which is prettier and no less honest: progress was an
        // estimate either way.
        let shown = motion::toward(
            ui.ctx(),
            ui.scope_id().with("progress"),
            fraction.clamp(0.0, 1.0),
            0.35,
        );
        if (shown - fraction).abs() > 0.001 {
            ui.ctx().request_repaint();
        }
        let bar = Rect::from_min_size(
            rect.min,
            Vec2::new(rect.width() * shown.clamp(0.0, 1.0), rect.height()),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(3), p.accent);
    }
}
