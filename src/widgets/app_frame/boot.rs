//! Écran de démarrage Hearz : s'affiche dans la coque de l'application,
//! avec la palette du thème actif, la marque ondulée et la typographie de l'UI.

use std::time::{Duration, Instant};

use gpui::{
  App, Div, Rgba, WindowAppearance, div, linear_color_stop, linear_gradient, prelude::*, px, svg,
};

use super::layout::{COLUMN_GAP, HEADER_HEIGHT, PANEL_RADIUS};
use crate::shared::ui::{FRAME_INSET, SIDEBAR_WIDTH};

const DURATION_MS: u64 = 2200;
const REDUCED_MS: u64 = 450;

pub(crate) struct Boot {
  started: Instant,
  duration: Duration,
  reduced: bool,
}

impl Boot {
  pub(crate) fn start(reduced: bool) -> Self {
    let ms = if reduced { REDUCED_MS } else { DURATION_MS };
    Self {
      started: Instant::now(),
      duration: Duration::from_millis(ms),
      reduced,
    }
  }

  pub(crate) fn done(&self) -> bool {
    self.started.elapsed() >= self.duration
  }

  fn progress(&self) -> f32 {
    let total = self.duration.as_secs_f32().max(0.001);
    let t = (self.started.elapsed().as_secs_f32() / total).clamp(0., 1.);
    if self.reduced {
      t
    } else {
      1. - (1. - t).powi(3)
    }
  }

  fn status(&self, progress: f32) -> &'static str {
    if progress < 0.28 {
      "Initialisation du moteur audio…"
    } else if progress < 0.58 {
      "Chargement des thèmes et add-ons…"
    } else if progress < 0.88 {
      "Indexation de la médiathèque…"
    } else {
      "Prêt."
    }
  }

  fn pulse(&self) -> f32 {
    if self.reduced {
      return 1.;
    }
    let t = self.started.elapsed().as_secs_f32();
    (t * 5.2).sin() * 0.5 + 0.5
  }

  /// Panneau de démarrage posé sur la zone de contenu de la coque.
  pub(crate) fn render(&self, appearance: WindowAppearance, _cx: &App) -> Div {
    let palette = crate::features::hearz::runtime().palette(appearance);
    let progress = self.progress();
    let ink = palette.foreground;
    let muted = palette.muted;
    let accent = palette.accent;
    let status = self.status(progress);

    let wash = Rgba {
      a: if palette.dark { 0.16 } else { 0.08 },
      ..accent
    };
    let tile = Rgba {
      a: if palette.dark { 0.14 } else { 0.10 },
      ..accent
    };
    let tile_edge = Rgba {
      a: if palette.dark { 0.24 } else { 0.20 },
      ..accent
    };
    let faint = Rgba { a: 0.62, ..muted };
    let dot = Rgba {
      a: 0.45 + 0.55 * self.pulse(),
      ..accent
    };

    let mark = div()
      .w(px(96.))
      .h(px(96.))
      .rounded(px(28.))
      .bg(tile)
      .border_1()
      .border_color(tile_edge)
      .flex()
      .items_center()
      .justify_center()
      .child(
        div().w(px(44.)).h(px(34.)).child(
          svg()
            .path("brand/liner-mark.svg")
            .size_full()
            .text_color(accent),
        ),
      );

    let wordmark = div()
      .font_family("Roboto Flex Home Lead")
      .text_size(px(46.))
      .line_height(px(48.))
      .text_color(ink)
      .child("Hearz");

    let tagline = div()
      .text_size(px(13.))
      .line_height(px(18.))
      .text_color(faint)
      .child("Votre musique, sans limites.");

    let bar = div()
      .w(px(300.))
      .h(px(4.))
      .rounded_full()
      .bg(palette.line)
      .overflow_hidden()
      .child(
        div()
          .h_full()
          .w(px(300. * progress.max(0.025)))
          .rounded_full()
          .bg(accent),
      );

    let status_row = div()
      .w(px(300.))
      .flex()
      .items_center()
      .justify_between()
      .child(
        div()
          .flex()
          .items_center()
          .gap(px(8.))
          .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(dot))
          .child(div().text_size(px(12.)).text_color(muted).child(status)),
      )
      .child(
        div()
          .text_size(px(11.))
          .text_color(faint)
          .child(format!("{} %", (progress * 100.).round() as u32)),
      );

    let loading = div()
      .flex()
      .flex_col()
      .gap(px(10.))
      .child(bar)
      .child(status_row);

    let center = div()
      .absolute()
      .inset_0()
      .flex()
      .flex_col()
      .items_center()
      .justify_center()
      .child(mark)
      .child(div().mt(px(22.)).child(wordmark))
      .child(div().mt(px(6.)).child(tagline))
      .child(div().mt(px(34.)).child(loading));

    let footer = div()
      .absolute()
      .left_0()
      .right_0()
      .bottom(px(18.))
      .flex()
      .items_center()
      .justify_center()
      .gap(px(8.))
      .text_size(px(11.))
      .text_color(faint)
      .child(format!("Hearz v{}", env!("CARGO_PKG_VERSION")))
      .child(div().w(px(3.)).h(px(3.)).rounded_full().bg(faint))
      .child("Rust + GPUI");

    div()
      .absolute()
      .left(px(SIDEBAR_WIDTH + 2. * FRAME_INSET))
      .top(px(FRAME_INSET + HEADER_HEIGHT + COLUMN_GAP))
      .right(px(FRAME_INSET))
      .bottom(px(FRAME_INSET))
      .rounded(px(PANEL_RADIUS))
      .bg(palette.panel)
      .overflow_hidden()
      .occlude()
      .child(
        div()
          .absolute()
          .top_0()
          .left_0()
          .right_0()
          .h(px(280.))
          .bg(linear_gradient(
            180.,
            linear_color_stop(wash, 0.),
            linear_color_stop(Rgba { a: 0., ..accent }, 1.),
          )),
      )
      .child(center)
      .child(footer)
  }
}
