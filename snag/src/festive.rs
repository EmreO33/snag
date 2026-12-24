//! Snow on the save screen and a hat on the logo, for two weeks a year.
//!
//! This is the one thing in Snag that moves for no reason, so it is kept on
//! a short lead: only from 20 December to 2 January, only on the save
//! screen, only while the window has the focus, and never when animations
//! are off. Outside those dates nothing here runs beyond a look at the clock.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui;
use egui::{Color32, Pos2, Rect, Shape, Stroke, Vec2};

use crate::theme::Palette;

/// The setting, kept here for the same reason `motion` keeps its own: the
/// logo is drawn in places that never see the settings.
static WANTED: AtomicBool = AtomicBool::new(true);

pub fn set_wanted(on: bool) {
    WANTED.store(on, Ordering::Relaxed);
}

fn on() -> bool {
    WANTED.load(Ordering::Relaxed)
        && crate::motion::enabled()
        && in_season(crate::updater::now_unix())
}

/// 20 December to 2 January, both included. By UTC, so it can start or stop
/// a few hours off local midnight, which is not worth a time zone library.
fn in_season(unix: u64) -> bool {
    matches!(month_day(unix), (12, 20..=31) | (1, 1..=2))
}

/// Month and day of a unix time (Howard Hinnant's civil_from_days, for
/// dates after 1970).
fn month_day(unix: u64) -> (u64, u64) {
    let z = unix / 86_400 + 719_468;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    (if mp < 10 { mp + 3 } else { mp - 9 }, day)
}

/// A steady number from 0 to 1 for flake `i`, different for each `salt`.
fn scatter(i: u32, salt: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Snow across the whole page. Call before drawing anything else, so that
/// everything else is on top of it.
pub fn snow(ui: &egui::Ui, p: &Palette) {
    if !on() {
        return;
    }
    let area = ui.clip_rect();
    if !area.is_finite() || !area.is_positive() {
        return;
    }

    // Its own clock, moving only while the window has the focus and never by
    // more than a frame or two, so coming back finds the snow where it was.
    let id = egui::Id::unique("festive_snow_clock");
    let (focused, dt) = ui.input(|i| (i.focused, i.unstable_dt.min(0.05)));
    let t = ui.data_mut(|d| {
        let clock = d.get_temp_mut_or(id, 0.0_f32);
        if focused {
            *clock += dt;
        }
        *clock
    });

    // White on a dark page; a light page needs something it can show.
    let colour = if p.text.r() > 0x80 {
        Color32::WHITE
    } else {
        Color32::from_rgb(0x7c, 0x93, 0xad)
    };
    let count = (area.area() / 11_000.0).clamp(20.0, 110.0) as u32;
    let painter = ui.painter();
    for i in 0..count {
        // Near flakes are bigger, brighter and faster than far ones.
        let near = scatter(i, 1);
        let radius = egui::lerp(0.8..=2.3, near);
        let speed = egui::lerp(12.0..=34.0, near);
        let fall = area.height() + 12.0;
        let y = (scatter(i, 2) * fall + t * speed) % fall - 6.0;
        let sway = (t * egui::lerp(0.3..=0.8, scatter(i, 3)) + scatter(i, 4) * 6.3).sin();
        let x = scatter(i, 5) * area.width() + sway * 9.0;
        painter.circle_filled(
            area.min + Vec2::new(x, y),
            radius,
            colour.gamma_multiply(egui::lerp(0.16..=0.5, near)),
        );
    }

    if focused {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
}

/// A hat for the logo drawn in `logo`, resting on the sloping edge at the
/// mark's top left. Straight lines and corners, like the mark itself.
pub fn hat(painter: &egui::Painter, p: &Palette, logo: Rect) {
    if !on() {
        return;
    }
    let size = logo.width();
    let seat = logo.min + Vec2::new(0.36, 0.055) * size;
    // Right along the edge the hat sits on, and up away from it.
    let along = Vec2::angled(-21.5_f32.to_radians());
    let up = Vec2::new(along.y, -along.x);
    let at = |x: f32, y: f32| -> Pos2 { seat + (along * x + up * y) * size * 1.12 };

    let red = Color32::from_rgb(0xd9, 0x3a, 0x3a);
    let shade = Color32::from_rgb(0xa8, 0x26, 0x2b);
    let fur = Color32::from_rgb(0xf6, 0xf6, 0xf6);
    // Cuts the hat out of the mark behind it. On a light page it is also
    // what makes white fur visible.
    let edge = Stroke::new(
        (size * 0.025).max(1.0),
        if p.text.r() > 0x80 { p.bg } else { p.dim },
    );

    let piece = |points: Vec<Pos2>, fill: Color32| {
        painter.add(Shape::convex_polygon(points, fill, edge));
    };
    // The tip, folded over to the left, then the body in front of it.
    piece(
        vec![
            at(0.0, 0.26),
            at(-0.09, 0.14),
            at(-0.25, 0.05),
            at(-0.30, 0.12),
            at(-0.10, 0.28),
        ],
        shade,
    );
    piece(
        vec![
            at(-0.18, 0.03),
            at(-0.09, 0.27),
            at(0.05, 0.28),
            at(0.18, 0.03),
        ],
        red,
    );
    piece(
        vec![
            at(-0.23, 0.0),
            at(-0.20, 0.05),
            at(0.20, 0.05),
            at(0.23, 0.0),
            at(0.20, -0.05),
            at(-0.20, -0.05),
        ],
        fur,
    );
    painter.circle(at(-0.28, 0.08), size * 0.065, fur, edge);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_season_starts_and_ends_on_the_right_days() {
        // 2026-12-19 23:59:59 and the second after it.
        assert!(!in_season(1_797_724_799));
        assert!(in_season(1_797_724_800));
        // 2027-01-02 23:59:59 and the second after it.
        assert!(in_season(1_798_934_399));
        assert!(!in_season(1_798_934_400));
    }

    #[test]
    fn days_are_read_correctly_around_a_leap_day() {
        assert_eq!(month_day(0), (1, 1));
        assert_eq!(month_day(1_835_395_200), (2, 29)); // 2028-02-29
        assert_eq!(month_day(1_835_481_600), (3, 1));
    }

    #[test]
    fn flakes_are_scattered_over_the_whole_page() {
        let xs: Vec<f32> = (0..100).map(|i| scatter(i, 5)).collect();
        assert!(xs.iter().all(|x| (0.0..=1.0).contains(x)));
        for quarter in 0..4 {
            let from = quarter as f32 / 4.0;
            let n = xs
                .iter()
                .filter(|x| (from..from + 0.25).contains(*x))
                .count();
            assert!(n > 10, "quarter {quarter} has {n} of 100");
        }
    }
}
