pub mod about;
pub mod history_view;
pub mod home;
pub mod queue;
pub mod remux_view;
pub mod settings_view;
pub mod setup;
pub mod updates_view;

use eframe::egui;
use egui::{Color32, CornerRadius, FontFamily, FontId, Sense, Stroke, Vec2};

use crate::app::{SnagApp, View};
use crate::jobs::JobState;
use crate::motion;
use crate::theme::Palette;
use crate::updater::UpdateState;

/// A full-width nav entry in the left rail.
fn nav_item(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    badge: Option<String>,
    selected: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());

    // Painted by hand, so it has to introduce itself. The badge belongs in the
    // name: "queue, 3" is the entire point of the badge being there.
    let spoken = match &badge {
        Some(b) => format!("{label}, {b}"),
        None => label.to_string(),
    };
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, spoken.clone())
    });

    if ui.is_rect_visible(rect) {
        let hover_t = motion::on_off(
            ui.ctx(),
            response.id.with("hover"),
            response.hovered(),
            motion::HOVER,
        );
        let select_t = motion::on_off(
            ui.ctx(),
            response.id.with("select"),
            selected,
            motion::SWITCH,
        );
        let fill = motion::mix(
            motion::mix(Color32::TRANSPARENT, p.panel, hover_t),
            p.card,
            select_t,
        );
        ui.painter().rect_filled(rect, CornerRadius::same(9), fill);

        // The accent mark that says which screen you are on is not drawn
        // here: there is one of it for the whole rail, and it slides. See
        // `sidebar`.

        let color = motion::mix(p.dim, p.text, select_t);
        ui.painter().text(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::new(14.0, FontFamily::Monospace),
            color,
        );

        if let Some(b) = badge {
            let font = FontId::new(11.0, FontFamily::Monospace);
            let galley = ui.painter().layout_no_wrap(b, font, p.on_accent);
            let pill = egui::Rect::from_center_size(
                egui::pos2(rect.right() - 8.0 - galley.size().x * 0.5, rect.center().y),
                Vec2::new(galley.size().x + 12.0, 18.0),
            );
            ui.painter()
                .rect_filled(pill, CornerRadius::same(9), p.accent);
            ui.painter()
                .galley(pill.center() - galley.size() * 0.5, galley, p.on_accent);
        }
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn sidebar(app: &mut SnagApp, ui: &mut egui::Ui) {
    let p = app.palette;

    egui::Panel::left("snag_nav")
        .exact_size(148.0)
        .resizable(false)
        .frame(
            egui::Frame::NONE
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(10, 16)),
        )
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                crate::theme::logo(ui, &p, 36.0, app.logo.as_ref());
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("snag")
                        .size(16.0)
                        .color(p.text)
                        .strong(),
                );
            });
            ui.add_space(16.0);

            let active = app.active_job_count();
            let queued = app
                .jobs
                .iter()
                .filter(|j| j.state == JobState::Queued)
                .count();
            let pending = active + queued;

            ui.spacing_mut().item_spacing.y = 4.0;

            // Where the accent mark should be: the row of the screen you are
            // on. Collected while the rows are drawn and used afterwards.
            let mut mark: Option<egui::Rect> = None;
            let mut item = |ui: &mut egui::Ui, label: &str, badge, view: View, current: View| {
                let response = nav_item(ui, &p, label, badge, current == view);
                if current == view {
                    mark = Some(response.rect);
                }
                response.clicked()
            };

            let current = app.view;
            if item(ui, "save", None, View::Home, current) {
                app.view = View::Home;
            }
            let badge = (pending > 0).then(|| pending.to_string());
            if item(ui, "queue", badge, View::Queue, current) {
                app.view = View::Queue;
            }
            if item(ui, "remux", None, View::Remux, current) {
                app.view = View::Remux;
            }
            if item(ui, "history", None, View::History, current) {
                app.view = View::History;
            }

            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add_space(4.0);
                if item(ui, "about", None, View::About, current) {
                    app.view = View::About;
                }
                let update_badge = matches!(app.update_state, UpdateState::Available { .. })
                    .then(|| "!".to_string());
                if item(ui, "updates", update_badge, View::Updates, current) {
                    app.view = View::Updates;
                }
                if item(ui, "settings", None, View::Settings, current) {
                    app.view = View::Settings;
                }
            });

            // One mark for the whole rail, which travels to the row you
            // picked instead of blinking out of one row and into another.
            // Painted last so it sits on top of the row fills.
            if let Some(rect) = mark {
                let y = motion::toward(
                    ui.ctx(),
                    egui::Id::unique("nav_mark_y"),
                    rect.center().y,
                    motion::SWITCH,
                );
                if (y - rect.center().y).abs() > 0.5 {
                    ui.ctx().request_repaint();
                }
                let bar = egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 4.5, y),
                    Vec2::new(3.0, 14.0),
                );
                ui.painter()
                    .rect_filled(bar, CornerRadius::same(2), p.accent);
            }
        });
}

