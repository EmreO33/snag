use eframe::egui;
use egui::{CornerRadius, Key, Vec2};

use crate::app::{PlaylistChoice, SnagApp, View};
use crate::jobs::JobState;
use crate::motion;
use crate::settings::Mode;
use crate::theme;
use crate::util;

/// yt-dlp keeps the canonical list, and it is far too long to mirror here.
const SUPPORTED_SITES_URL: &str = "https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md";

pub fn view(app: &mut SnagApp, ui: &mut egui::Ui) {
    crate::festive::snow(ui, &app.palette);
    // The page grew a playlist picker and a recent list under the link box,
    // either of which can run past the bottom of a small window.
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| page(app, ui));
}

fn page(app: &mut SnagApp, ui: &mut egui::Ui) {
    let p = app.palette;
    let logo = app.logo.clone();
    let full_width = ui.available_width();
    let box_width = full_width.min(660.0);

    // Sits above everything else, the way cobalt does it.
    ui.vertical_centered(|ui| {
        if theme::pill(ui, &p, "+ supported services", false, true)
            .on_hover_text(SUPPORTED_SITES_URL)
            .clicked()
        {
            ui.ctx()
                .open_url(egui::OpenUrl::new_tab(SUPPORTED_SITES_URL));
        }
    });

    ui.vertical_centered(|ui| {
        let top_gap = ((ui.available_height() - 420.0) * 0.32).max(10.0);
        ui.add_space(top_gap);

        theme::logo(ui, &p, 64.0, logo.as_ref());
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new("paste a link, pick what you want, done")
                .size(13.0)
                .color(p.dim),
        );
        ui.add_space(18.0);

        ui.allocate_ui_with_layout(
            Vec2::new(box_width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                // --- a link the user just copied --------------------------
                offered_link(app, ui, &p);

                // --- the link field ---------------------------------------
                let mut submit = false;
                // Known up front so the frame can be drawn focused: whether
                // the box has the cursor is only settled once it is drawn,
                // and last frame's answer is the one that is on screen.
                let link_id = egui::Id::unique("snag_link_box");
                let focused = ui.memory(|m| m.has_focus(link_id));
                let ring_t = crate::motion::on_off(
                    ui.ctx(),
                    link_id.with("ring"),
                    focused,
                    crate::motion::HOVER,
                );
                let field = egui::Frame::NONE
                    .fill(p.well)
                    .corner_radius(CornerRadius::same(12))
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        crate::motion::mix(p.line, p.dim, ring_t),
                    ))
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new("->").size(14.0).color(p.faint));
                            let edit = egui::TextEdit::singleline(&mut app.url_input)
                                .id(link_id)
                                .hint_text(
                                    egui::RichText::new("paste the link here").color(p.faint),
                                )
                                .text_color(p.text)
                                .font(egui::FontId::new(15.0, egui::FontFamily::Monospace))
                                // The padding lives in the frame: since egui 0.37 a
                                // text edit given its own frame ignores .margin().
                                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(6, 10)))
                                .desired_width(ui.available_width() - 8.0);
                            let r = ui.add(edit);
                            // The one box that matters most, and egui gives a
                            // text edit no name of its own, so a screen reader
                            // would otherwise land on an unlabelled field.
                            let typed = app.url_input.clone();
                            r.widget_info(|| {
                                let mut info = egui::WidgetInfo::labeled(
                                    egui::Role::TextInput,
                                    true,
                                    "link",
                                );
                                info.current_text_value = Some(typed.clone());
                                info
                            });
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                submit = true;
                            }
                        });
                    });
                // The focus ring: a soft halo just outside the border, in the
                // theme's own grey rather than a colour, so it reads as
                // "this is where you type" without changing the look.
                if ring_t > 0.0 {
                    ui.painter().rect_stroke(
                        field.response.rect.expand(2.5),
                        CornerRadius::same(14),
                        egui::Stroke::new(3.0_f32, p.dim.gamma_multiply(0.28 * ring_t)),
                        egui::StrokeKind::Outside,
                    );
                }

                ui.add_space(10.0);

                // Said here, before the download, rather than left for the
                // failure to explain afterwards.
                if app.downloads_would_vanish() {
                    ui.label(
                        egui::RichText::new(
                            "the download folder is not shared with the flatpak sandbox, so downloads there would be lost. pick another in settings > local processing.",
                        )
                        .size(12.0)
                        .color(p.warn),
                    );
                    ui.add_space(6.0);
                }

                if app.ffmpeg_missing() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(
                            egui::RichText::new(
                                "ffmpeg is not installed, so merging and converting will fail. install it from",
                            )
                            .size(12.0)
                            .color(p.warn),
                        );
                        if ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new("updates").size(12.0).color(p.accent),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            app.view = View::Updates;
                        }
                    });
                    ui.add_space(6.0);
                }

                // --- mode pills + actions ---------------------------------
                ui.horizontal(|ui| {
                    let mut mode = app.mode;
                    if theme::pill_group(ui, &p, &mut mode, Mode::ALL, |m| m.label()) {
                        app.mode = mode;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::action_button(ui, &p, "download", true, true)
                            .on_hover_text("add it to the queue. enter in the link box does the same")
                            .clicked() {
                            submit = true;
                        }
                        if theme::action_button(ui, &p, "paste", false, true)
                            .on_hover_text("put the link you copied into the box")
                            .clicked() {
                            match util::clipboard_text() {
                                Some(t) if !t.trim().is_empty() => {
                                    app.url_input = t.trim().to_string();
                                }
                                _ => app.toast("clipboard is empty", true),
                            }
                        }
                    });
                });

                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(app.mode.hint())
                        .size(12.0)
                        .color(p.faint),
                );

                // --- what file it becomes ---------------------------------
                format_row(app, ui, &p);

                // --- presets ----------------------------------------------
                presets(app, ui, &p);

                // --- what the link turned out to be ------------------------
                preview(app, ui, &p);

                if submit {
                    app.enqueue_current();
                }

                // --- what is happening right now --------------------------
                let recent: Vec<(String, JobState, f32)> = app
                    .jobs
                    .iter()
                    .rev()
                    .take(3)
                    .map(|j| (j.display_name(), j.state.clone(), j.fraction()))
                    .collect();

                if !recent.is_empty() {
                    ui.add_space(22.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("recent").size(12.0).color(p.faint));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Label::new(
                                        egui::RichText::new("open queue")
                                            .size(12.0)
                                            .color(p.accent),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                app.view = View::Queue;
                            }
                        });
                    });
                    ui.add_space(6.0);

                    for (name, state, frac) in recent {
                        theme::card(ui, &p, |ui| {
                            ui.horizontal(|ui| {
                                let short: String = name.chars().take(52).collect();
                                ui.label(egui::RichText::new(short).size(13.0).color(p.text));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let color = match state {
                                            JobState::Done => p.good,
                                            JobState::Failed(_) => p.bad,
                                            _ => p.dim,
                                        };
                                        ui.label(
                                            egui::RichText::new(state.label())
                                                .size(12.0)
                                                .color(color),
                                        );
                                    },
                                );
                            });
                            // Why it failed, not just that it did. This list is
                            // where a failure is first seen, and sending someone
                            // to another screen to find out what went wrong is how
                            // you end up being sent a photograph of the word
                            // "failed".
                            if let JobState::Failed(reason) = &state {
                                ui.add_space(4.0);
                                // The first line is the plain explanation;
                                // yt-dlp's own words follow it underneath.
                                let short: String = reason
                                    .lines()
                                    .next()
                                    .unwrap_or_default()
                                    .chars()
                                    .take(96)
                                    .collect();
                                ui.label(egui::RichText::new(short).size(11.0).color(p.dim));
                            }
                            if state.is_active() {
                                ui.add_space(6.0);
                                theme::progress_bar(ui, &p, frac, frac <= 0.0);
                            }
                        });
                        ui.add_space(6.0);
                    }
                }
            },
        );
    });
}

