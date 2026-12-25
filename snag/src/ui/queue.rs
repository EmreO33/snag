use eframe::egui;

use crate::app::SnagApp;
use crate::jobs::{Job, JobState};
use crate::theme;
use crate::util;

enum Action {
    Cancel(u64),
    ResumeAll,
    Retry(u64),
    Remove(u64),
    ToggleLog(u64),
    Reveal(std::path::PathBuf),
    Open(std::path::PathBuf),
    Clip(std::path::PathBuf),
    CopyDetails(u64),
    CopyUrl(String),
}

pub fn view(app: &mut SnagApp, ui: &mut egui::Ui) {
    let p = app.palette;
    let compact = app.settings.appearance.compact_queue;

    ui.horizontal(|ui| {
        super::page_header(ui, &p, "queue", "");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            // Interrupted jobs are terminal in the sense that nothing is
            // happening to them, but they are not finished, and clearing
            // finished work should not quietly throw them away.
            let has_finished = app
                .jobs
                .iter()
                .any(|j| j.state.is_terminal() && !j.state.is_resumable());
            if theme::action_button(ui, &p, "clear finished", false, has_finished).clicked() {
                app.jobs
                    .retain(|j| !j.state.is_terminal() || j.state.is_resumable());
            }
            let has_active = app.jobs.iter().any(|j| !j.state.is_terminal());
            if theme::action_button(ui, &p, "cancel all", false, has_active).clicked() {
                let n = app.jobs.iter().filter(|j| !j.state.is_terminal()).count();
                app.ask(
                    "cancel everything?",
                    if n == 1 {
                        "stops the unfinished download. what it has fetched so far is thrown away."
                            .to_string()
                    } else {
                        format!("stops {n} unfinished downloads. what they have fetched so far is thrown away.")
                    },
                    "cancel all",
                    crate::app::Confirmed::CancelAll,
                );
            }
        });
    });

    if app.jobs.is_empty() {
        if theme::empty_state(
            ui,
            &p,
            app.logo.as_ref(),
            "nothing in the queue",
            "links you snag show up here while they download",
            Some("paste a link"),
        ) {
            app.view = crate::app::View::Home;
        }
        return;
    }

    let mut actions: Vec<Action> = Vec::new();

    let interrupted = app.jobs.iter().filter(|j| j.state.is_resumable()).count();
    if interrupted > 0 {
        theme::card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(if interrupted == 1 {
                            "1 download was still going when snag last closed".to_string()
                        } else {
                            format!(
                                "{interrupted} downloads were still going when snag last closed"
                            )
                        })
                        .size(13.0)
                        .color(p.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(
                            "nothing was lost. picking one up carries on from where it stopped.",
                        )
                        .size(12.0)
                        .color(p.dim),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::action_button(ui, &p, "resume all", true, true).clicked() {
                        actions.push(Action::ResumeAll);
                    }
                });
            });
        });
        ui.add_space(10.0);
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt("queue_scroll")
        .show(ui, |ui| {
            for job in app.jobs.iter().rev() {
                job_card(ui, &p, job, compact, app.logo.as_ref(), &mut actions);
                ui.add_space(8.0);
            }
        });

    for action in actions {
        match action {
            Action::Cancel(id) => {
                // A download that has not begun loses nothing; one under
                // way loses what it has fetched, so that one asks first.
                let under_way = app.jobs.iter().find(|j| j.id == id).is_some_and(|j| {
                    matches!(j.state, JobState::Downloading | JobState::PostProcessing)
                });
                if under_way {
                    let name: String = app
                        .jobs
                        .iter()
                        .find(|j| j.id == id)
                        .map(|j| j.display_name().chars().take(60).collect())
                        .unwrap_or_default();
                    app.ask(
                        "cancel this download?",
                        format!("{name}\n\nwhat has downloaded so far is thrown away."),
                        "cancel download",
                        crate::app::Confirmed::CancelJob(id),
                    );
                } else {
                    app.confirmed(crate::app::Confirmed::CancelJob(id));
                }
            }
            Action::ResumeAll => {
                for j in app.jobs.iter_mut().filter(|j| j.state.is_resumable()) {
                    j.restart();
                }
            }
            Action::Retry(id) => {
                if let Some(j) = app.jobs.iter_mut().find(|j| j.id == id) {
                    // Starting a finished download over is asking for it
                    // again, so the list of downloaded videos must not
                    // skip it. A failed one keeps the list: on a playlist,
                    // that is what saves redoing the items that worked.
                    if j.state == JobState::Done {
                        j.overrides.download_again = true;
                    }
                    j.restart();
                }
            }
            Action::Remove(id) => {
                if let Some(j) = app.jobs.iter_mut().find(|j| j.id == id) {
                    j.cancel();
                }
                app.jobs.retain(|j| j.id != id);
            }
            Action::ToggleLog(id) => {
                if let Some(j) = app.jobs.iter_mut().find(|j| j.id == id) {
                    j.show_log = !j.show_log;
                }
            }
            Action::Reveal(path) => util::reveal(&path),
            Action::Open(path) => util::open_path(&path),
            Action::Clip(path) => app.clip_file(path),
            Action::CopyDetails(id) => {
                if let Some(j) = app.jobs.iter().find(|j| j.id == id) {
                    let reason = match &j.state {
                        JobState::Failed(r) => r.as_str(),
                        _ => "",
                    };
                    let ytdlp = if app.ytdlp_version.is_empty() {
                        "unknown"
                    } else {
                        app.ytdlp_version.as_str()
                    };
                    util::set_clipboard_text(&format!(
                        "snag {}\nyt-dlp {}\nos {}\nmode {}\nurl {}\n\n{}",
                        env!("CARGO_PKG_VERSION"),
                        ytdlp,
                        std::env::consts::OS,
                        j.mode.label(),
                        j.url,
                        reason
                    ));
                    app.toast("details copied, paste them into the bug report", false);
                }
            }
            Action::CopyUrl(url) => {
                util::set_clipboard_text(&url);
                app.toast("link copied", false);
            }
        }
    }
}