/// How tall the status bar along the bottom is. Shared with the toasts, which
/// sit just above it.
const STATUS_BAR_HEIGHT: f32 = 48.0;

pub fn status_bar(app: &mut SnagApp, ui: &mut egui::Ui) {
    let p = app.palette;

    egui::Panel::bottom("snag_status")
        .exact_size(STATUS_BAR_HEIGHT)
        .frame(
            egui::Frame::NONE
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(22, 15)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let active = app.active_job_count();
                let text = if active > 0 {
                    format!("{active} running")
                } else {
                    "idle".to_string()
                };
                ui.label(egui::RichText::new(text).size(12.0).color(p.faint));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // A missing ffmpeg is worth a permanent word in the corner,
                    // since it breaks the last step of nearly every download.
                    if app.ffmpeg_missing()
                        && ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new("ffmpeg: not found").size(12.0).color(p.bad),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_text("merging, converting, remuxing and clipping all need it. click to install.")
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                    {
                        app.view = View::Updates;
                    }
                    let v = if app.ytdlp_version.is_empty() {
                        "yt-dlp: not found".to_string()
                    } else {
                        format!("yt-dlp {}", app.ytdlp_version)
                    };
                    let color = if app.ytdlp_version.is_empty() {
                        p.bad
                    } else if matches!(app.update_state, UpdateState::Available { .. }) {
                        p.accent
                    } else {
                        p.faint
                    };
                    if ui
                        .add(
                            egui::Label::new(egui::RichText::new(v).size(12.0).color(color))
                                .sense(Sense::click()),
                        )
                        .on_hover_text("open the updates screen")
                        .clicked()
                    {
                        app.view = View::Updates;
                    }
                });
            });
        });
}

/// Page heading shared by every screen.
pub fn page_header(ui: &mut egui::Ui, p: &Palette, title: &str, subtitle: &str) {
    ui.label(egui::RichText::new(title).size(22.0).color(p.text).strong());
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(subtitle).size(12.0).color(p.dim));
    }
    ui.add_space(14.0);
}

/// A single-line text field styled to match the rest of the surface.
/// A text box, named by `hint` for anything reading the screen aloud.
///
/// egui gives a text edit no name of its own, so without this a screen reader
/// announces an empty edit box and leaves you to guess what belongs in it.
/// The hint is already the plain description of what goes here.
pub fn text_field(
    ui: &mut egui::Ui,
    p: &Palette,
    value: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    let edit = egui::TextEdit::singleline(value)
        .hint_text(egui::RichText::new(hint).color(p.faint))
        .text_color(p.text)
        .font(FontId::new(14.0, FontFamily::Monospace))
        .margin(egui::Margin::symmetric(12, 9))
        .desired_width(width);

    let before = ui.visuals().clone();
    ui.visuals_mut().extreme_bg_color = p.well;
    ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.line);
    ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.line);
    ui.visuals_mut().widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(10);
    ui.visuals_mut().widgets.hovered.corner_radius = CornerRadius::same(10);
    ui.visuals_mut().widgets.active.corner_radius = CornerRadius::same(10);
    let r = ui.add(edit);
    *ui.visuals_mut() = before;

    let (name, spoken) = (hint.to_string(), value.clone());
    r.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::TextInput, true, name.clone());
        // Keep what is typed as the value, so it is read back as well as named.
        info.current_text_value = Some(spoken.clone());
        info
    });
    r
}

/// A labelled text field row used throughout settings.
pub fn field_row(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    value: &mut String,
    hint: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(13.0).color(p.dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let w = (ui.available_width() - 8.0).clamp(120.0, 360.0);
            // Named by the row's own label rather than the hint: "subtitle
            // languages" says more than "en,en-orig".
            let field = text_field(ui, p, value, hint, w);
            let spoken = (label.to_string(), value.clone());
            field.widget_info(|| {
                let mut info =
                    egui::WidgetInfo::labeled(egui::Role::TextInput, true, spoken.0.clone());
                info.current_text_value = Some(spoken.1.clone());
                info
            });
            if field.changed() {
                changed = true;
            }
        });
    });
    changed
}