/// The card under the link box: what this link is, and the choices that only
/// make sense once we know.
fn preview(app: &mut SnagApp, ui: &mut egui::Ui, p: &theme::Palette) {
    match &app.probe {
        crate::probe::ProbeState::Working => {
            // The shape of the card that is coming, so the page does not jump
            // when it arrives, and so the wait looks like loading rather
            // than like nothing happening.
            ui.add_space(12.0);
            let card = theme::card(ui, p, |ui| {
                // As wide as the real card will be, so nothing moves sideways.
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    theme::skeleton(ui, p, egui::Vec2::new(121.0, 68.0), 6);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.add_space(6.0);
                        let w = ui.available_width();
                        theme::skeleton(ui, p, egui::Vec2::new((w * 0.62).min(380.0), 14.0), 4);
                        ui.add_space(10.0);
                        theme::skeleton(ui, p, egui::Vec2::new((w * 0.34).min(200.0), 10.0), 4);
                    });
                });
                ui.response()
            });
            card.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Label, true, "checking the link")
            });
        }
        crate::probe::ProbeState::Failed(e) => {
            ui.add_space(12.0);
            // Only the first line: the rest is yt-dlp's own wording, which
            // belongs in the job log rather than under the link box.
            let first: String = e
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(140)
                .collect();
            ui.label(egui::RichText::new(first).size(12.0).color(p.bad));
        }
        _ => {}
    }

    let Some(probe) = app.current_probe().cloned() else {
        return;
    };

    let thumbnail = app.thumbnail.clone();

    // Keyed on the link, so each new answer fades up rather than the card
    // flicking from one video's details to another's.
    let arrived = motion::on_off(
        ui.ctx(),
        egui::Id::unique(("preview", probe.url.as_str())),
        true,
        motion::ENTER,
    );

    ui.add_space(12.0);
    ui.set_opacity(arrived);
    theme::card(ui, p, |ui| {
        ui.horizontal(|ui| {
            // The preview image, when the site had one and it arrived.
            if let Some((_, texture)) = &thumbnail {
                let height = 68.0;
                let aspect = {
                    let [w, h] = texture.size();
                    if h > 0 {
                        w as f32 / h as f32
                    } else {
                        16.0 / 9.0
                    }
                };
                let size = egui::Vec2::new(height * aspect, height);
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                if ui.is_rect_visible(rect) {
                    // The picture arrives seconds after the card, from the
                    // network, so it gets a fade of its own.
                    let shown = motion::on_off(
                        ui.ctx(),
                        egui::Id::unique(("thumb", texture.id())),
                        true,
                        motion::ENTER,
                    );
                    ui.painter().image(
                        texture.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE.gamma_multiply(shown),
                    );
                }
                ui.add_space(10.0);
            }

            ui.vertical(|ui| {
                let title = if probe.title.is_empty() {
                    "untitled".to_string()
                } else {
                    probe.title.clone()
                };
                let short: String = title.chars().take(58).collect();
                ui.label(egui::RichText::new(short).size(14.0).color(p.text));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let mut facts: Vec<String> = Vec::new();
                    if let Some(u) = &probe.uploader {
                        facts.push(u.chars().take(28).collect());
                    }
                    if let Some(d) = probe.duration_label() {
                        facts.push(d);
                    }
                    if probe.live {
                        facts.push("live".to_string());
                    }
                    if let Some(n) = probe.playlist_items.filter(|n| *n > 1) {
                        facts.push(format!("playlist, {n} items"));
                    }
                    ui.label(
                        egui::RichText::new(facts.join("  ·  "))
                            .size(12.0)
                            .color(p.dim),
                    );
                });
            });
        });

        // A playlist link would otherwise quietly download one item, which is
        // rarely what someone pasting a playlist wants.
        if probe.is_playlist() {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                theme::row_label(ui, p, "take");
                let mut choice = app.playlist_choice;
                if theme::pill(ui, p, "just this one", choice == PlaylistChoice::One, true)
                    .clicked()
                {
                    choice = PlaylistChoice::One;
                }
                let count = probe.playlist_items.unwrap_or(0);
                if theme::pill(
                    ui,
                    p,
                    &format!("all {count}"),
                    choice == PlaylistChoice::All,
                    true,
                )
                .clicked()
                {
                    choice = PlaylistChoice::All;
                }
                // Picking needs the items, which a listing that only counted
                // them cannot offer.
                let can_pick = !probe.entries.is_empty();
                let picked = app.playlist_picks.len();
                let label = if choice == PlaylistChoice::Pick && picked > 0 {
                    format!("pick ({picked})")
                } else {
                    "pick".to_string()
                };
                if theme::pill(ui, p, &label, choice == PlaylistChoice::Pick, can_pick)
                    .on_disabled_hover_text(
                        "this site listed how many items there are, but not which",
                    )
                    .clicked()
                {
                    choice = PlaylistChoice::Pick;
                }
                app.playlist_choice = choice;
            });

            if app.playlist_choice == PlaylistChoice::Pick {
                ui.add_space(8.0);
                playlist_picker(app, ui, p, &probe.entries);
            }
        }

        // Only offer qualities the site actually has.
        if !probe.heights.is_empty() && app.mode != Mode::Audio {
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                theme::row_label(ui, p, "quality");
                let mut chosen = app.height_override;
                if theme::pill(ui, p, "from settings", chosen.is_none(), true).clicked() {
                    chosen = None;
                }
                for h in probe.heights.iter().take(6) {
                    let label = format!("{h}p");
                    if theme::pill(ui, p, &label, chosen == Some(*h), true).clicked() {
                        chosen = Some(*h);
                    }
                }
                app.height_override = chosen;
            });
        }
    });
}

