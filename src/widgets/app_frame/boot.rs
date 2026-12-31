//! Écran de démarrage Liner : noir profond, halo accent, marque ondulée,
//! progression fine et statuts traduits.

use std::time::{Duration, Instant};

use gpui::{
  App, Div, Rgba, WindowAppearance, div, linear_color_stop, linear_gradient, prelude::*, px, rgb,
  rgba, svg,
};

use super::layout::{COLUMN_GAP, HEADER_HEIGHT, PANEL_RADIUS};
use crate::features::i18n::t;
use crate::shared::ui::{FRAME_INSET, SIDEBAR_WIDTH};

const DURATION_MS: u64 = 2400;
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
      t("boot.engine")
    } else if progress < 0.58 {
      t("boot.themes")
    } else if progress < 0.9 {
      t("boot.library")
    } else {
      t("boot.ready")
    }
  }

  fn pulse(&self) -> f32 {
    if self.reduced {
      return 1.;
    }
    let t = self.started.elapsed().as_secs_f32();
    (t * 5.2).sin() * 0.5 + 0.5
  }

  fn breathe(&self) -> f32 {
    if self.reduced {
      return 1.;
    }
    let t = self.started.elapsed().as_secs_f32();
    (t * 1.7).sin() * 0.5 + 0.5
  }

  /// Panneau de démarrage noir posé sur la zone de contenu de la coque.
  pub(crate) fn render(&self, appearance: WindowAppearance, _cx: &App) -> Div {
    let palette = crate::features::liner::runtime().palette(appearance);
    let progress = self.progress();
    let accent = palette.accent;
    let ink = rgb(0xf5f7fb);
    let muted = rgba(0xffffff8c);
    let faint = rgba(0xffffff52);
    let status = self.status(progress);
    let glow = Rgba {
      a: 0.16 + 0.08 * self.breathe(),
      ..accent
    };
    let dot = Rgba {
      a: 0.45 + 0.55 * self.pulse(),
      ..accent
    };

    let mark = div()
      .relative()
      .w(px(96.))
      .h(px(96.))
      .rounded(px(30.))
      .bg(linear_gradient(
        145.,
        linear_color_stop(Rgba { a: 0.96, ..accent }, 0.),
        linear_color_stop(Rgba { a: 0.55, ..accent }, 1.),
      ))
      .flex()
      .items_center()
      .justify_center()
      .child(
        svg()
          .path("brand/liner-mark.svg")
          .size(px(46.))
          .text_color(rgb(0x05060a)),
      );

    let halo = div()
      .absolute()
      .left(px(-250.))
      .top(px(-230.))
      .w(px(500.))
      .h(px(500.))
      .rounded_full()
      .bg(linear_gradient(
        180.,
        linear_color_stop(glow, 0.),
        linear_color_stop(Rgba { a: 0., ..accent }, 1.),
      ));

    let wordmark = div()
      .font_family(crate::shared::ui::DISPLAY_FONT)
      .text_size(px(54.))
      .line_height(px(58.))
      .font_weight(gpui::FontWeight::BOLD)
      .text_color(ink)
      .child("Liner");

    let tagline = div()
      .text_size(px(13.))
      .line_height(px(18.))
      .text_color(muted)
      .child(t("boot.tagline"));

    let bar_width = 320.;
    let bar = div()
      .w(px(bar_width))
      .h(px(3.))
      .rounded_full()
      .bg(rgba(0xffffff14))
      .overflow_hidden()
      .child(
        div()
          .h_full()
          .w(px(bar_width * progress.max(0.03)))
          .rounded_full()
          .bg(linear_gradient(
            90.,
            linear_color_stop(Rgba { a: 0.55, ..accent }, 0.),
            linear_color_stop(accent, 1.),
          )),
      );

    let status_row = div()
      .w(px(bar_width))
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
      .gap(px(12.))
      .child(bar)
      .child(status_row);

    let center = div()
      .absolute()
      .inset_0()
      .flex()
      .flex_col()
      .items_center()
      .justify_center()
      .child(
        div()
          .relative()
          .flex()
          .items_center()
          .justify_center()
          .size(px(180.))
          .child(halo)
          .child(mark),
      )
      .child(div().mt(px(14.)).child(wordmark))
      .child(div().mt(px(8.)).child(tagline))
      .child(div().mt(px(40.)).child(loading));

    let footer = div()
      .absolute()
      .left_0()
      .right_0()
      .bottom(px(20.))
      .flex()
      .items_center()
      .justify_center()
      .gap(px(8.))
      .text_size(px(11.))
      .text_color(faint)
      .child(format!("Liner v{}", env!("CARGO_PKG_VERSION")))
      .child(div().w(px(3.)).h(px(3.)).rounded_full().bg(faint))
      .child("Rust + GPUI");

    let top_line = div()
      .absolute()
      .top_0()
      .left_0()
      .right_0()
      .h(px(1.))
      .bg(linear_gradient(
        90.,
        linear_color_stop(Rgba { a: 0., ..accent }, 0.),
        linear_color_stop(Rgba { a: 0.55, ..accent }, 1.),
      ));

    div()
      .absolute()
      .left(px(SIDEBAR_WIDTH + 2. * FRAME_INSET))
      .top(px(FRAME_INSET + HEADER_HEIGHT + COLUMN_GAP))
      .right(px(FRAME_INSET))
      .bottom(px(FRAME_INSET))
      .rounded(px(PANEL_RADIUS))
      .bg(rgb(0x020204))
      .border_1()
      .border_color(rgba(0xffffff12))
      .overflow_hidden()
      .occlude()
      .child(top_line)
      .child(center)
      .child(footer)
  }
}