/// A labelled integer field with plus/minus stepping.
pub fn number_row(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(13.0).color(p.dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::theme::pill(ui, p, "+", false, *value < *range.end()).clicked() {
                *value = (*value + 1).min(*range.end());
                changed = true;
            }
            ui.label(
                egui::RichText::new(format!("{value:>3}"))
                    .size(14.0)
                    .color(p.text),
            );
            if crate::theme::pill(ui, p, "-", false, *value > *range.start()).clicked() {
                *value = value.saturating_sub(1).max(*range.start());
                changed = true;
            }
        });
    });
    changed
}

/// How long a toast stays: long enough to read twice, longer for a problem.
fn toast_life(bad: bool) -> f32 {
    if bad {
        8.0
    } else {
        5.0
    }
}

/// The messages in the bottom right corner, Sonner style: small cards that
/// rise into place, stack (newest at the bottom), stay while the pointer is
/// on them, and fade away on their own or when closed.
pub fn toasts(app: &mut SnagApp, ctx: &egui::Context) {
    let p = app.palette;
    let now = std::time::Instant::now();
    const FADE: f32 = 0.22;
    const SHOWN: usize = 3;

    // Time up, or pushed out by newer ones: start leaving.
    let count = app.toasts.len();
    for (i, t) in app.toasts.iter_mut().enumerate() {
        let too_many = count - i > SHOWN;
        if t.leaving.is_none() && (too_many || t.at.elapsed().as_secs_f32() > toast_life(t.bad)) {
            t.leaving = Some(now);
        }
    }
    app.toasts
        .retain(|t| t.leaving.is_none_or(|l| l.elapsed().as_secs_f32() < FADE));
    if app.toasts.is_empty() {
        return;
    }

    let screen = ctx.content_rect();
    let width = 340.0_f32.min(screen.width() - 32.0);
    // Above the status bar, inset from the corner like the page's margins.
    let mut bottom = screen.bottom() - STATUS_BAR_HEIGHT - 16.0;
    let mut hovered_any = false;
    let mut close: Option<u64> = None;

    for t in app.toasts.iter().rev() {
        let arriving = motion::ramp(t.at.elapsed().as_secs_f32(), motion::ENTER);
        let leaving = t
            .leaving
            .map(|l| 1.0 - (l.elapsed().as_secs_f32() / FADE).clamp(0.0, 1.0))
            .unwrap_or(1.0);
        let alpha = (arriving * leaving).clamp(0.0, 1.0);
        // Rises the last few pixels as it appears.
        let lift = (1.0 - arriving) * 10.0;

        let font = egui::FontId::new(12.5, egui::FontFamily::Monospace);
        let wrap = width - 28.0 - 34.0;
        let galley = ctx.fonts_mut(|f| f.layout(t.text.clone(), font, p.text, wrap));
        let height = galley.size().y + 24.0;
        let rect = egui::Rect::from_min_size(
            egui::pos2(screen.right() - 16.0 - width, bottom - height + lift),
            Vec2::new(width, height),
        );
        bottom -= height + 8.0;

        egui::Area::new(egui::Id::unique(("snag_toast", t.id)))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_opacity(alpha);
                let (r, resp) = ui.allocate_exact_size(rect.size(), Sense::hover());
                let painter = ui.painter();
                // A soft shadow, then the card itself.
                painter.rect_filled(
                    r.translate(Vec2::new(0.0, 4.0)).expand(2.0),
                    CornerRadius::same(14),
                    egui::Color32::from_black_alpha(70),
                );
                painter.rect_filled(r, CornerRadius::same(12), p.panel);
                painter.rect_stroke(
                    r,
                    CornerRadius::same(12),
                    egui::Stroke::new(1.0_f32, p.line),
                    egui::StrokeKind::Inside,
                );
                let dot = if t.bad { p.bad } else { p.good };
                painter.circle_filled(egui::pos2(r.left() + 16.0, r.top() + 19.0), 3.5, dot);
                painter.galley(egui::pos2(r.left() + 28.0, r.top() + 12.0), galley, p.text);

                // The close mark shows while the pointer is on the card.
                let x_rect = egui::Rect::from_center_size(
                    egui::pos2(r.right() - 18.0, r.top() + 19.0),
                    Vec2::splat(20.0),
                );
                let x = ui.interact(
                    x_rect,
                    egui::Id::unique(("snag_toast_close", t.id)),
                    Sense::click(),
                );
                if resp.hovered() || x.hovered() {
                    hovered_any = true;
                    let c = if x.hovered() { p.text } else { p.dim };
                    let m = x_rect.center();
                    let s = 4.0;
                    let stroke = egui::Stroke::new(1.5_f32, c);
                    painter.line_segment([m - Vec2::splat(s), m + Vec2::splat(s)], stroke);
                    painter.line_segment([m + Vec2::new(-s, s), m + Vec2::new(s, -s)], stroke);
                }
                if x.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    close = Some(t.id);
                }
                let text = t.text.clone();
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Label, true, text.clone())
                });
            });
    }

    if let Some(id) = close {
        if let Some(t) = app.toasts.iter_mut().find(|t| t.id == id) {
            t.leaving.get_or_insert(now);
        }
    }
    // Reading one: the clock stops for all of them, as Sonner does.
    if hovered_any {
        for t in app.toasts.iter_mut().filter(|t| t.leaving.is_none()) {
            let life = toast_life(t.bad) - 0.5;
            if t.at.elapsed().as_secs_f32() > life {
                t.at = now - std::time::Duration::from_secs_f32(life);
            }
        }
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(16));
}