/// The file type for the next download, picked here rather than in the
/// settings, so an mp3 today does not mean changing what every download is.
///
/// Shown before a link is checked, because the format depends on nothing the
/// site says: every site's video can be put in any of these containers, and
/// every site's audio converted to any of these formats.
fn format_row(app: &mut SnagApp, ui: &mut egui::Ui, p: &theme::Palette) {
    use crate::settings::{AudioFormat, Container};

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        theme::row_label(ui, p, "format");

        // "from settings" says what that is, so nobody has to go and look.
        if app.mode == Mode::Audio {
            let from = app.settings.audio.format.label();
            let mut chosen = app.audio_format_override;
            if theme::pill(
                ui,
                p,
                &format!("from settings ({from})"),
                chosen.is_none(),
                true,
            )
            .clicked()
            {
                chosen = None;
            }
            for f in AudioFormat::ALL {
                if theme::pill(ui, p, f.label(), chosen == Some(*f), true)
                    .on_hover_text(audio_hint(*f))
                    .clicked()
                {
                    chosen = Some(*f);
                }
            }
            app.audio_format_override = chosen;
        } else {
            let v = &app.settings.video;
            let from = v.container.resolve(v.container.fitting_codec(v.codec));
            let mut chosen = app.container_override;
            if theme::pill(
                ui,
                p,
                &format!("from settings ({from})"),
                chosen.is_none(),
                true,
            )
            .clicked()
            {
                chosen = None;
            }
            for c in Container::ALL.iter().filter(|c| **c != Container::Auto) {
                if theme::pill(ui, p, c.label(), chosen == Some(*c), true)
                    .on_hover_text(container_hint(*c))
                    .clicked()
                {
                    chosen = Some(*c);
                }
            }
            app.container_override = chosen;
        }
    });
}

