//! Game updates: the player's nightly builds (`zoof-cmd/horizon`), offered and downloaded on
//! request; a downloaded build starts the next time they press Play.

use super::widgets::{
    Canvas, HitRect, Tone, decimal1, draw_button, draw_plate, format_size, palette, wrap_lines,
};
use super::{ButtonId, MobileLauncher};
use crate::launcher_backend::{
    game_update::State,
    i18n::{tr, trf},
};
use crate::ui_theme::Face;

impl MobileLauncher {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_updates(
        &self,
        ui: &mut Canvas<'_, '_>,
        hits: &mut Vec<HitRect>,
        x: f32,
        y: f32,
        w: f32,
        avail_h: f32,
    ) {
        let installed = self
            .updates
            .installed()
            .unwrap_or_else(|| tr("built-in").to_owned());
        let mut action = Some((ButtonId::CheckUpdates, tr("Check again")));
        let mut fraction = None;
        let message = match self.updates.state() {
            State::Idle => tr("Look for a newer build of the game.").to_owned(),
            State::Checking => {
                action = None;
                tr("Checking for updates…").to_owned()
            }
            State::UpToDate(tag) => trf("The game is up to date ({tag}).", &[("tag", &tag)]),
            State::Failed(error) => tr(&error).to_owned(),
            State::Available(offer) => {
                action = Some((ButtonId::DownloadGame, tr("Download build")));
                trf(
                    "Game build {tag} is available ({size}). It replaces {installed}.",
                    &[
                        ("tag", &offer.tag),
                        ("size", &format_size(offer.size)),
                        ("installed", &installed),
                    ],
                )
            }
            State::Downloading { tag, done, total } => {
                action = Some((ButtonId::CancelGameDownload, tr("Cancel")));
                let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                fraction = Some(frac.clamp(0.0, 1.0));
                trf(
                    "Downloading {tag}: {done} of {total} ({pct}%).",
                    &[
                        ("tag", &tag),
                        ("done", &decimal1(done as f64 / 1_000_000.0)),
                        ("total", &format_size(total)),
                        ("pct", &((frac * 100.0) as u32).to_string()),
                    ],
                )
            }
            State::Ready(tag) => {
                action = None;
                trf(
                    "{tag} is downloaded and checked. It starts the next time you press Play.",
                    &[("tag", &tag)],
                )
            }
        };
        // After a downloaded build, the packaged one stays one tap away (when one fails to start).
        let downloaded = self.updates.installed().is_some_and(|t| {
            Some(t.as_str()) != crate::launcher_backend::game_update::bundled_tag()
        }) && !matches!(self.updates.state(), State::Downloading { .. });

        let pad = 16.0;
        let iw = w - pad * 2.0;
        let lines = wrap_lines(ui.ro(), Face::Regular, 12.5, &message, iw);
        let line_h = 18.0;
        let bar_h = if fraction.is_some() { 14.0 } else { 0.0 };
        let extra = if downloaded { 44.0 } else { 0.0 };
        let h = (124.0 + lines.len() as f32 * line_h + bar_h + extra).min(avail_h);
        let top = y + (avail_h - h) * 0.5;
        draw_plate(ui, x, top, w, h, palette::border());
        let ix = x + pad;
        if let Some(p) = ui.paint() {
            p.text_line(
                Face::SemiBold,
                18.0,
                30.0,
                ix,
                top + pad,
                palette::text(),
                tr("Game updates"),
            );
            for (i, line) in lines.iter().enumerate() {
                p.text_line(
                    Face::Regular,
                    12.5,
                    line_h,
                    ix,
                    top + 56.0 + i as f32 * line_h,
                    palette::body(),
                    line,
                );
            }
            if let Some(frac) = fraction {
                // The percentage is in the text above too: the bar is not the only sign.
                let by = top + 60.0 + lines.len() as f32 * line_h;
                p.rounded(ix, by, iw, 6.0, 3.0, palette::surface());
                p.rounded(ix, by, (iw * frac).max(6.0), 6.0, 3.0, palette::accent_star());
            }
        }
        let by = top + h - pad - 36.0;
        if downloaded {
            draw_button(
                ui,
                hits,
                ButtonId::UseBundledGame,
                ix,
                by - 44.0,
                iw,
                36.0,
                Tone::Secondary,
                tr("Use the built-in game"),
            );
        }
        let done_w = 82.0;
        draw_button(
            ui,
            hits,
            ButtonId::CloseUpdates,
            ix + iw - done_w,
            by,
            done_w,
            36.0,
            Tone::Secondary,
            tr("Done"),
        );
        if let Some((id, label)) = action {
            draw_button(
                ui,
                hits,
                id,
                ix,
                by,
                iw - done_w - 8.0,
                36.0,
                Tone::Primary,
                label,
            );
        }
    }
}