fn job_card(
    ui: &mut egui::Ui,
    p: &crate::theme::Palette,
    job: &Job,
    compact: bool,
    logo: Option<&egui::TextureHandle>,
    actions: &mut Vec<Action>,
) {
    theme::card(ui, p, |ui| {
        if compact {
            job_details(ui, p, job, compact, actions);
        } else {
            ui.horizontal_top(|ui| {
                picture(ui, p, job, logo);
                ui.add_space(6.0);
                ui.vertical(|ui| job_details(ui, p, job, compact, actions));
            });
        }
    });
}

/// The video's picture, filling a 16:9 slot and cropped rather than squashed
/// when it is another shape. The slot is there from the start, holding the
/// mark until the picture arrives (or for good, for a site without one), so
/// nothing on the card moves when it does.
fn picture(
    ui: &mut egui::Ui,
    p: &crate::theme::Palette,
    job: &Job,
    logo: Option<&egui::TextureHandle>,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(96.0, 54.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let radius = egui::CornerRadius::same(8);
    ui.painter().rect_filled(rect, radius, p.well);
    let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    let Some(texture) = &job.thumbnail else {
        if let Some(logo) = logo {
            ui.painter().image(
                logo.id(),
                egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(24.0)),
                whole,
                p.faint.gamma_multiply(0.6),
            );
        }
        return;
    };
    let shown = crate::motion::on_off(
        ui.ctx(),
        egui::Id::unique(("job_picture", job.id, texture.id())),
        true,
        crate::motion::ENTER,
    );
    let size = texture.size_vec2();
    let ratio = (size.x / size.y.max(1.0)) / rect.aspect_ratio();
    let keep = egui::vec2((1.0 / ratio).min(1.0), ratio.min(1.0));
    ui.painter().add(
        egui::epaint::RectShape::filled(rect, radius, egui::Color32::WHITE.gamma_multiply(shown))
            .with_texture(
                texture.id(),
                egui::Rect::from_center_size(whole.center(), keep),
            ),
    );
}