fn container_hint(c: crate::settings::Container) -> &'static str {
    use crate::settings::Container;
    match c {
        Container::Mp4 => "plays everywhere: phones, editors, every browser",
        Container::Webm => {
            "open format, plays in browsers. downloads vp9 or av1, and cannot carry a thumbnail"
        }
        Container::Mkv => "holds anything, best for keeping every track. not every editor opens it",
        Container::Mov => "for apple devices and final cut. downloads h264",
        Container::Auto => "",
    }
}

fn audio_hint(f: crate::settings::AudioFormat) -> &'static str {
    use crate::settings::AudioFormat;
    match f {
        AudioFormat::Best => "whatever the site has, kept as it is. no conversion, no quality loss",
        AudioFormat::Mp3 => "plays on anything ever made",
        AudioFormat::M4a => "aac, what apple devices and most phones prefer",
        AudioFormat::Ogg => "vorbis, open and small",
        AudioFormat::Opus => "the best quality for the size, not every player has it",
        AudioFormat::Flac => "lossless, so a large file. it keeps what the site sent, it cannot add back what the site took out",
        AudioFormat::Wav => "uncompressed, for editing. very large, and cannot carry a thumbnail",
    }
}

/// The saved shapes, and the button that saves another one.
///
/// A preset is not a per-download override: picking one sets the settings it
/// covers, so what you see on the settings screen is always what the next
/// download will be. That is the whole trick to it being understandable.
fn presets(app: &mut SnagApp, ui: &mut egui::Ui, p: &theme::Palette) {
    let presets = app.settings.presets.clone();
    let active = app.active_preset_name();

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        theme::row_label(ui, p, "preset");

        let mut apply = None;
        for (i, preset) in presets.iter().enumerate() {
            let name = preset.tidy_name();
            let selected = active.as_deref() == Some(name.as_str());
            if theme::pill(ui, p, &name, selected, true)
                .on_hover_text(preset_summary(preset))
                .clicked()
            {
                apply = Some(i);
            }
        }
        if let Some(i) = apply {
            app.apply_preset(i);
            app.mark_dirty();
        }

        // Saving is only offered when there is something new to save.
        if active.is_none()
            && theme::pill(ui, p, "+ save these settings", false, true)
                .on_hover_text("keep the current mode, quality and extras under a name")
                .clicked()
        {
            app.save_preset();
            app.mark_dirty();
        }
    });
}

