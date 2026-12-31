//! Fenêtre superposée transparente : mini-contrôles, progression, watermark.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
  App, Context, FontWeight, IntoElement, Render, Role, Window, WindowBounds, WindowDecorations,
  WindowKind, WindowOptions, div, prelude::*, px, rgba,
};

use super::{self as hearz, Prefs};

static OVERLAY_OPEN: AtomicBool = AtomicBool::new(false);

pub struct OverlayView;

impl OverlayView {
  fn new(cx: &mut Context<Self>) -> Self {
    cx.spawn(async move |view, cx| {
      loop {
        cx.background_executor()
          .timer(std::time::Duration::from_millis(250))
          .await;
        if view.update(cx, |_, cx| cx.notify()).is_err() {
          break;
        }
      }
    })
    .detach();
    Self
  }
}

/// Ouvre la fenêtre superposée si `overlay_enabled` est actif et qu'elle ne l'est pas déjà.
pub fn ensure(cx: &mut App) {
  if !hearz::runtime().prefs().overlay_enabled {
    return;
  }
  if OVERLAY_OPEN.swap(true, Ordering::SeqCst) {
    return;
  }
  let bounds = gpui::Bounds {
    origin: gpui::point(px(48.), px(48.)),
    size: gpui::size(px(392.), px(148.)),
  };
  let options = WindowOptions {
    window_bounds: Some(WindowBounds::Windowed(bounds)),
    titlebar: None,
    focus: false,
    show: true,
    kind: WindowKind::PopUp,
    is_movable: true,
    window_background: gpui::WindowBackgroundAppearance::Transparent,
    window_decorations: Some(WindowDecorations::Client),
    ..Default::default()
  };
  let task = cx.open_window(options, |_window, cx| cx.new(OverlayView::new));
  let spawned = cx.spawn(async move |cx| {
    if task.await.is_err() {
      OVERLAY_OPEN.store(false, Ordering::SeqCst);
      return;
    }
    let _ = cx.update(|_| {});
  });
  // Ferme la bougie si la fenêtre échoue à s'ouvrir.
  let _ = spawned;
}

impl Render for OverlayView {
  fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
    let runtime = hearz::runtime();
    let prefs: Prefs = runtime.prefs();
    if !prefs.overlay_enabled {
      OVERLAY_OPEN.store(false, Ordering::SeqCst);
      window.remove_window();
      return div();
    }
    let playback = runtime.player.snapshot();
    let title = playback
      .track
      .as_ref()
      .map(|t| t.title.clone())
      .unwrap_or_else(|| "Hearz — rien en lecture".to_string());
    let artist = playback
      .track
      .as_ref()
      .map(|t| {
        if t.artist.trim().is_empty() {
          "Artiste inconnu".to_string()
        } else {
          t.artist.clone()
        }
      })
      .unwrap_or_default();
    let progress = if playback.duration_ms > 0 {
      (playback.position_ms as f32 / playback.duration_ms as f32).clamp(0., 1.)
    } else {
      0.
    };
    let opacity = prefs.overlay_opacity.clamp(0.2, 1.0);
    let alpha = (opacity * 255.).round() as u32;
    let panel = rgba(0x0b0d12_00 | alpha);
    let border = rgba(0xffffff_26);
    let watermark = prefs
      .overlay_watermark
      .then(|| runtime.watermark())
      .flatten();
    let playing = playback.playing;
    let running = playback.playing;
    let toggle = move |_: &gpui::ClickEvent, _: &mut Window, _: &mut App| {
      let runtime = hearz::runtime();
      if runtime.player.snapshot().track.is_some() {
        runtime.player.toggle_pause();
      } else {
        let tracks = runtime.wave_tracks();
        if !tracks.is_empty() {
          runtime.play_shuffled(&tracks);
        }
      }
    };
    div()
      .size_full()
      .p(px(8.))
      .child(
        div()
          .id("hearz-overlay-panel")
          .size_full()
          .rounded(px(16.))
          .border_1()
          .border_color(border)
          .bg(panel)
          .p(px(14.))
          .flex()
          .flex_col()
          .gap(px(8.))
          .text_color(gpui::rgb(0xf5f7fb))
          .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
            window.start_window_move();
          })
          .child(
            div()
              .flex()
              .items_center()
              .gap(px(10.))
              .child(
                div()
                  .flex_1()
                  .min_w_0()
                  .flex()
                  .flex_col()
                  .child(
                    div()
                      .truncate()
                      .text_size(px(14.))
                      .font_weight(FontWeight::SEMIBOLD)
                      .child(title),
                  )
                  .child(
                    div()
                      .truncate()
                      .text_size(px(11.5))
                      .text_color(rgba(0xffffffaa))
                      .child(artist),
                  ),
              )
              .child(
                div()
                  .id("overlay-prev")
                  .role(Role::Button)
                  .occlude()
                  .cursor_pointer()
                  .size(px(28.))
                  .rounded(px(14.))
                  .bg(rgba(0xffffff1f))
                  .flex()
                  .items_center()
                  .justify_center()
                  .text_size(px(12.))
                  .hover(|s| s.bg(rgba(0xffffff33)))
                  .on_click(|_, _, _| hearz::runtime().player.previous())
                  .child("⏮"),
              )
              .child(
                div()
                  .id("overlay-play")
                  .role(Role::Button)
                  .occlude()
                  .cursor_pointer()
                  .size(px(30.))
                  .rounded(px(15.))
                  .bg(gpui::rgb(0xffffff))
                  .text_color(gpui::rgb(0x101216))
                  .flex()
                  .items_center()
                  .justify_center()
                  .text_size(px(13.))
                  .hover(|s| s.opacity(0.88))
                  .on_click(toggle)
                  .child(if playing { "⏸" } else { "▶" }),
              )
              .child(
                div()
                  .id("overlay-next")
                  .role(Role::Button)
                  .occlude()
                  .cursor_pointer()
                  .size(px(28.))
                  .rounded(px(14.))
                  .bg(rgba(0xffffff1f))
                  .flex()
                  .items_center()
                  .justify_center()
                  .text_size(px(12.))
                  .hover(|s| s.bg(rgba(0xffffff33)))
                  .on_click(|_, _, _| hearz::runtime().player.next())
                  .child("⏭"),
              ),
          )
          .child(
            div()
              .h(px(3.))
              .w_full()
              .rounded(px(2.))
              .bg(rgba(0xffffff26))
              .child(
                div()
                  .h_full()
                  .w(gpui::relative(progress))
                  .rounded(px(2.))
                  .bg(gpui::rgb(0xffffff)),
              ),
          )
          .child(
            div()
              .flex()
              .items_center()
              .justify_between()
              .text_size(px(10.5))
              .text_color(rgba(0xffffff88))
              .child(if running { "Lecture" } else { "En pause" })
              .when_some(watermark, |row, (text, wm_opacity)| {
                row.child(
                  div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .opacity(wm_opacity.clamp(0.2, 1.0))
                    .child(text),
                )
              }),
          ),
      )
  }
}
