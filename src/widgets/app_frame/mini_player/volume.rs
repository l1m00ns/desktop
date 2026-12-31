use std::{cell::Cell, rc::Rc};

use gpui::{App, Div, Rgba, Role, ScrollEvent, Stateful, Window, div, prelude::*, px, rgb, svg};

use super::timeline::{Drag, Rail, Scrubber, SetFraction};
use crate::shared::{motion::ControlMotion, ui::PageContext};

const DEFAULT_RESTORE: f32 = 0.7;
const WHEEL_STEP: f32 = 0.04;
const ARROW_STEP: f32 = 0.05;
/// Plafond Hearz : 150 % du gain linéaire. Au-delà de 100 % le limiteur lisse les crêtes.
pub(super) const MAX_GAIN: f32 = 1.5;

pub(super) type SetGain = Rc<dyn Fn(f32, &mut App)>;

/// Pourcentage affiché (0..=150) pour un gain linéaire.
pub(super) fn percent(gain: f32) -> f32 {
  if !gain.is_finite() {
    return 0.;
  }
  let gain = gain.clamp(0., MAX_GAIN);
  if gain <= 1. {
    gain.sqrt() * 100.
  } else {
    100. + (gain - 1.) * 100.
  }
}

/// Gain linéaire pour un pourcentage (0..=150). Courbe psychoacoustique sous 100 %,
/// pente linéaire au-delà pour que 150 % = 1.5.
pub(super) fn gain_percent(value: f32) -> f32 {
  let value = value.clamp(0., 150.);
  if value <= 100. {
    (value / 100.).powi(2)
  } else {
    1. + (value - 100.) / 100.
  }
}

fn level(gain: f32) -> f32 {
  percent(gain) / 150.
}

fn gain(level: f32) -> f32 {
  gain_percent(level.clamp(0., 1.) * 150.)
}

fn mute_target(current: f32, remembered: f32) -> f32 {
  if current > 0. {
    0.
  } else if remembered > 0. {
    remembered
  } else {
    DEFAULT_RESTORE
  }
}

pub(super) fn render(
  linear_gain: f32,
  page: PageContext,
  on_gain: Option<SetGain>,
  window: &mut Window,
  cx: &mut App,
) -> Stateful<Div> {
  let id = "mini-player-volume-level";
  let state = Scrubber::shared(id, window, cx);
  let live_level = level(linear_gain);
  let current = state.preview(on_gain.is_some()).unwrap_or(live_level);
  let remembered = window
    .use_keyed_state("mini-player-volume-restore", cx, |_, _| {
      Rc::new(Cell::new(DEFAULT_RESTORE))
    })
    .read(cx)
    .clone();
  if current > 0. {
    remembered.set(current);
  }
  let mute_restore = remembered.clone();
  let change = on_gain.map(|apply| {
    Rc::new(move |next: f32, cx: &mut App| {
      let next = next.clamp(0., 1.);
      if next > 0. {
        remembered.set(next);
      }
      apply(gain(next), cx);
    }) as SetFraction
  });
  let current_percent = (current * 150.).round();
  let loud = current * 150. > 100.001;
  let warning_amber = if page.dark() {
    rgb(0xfbbf24)
  } else {
    rgb(0xb45309)
  };
  let volume_icon = if current == 0. {
    "mini_player/volume-muted.svg"
  } else if current < 0.33 {
    "mini_player/volume-low.svg"
  } else {
    "mini_player/volume-high.svg"
  };
  let ink = rgb(if page.dark() { 0xffffff } else { 0 });
  let button = div()
    .id("mini-player-mute")
    .group("mini-player-mute")
    .relative()
    .w(px(28.))
    .h(px(30.))
    .flex_shrink_0()
    .flex()
    .items_center()
    .justify_center()
    .rounded(px(8.))
    .child(
      svg()
        .path(volume_icon)
        .size(px(18.))
        .text_color(if loud {
          warning_amber
        } else {
          Rgba {
            a: if page.dark() { 0.7 } else { 0.65 },
            ..ink
          }
        })
        .when(change.is_some(), |icon| {
          let hover = if loud { warning_amber } else { ink };
          icon.group_hover("mini-player-mute", move |style| style.text_color(hover))
        }),
    )
    .when_some(change.clone(), |button, change| {
      button
        .role(Role::Button)
        .aria_label(if current > 0. { "Couper le son" } else { "Rétablir le son" })
        .cursor_pointer()
        .tab_index(0)
        .press_motion(window, cx)
        .hover(move |style| {
          style.bg(Rgba {
            a: if page.dark() { 0.09 } else { 0.05 },
            ..ink
          })
        })
        .on_click(move |_, _, cx| change(mute_target(current, mute_restore.get()), cx))
    });
  let rail = Rail {
    id,
    label: "Volume",
    height: 20.,
    value: current,
    target: current,
    scale: 150.,
    arrow_step: ARROW_STEP,
    drag: Drag::Live,
    on_change: change.clone(),
    page,
  }
  .render(state.clone(), window, cx);
  div()
    .id("mini-player-volume")
    .group("mini-player-volume")
    .flex()
    .items_center()
    .gap(px(4.))
    .flex_shrink_0()
    .on_hover(move |on, window, _| state.hover(*on, window))
    .when_some(change, |volume, change| {
      volume.on_scroll(move |event: &ScrollEvent, window, cx| {
        let y = event.delta.pixel_delta(px(1.)).y;
        if y != px(0.) {
          let next = if y > px(0.) {
            current + WHEEL_STEP
          } else {
            current - WHEEL_STEP
          };
          change(next, cx);
          window.prevent_default();
          cx.stop_propagation();
        }
      })
    })
    .child(
      button.when(loud, |button| {
        button.child(
          div()
            .id("mini-volume-warning")
            .role(Role::Label)
            .aria_label(format!(
              "Volume à {current_percent:.0} pour cent, attention aux oreilles"
            ))
            .absolute()
            .top(px(2.))
            .right(px(1.))
            .text_size(px(9.))
            .line_height(px(10.))
            .text_color(warning_amber)
            .child("⚠"),
        )
      }),
    )
    .child(div().w(px(80.)).child(rail))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn volume_preserves_the_perceptual_curve() {
    assert_eq!(percent(0.6).round() as u32, 77);
    assert!((gain(level(0.6)) - 0.6).abs() < 1e-6);
    assert!((gain(1.) - 1.5).abs() < 1e-6);
    assert_eq!(percent(1.5), 150.);
    assert_eq!(percent(1.0), 100.);
    assert_eq!(percent(0.), 0.);
    assert_eq!(level(f32::NAN), 0.);
  }

  #[test]
  fn linear_region_above_full_scale_reaches_150_percent() {
    assert!((gain_percent(100.) - 1.).abs() < 1e-6);
    assert!((gain_percent(120.) - 1.2).abs() < 1e-6);
    assert!((gain_percent(150.) - 1.5).abs() < 1e-6);
    assert!((percent(1.2) - 120.).abs() < 1e-4);
    assert!(gain_percent(150.) <= MAX_GAIN);
  }

  #[test]
  fn mute_restores_the_prior_perceptual_level() {
    assert_eq!(mute_target(0.5, 0.3), 0.);
    assert_eq!(mute_target(0., 0.3), 0.3);
    assert_eq!(mute_target(0., 0.), DEFAULT_RESTORE);
  }
}