/// What a preset would do, in one line, for the tooltip.
pub fn preset_summary(preset: &crate::settings::Preset) -> String {
    let mut parts = vec![preset.mode.label().to_string()];
    match preset.mode {
        crate::settings::Mode::Audio => {
            parts.push(preset.audio.format.label().to_string());
            parts.push(preset.audio.bitrate.label().to_string());
        }
        _ => {
            parts.push(preset.video.quality.label().to_string());
            parts.push(preset.video.codec.label().to_string());
        }
    }
    if preset.metadata.write_subtitle_files {
        parts.push("subtitles".to_string());
    }
    if preset.metadata.split_chapters {
        parts.push("split by chapter".to_string());
    }
    if !preset.download_dir.trim().is_empty() {
        parts.push(preset.download_dir.trim().to_string());
    }
    parts.join(", ")
}

/// The playlist's items with a box each, for taking some and not others.
fn playlist_picker(
    app: &mut SnagApp,
    ui: &mut egui::Ui,
    p: &theme::Palette,
    entries: &[crate::probe::Entry],
) {
    ui.horizontal(|ui| {
        let picked = app.playlist_picks.len();
        ui.label(
            egui::RichText::new(format!("{picked} of {} picked", entries.len()))
                .size(12.0)
                .color(p.dim),
        );
        if theme::pill(ui, p, "all", false, picked < entries.len()).clicked() {
            app.playlist_picks = entries.iter().map(|e| e.index).collect();
        }
        if theme::pill(ui, p, "none", false, picked > 0).clicked() {
            app.playlist_picks.clear();
        }
    });
    ui.add_space(4.0);

    // Tall enough for a handful, scrolling for a hundred, and never so tall
    // that the download button leaves the screen.
    egui::Frame::NONE
        .fill(p.well)
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(6, 4))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for entry in entries {
                        let mut on = app.playlist_picks.contains(&entry.index);
                        let title = if entry.title.is_empty() {
                            format!("item {}", entry.index)
                        } else {
                            entry.title.clone()
                        };
                        let mut label = format!("{}.  {}", entry.index, title);
                        if let Some(d) = entry.duration_label() {
                            label.push_str(&format!("   {d}"));
                        }
                        if theme::checkbox(ui, p, &mut on, &label).changed() {
                            if on {
                                app.playlist_picks.insert(entry.index);
                            } else {
                                app.playlist_picks.remove(&entry.index);
                            }
                        }
                    }
                });
        });
}

/// The strip that appears when clipboard watching spots a link. Deliberately
/// an offer rather than an action: copying a link is not the same as asking
/// for it to be downloaded.
fn offered_link(app: &mut SnagApp, ui: &mut egui::Ui, p: &theme::Palette) {
    let Some(url) = app.offered_link.clone() else {
        return;
    };
    let ctx = ui.ctx().clone();

    egui::Frame::NONE
        .fill(p.card)
        .corner_radius(CornerRadius::same(12))
        .stroke(egui::Stroke::new(1.0_f32, p.accent))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("you copied a link")
                            .size(13.0)
                            .color(p.text),
                    );
                    let short: String = url.chars().take(58).collect();
                    ui.label(egui::RichText::new(short).size(11.0).color(p.dim));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::pill(ui, p, "dismiss", false, true).clicked() {
                        app.offered_link = None;
                    }
                    if theme::action_button(ui, p, "use it", true, true).clicked() {
                        app.accept_offered_link(&ctx);
                    }
                });
            });
        });
    ui.add_space(12.0);
}