/// The question in front of everything, when something that cannot be
/// undone has been asked for: the page dims, a card asks, and nothing else
/// can be clicked until it is answered. Escape, or a click on the dimmed
/// page, is "no".
pub fn confirm_dialog(app: &mut SnagApp, ctx: &egui::Context) {
    let Some(ask) = &app.confirm else {
        return;
    };
    let p = app.palette;
    let shown = motion::ramp(ask.at.elapsed().as_secs_f32(), motion::ENTER);
    if shown < 1.0 {
        ctx.request_repaint();
    }
    let screen = ctx.content_rect();
    let mut answer: Option<bool> = None;

    // The dimmed page, which also swallows every click meant for it.
    let backdrop = egui::Area::new(egui::Id::unique("snag_confirm_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_black_alpha((150.0 * shown) as u8),
            );
            resp
        });
    if backdrop.inner.clicked() {
        answer = Some(false);
    }

    let width = 420.0_f32.min(screen.width() - 48.0);
    let title = ask.title.clone();
    let body = ask.body.clone();
    let yes = ask.yes;
    // On the layer above the backdrop, so a click on the card stays on it.
    egui::Area::new(egui::Id::unique("snag_confirm_card"))
        .order(egui::Order::Tooltip)
        .anchor(
            egui::Align2::CENTER_CENTER,
            Vec2::new(0.0, (1.0 - shown) * 8.0),
        )
        .show(ctx, |ui| {
            ui.set_opacity(shown);
            egui::Frame::NONE
                .fill(p.panel)
                .stroke(Stroke::new(1.0_f32, p.line))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(egui::Margin::same(22))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 28,
                    spread: 0,
                    color: Color32::from_black_alpha(110),
                })
                .show(ui, |ui| {
                    ui.set_width(width - 44.0);
                    ui.label(egui::RichText::new(&title).size(16.0).color(p.text));
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(&body).size(12.5).color(p.dim));
                    ui.add_space(20.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if danger_button(ui, &p, yes).clicked() {
                            answer = Some(true);
                        }
                        ui.add_space(4.0);
                        if crate::theme::action_button(ui, &p, "keep", false, true).clicked() {
                            answer = Some(false);
                        }
                    });
                });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        answer = Some(false);
    }

    match answer {
        Some(true) => {
            if let Some(ask) = app.confirm.take() {
                app.confirmed(ask.what);
            }
        }
        Some(false) => app.confirm = None,
        None => {}
    }
}

/// The button that does the thing that cannot be undone: outlined in the
/// theme's red, filled with it only while the pointer is on it, so it is
/// clearly the serious one without shouting.
fn danger_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> egui::Response {
    let font = FontId::new(14.0, FontFamily::Monospace);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 30.0, 34.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let t = motion::on_off(
            ui.ctx(),
            response.id.with("hover"),
            response.hovered(),
            motion::HOVER,
        );
        let rect = if response.is_pointer_button_down_on() {
            rect.shrink(1.0)
        } else {
            rect
        };
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(10),
            p.bad.gamma_multiply(0.12 + 0.88 * t),
        );
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, p.bad.gamma_multiply(0.7)),
            egui::StrokeKind::Inside,
        );
        let ink = motion::mix(p.bad, p.bg, t);
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, ink);
    }
    let label = text.to_string();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
