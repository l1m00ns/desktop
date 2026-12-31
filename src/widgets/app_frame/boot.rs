//! Écran de démarrage Hearz : marque animée, barre de progression et statut.

use std::time::{Duration, Instant};

use gpui::{
  AnyElement, App, Div, FontWeight, Rgba, WindowAppearance, div, linear_color_stop,
  linear_gradient, prelude::*, px, relative,
};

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

  fn pulse(&self, index: usize, progress: f32) -> f32 {
    if self.reduced {
      return [0.45, 0.8, 1.0, 0.7, 0.4][index.min(4)];
    }
    let t = self.started.elapsed().as_secs_f32();
    let wave = (t * 7.5 + index as f32 * 0.85).sin() * 0.5 + 0.5;
    0.28 + wave * 0.72 * (0.55 + 0.45 * progress)
  }

  pub(crate) fn render(&self, appearance: WindowAppearance, _cx: &App) -> AnyElement {
    let palette = crate::features::hearz::runtime().palette(appearance);
    let progress = self.progress();
    let ink = palette.foreground;
    let muted = palette.muted;
    let accent = palette.accent;
    let accent_ink = palette.accent_ink;
    let status = self.status(progress);

    let track = Rgba {
      a: 0.14,
      ..ink
    };
    let glow_a = Rgba {
      a: if palette.dark { 0.22 } else { 0.16 },
      ..accent
    };
    let glow_b = Rgba {
      a: if palette.dark { 0.12 } else { 0.10 },
      ..accent
    };

    let mark = div()
      .w(px(88.))
      .h(px(88.))
      .rounded(px(26.))
      .bg(linear_gradient(
        135.,
        linear_color_stop(accent, 0.),
        linear_color_stop(
          Rgba {
            a: 0.72,
            ..accent
          },
          1.,
        ),
      ))
      .flex()
      .items_center()
      .justify_center()
      .gap(px(5.))
      .children((0..5).map(|index| {
        let factor = self.pulse(index, progress);
        let height = 14. + 30. * factor;
        div()
          .w(px(7.))
          .h(px(height))
          .rounded_full()
          .bg(Rgba {
            a: 0.92,
            ..accent_ink
          })
      }));

    let bar = div()
      .w(px(300.))
      .h(px(4.))
      .rounded_full()
      .bg(track)
      .overflow_hidden()
      .child(
        div()
          .h_full()
          .w(px(300. * progress.max(0.02)))
          .rounded_full()
          .bg(linear_gradient(
            90.,
            linear_color_stop(accent, 0.),
            linear_color_stop(ink, 1.),
          )),
      );

    let center = div()
      .absolute()
      .inset_0()
      .flex()
      .flex_col()
      .items_center()
      .justify_center()
      .gap(px(22.))
      .child(mark)
      .child(
        div()
          .flex()
          .flex_col()
          .items_center()
          .gap(px(6.))
          .child(
            div()
              .font_family("Montserrat")
              .font_weight(FontWeight::BOLD)
              .text_size(px(44.))
              .line_height(px(46.))
              .text_color(ink)
              .child("Hearz"),
          )
          .child(
            div()
              .text_size(px(11.))
              .font_weight(FontWeight::SEMIBOLD)
              .text_color(muted)
              .child("VOTRE MUSIQUE · SANS LIMITES"),
          ),
      )
      .child(
        div()
          .flex()
          .flex_col()
          .items_center()
          .gap(px(10.))
          .pt(px(8.))
          .child(bar)
          .child(div().text_size(px(12.)).text_color(muted).child(status)),
      );

    let footer = div()
      .absolute()
      .left_0()
      .right_0()
      .bottom(px(22.))
      .flex()
      .items_center()
      .justify_center()
      .gap(px(10.))
      .text_size(px(11.))
      .text_color(muted)
      .child(format!("Hearz v{}", env!("CARGO_PKG_VERSION")))
      .child(
        div()
          .w(px(3.))
          .h(px(3.))
          .rounded_full()
          .bg(muted),
      )
      .child("Rust + GPUI");

    let frame: Div = div()
      .relative()
      .size_full()
      .bg(linear_gradient(
        145.,
        linear_color_stop(palette.canvas, 0.),
        linear_color_stop(palette.surface, 1.),
      ))
      .text_color(ink)
      .overflow_hidden()
      .child(
        div()
          .absolute()
          .top(px(-160.))
          .left(px(-120.))
          .size(px(460.))
          .rounded_full()
          .bg(glow_a),
      )
      .child(
        div()
          .absolute()
          .bottom(px(-180.))
          .right(px(-140.))
          .size(px(520.))
          .rounded_full()
          .bg(glow_b),
      )
      .child(center)
      .child(footer);
    frame.into_any_element()
  }
}