/// Everything on the card but the picture: name, state, progress, buttons.
fn job_details(
    ui: &mut egui::Ui,
    p: &crate::theme::Palette,
    job: &Job,
    compact: bool,
    actions: &mut Vec<Action>,
) {
    {
        ui.horizontal(|ui| {
            let name = job.display_name();
            let short: String = name.chars().take(70).collect();
            ui.label(egui::RichText::new(short).size(14.0).color(p.text));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tone = match job.state {
                    JobState::Done => theme::Tone::Good,
                    JobState::Failed(_) => theme::Tone::Bad,
                    JobState::Interrupted => theme::Tone::Warn,
                    JobState::Starting | JobState::Downloading | JobState::PostProcessing => {
                        theme::Tone::Live
                    }
                    JobState::Queued | JobState::Cancelled => theme::Tone::Neutral,
                };
                if job.already_had() {
                    theme::badge(ui, p, "already downloaded", theme::Tone::Neutral);
                } else {
                    theme::badge(ui, p, job.state.label(), tone);
                }
                // The format too, when this one was told to be different.
                let kind = match job.overrides.format_label(job.mode) {
                    Some(format) => format!("{}, {format}", job.mode.label()),
                    None => job.mode.label().to_string(),
                };
                theme::badge(ui, p, &kind, theme::Tone::Neutral);
            });
        });

        if job.state.is_active() {
            ui.add_space(8.0);
            theme::progress_bar(ui, p, job.fraction(), job.total <= 0.0);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let size = if job.total > 0.0 {
                    format!(
                        "{} / {}",
                        util::human_bytes(job.downloaded),
                        util::human_bytes(job.total)
                    )
                } else {
                    util::human_bytes(job.downloaded)
                };
                ui.label(egui::RichText::new(size).size(12.0).color(p.dim));
                if job.speed > 0.0 {
                    ui.label(
                        egui::RichText::new(util::human_speed(job.speed))
                            .size(12.0)
                            .color(p.dim),
                    );
                }
                if job.eta >= 0.0 {
                    ui.label(
                        egui::RichText::new(format!("eta {}", util::human_eta(job.eta)))
                            .size(12.0)
                            .color(p.dim),
                    );
                }
                if job.total > 0.0 {
                    ui.label(
                        egui::RichText::new(format!("{:.0}%", job.fraction() * 100.0))
                            .size(12.0)
                            .color(p.faint),
                    );
                }
            });
        }

        if let JobState::Failed(reason) = &job.state {
            ui.add_space(6.0);
            let short: String = reason.chars().take(220).collect();
            ui.label(egui::RichText::new(short).size(12.0).color(p.bad));
        }

        if !compact {
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                if !job.state.is_terminal() && theme::pill(ui, p, "cancel", false, true).clicked() {
                    actions.push(Action::Cancel(job.id));
                }
                let (again, again_hint) = if job.already_had() {
                    (
                        "download again",
                        "it is on the list of downloaded videos. this downloads it anyway",
                    )
                } else {
                    ("retry", "start this download over")
                };
                if job.state.is_terminal()
                    && theme::pill(ui, p, again, false, true)
                        .on_hover_text(again_hint)
                        .clicked()
                {
                    actions.push(Action::Retry(job.id));
                }
                if let Some(file) = &job.file {
                    if theme::pill(ui, p, "open", false, true).clicked() {
                        actions.push(Action::Open(file.clone()));
                    }
                    if theme::pill(ui, p, "show in folder", false, true)
                        .on_hover_text("opens the folder with this file selected")
                        .clicked()
                    {
                        actions.push(Action::Reveal(file.clone()));
                    }
                    if theme::pill(ui, p, "clip", false, true)
                        .on_hover_text("cut a part out of this file on the remux screen")
                        .clicked()
                    {
                        actions.push(Action::Clip(file.clone()));
                    }
                }
                if theme::pill(ui, p, "copy link", false, true).clicked() {
                    actions.push(Action::CopyUrl(job.url.clone()));
                }
                // A failure is worth reporting, and a report is only useful
                // with the versions and the mode attached to it.
                if matches!(job.state, JobState::Failed(_))
                    && theme::pill(ui, p, "copy details", false, true).clicked()
                {
                    actions.push(Action::CopyDetails(job.id));
                }
                if theme::pill(
                    ui,
                    p,
                    if job.show_log { "hide log" } else { "log" },
                    job.show_log,
                    true,
                )
                .clicked()
                {
                    actions.push(Action::ToggleLog(job.id));
                }
                if theme::pill(ui, p, "remove", false, true).clicked() {
                    actions.push(Action::Remove(job.id));
                }
            });
        }

        if job.show_log {
            ui.add_space(8.0);
            egui::Frame::NONE
                .fill(p.well)
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(160.0)
                        .stick_to_bottom(true)
                        .id_salt(("joblog", job.id))
                        .show(ui, |ui| {
                            if job.log.is_empty() {
                                ui.label(
                                    egui::RichText::new("no output yet")
                                        .size(11.0)
                                        .color(p.faint),
                                );
                            }
                            for line in &job.log {
                                ui.label(egui::RichText::new(line).size(11.0).color(
                                    if line.starts_with("ERROR") {
                                        p.bad
                                    } else {
                                        p.dim
                                    },
                                ));
                            }
                        });
                });
        }
    }
}
