//! Vue « En cours de lecture » plein cadre : pochettes, transport, paroles
//! synchronisées (quatre dispositions), volume et watermark Liner.

use std::rc::Rc;

use gpui::{
  App, Context, Entity, FontWeight, IntoElement, Render, Role, SharedString, Window, div,
  prelude::*, px, rgb,
};

use crate::{
  features::liner::{self, LyricsLayout, library::Track},
  shared::ui::lyrics::{Lyrics, Seek},
};

pub struct NowPlaying {
  pub lyrics: Entity<Lyrics>,
  track_id: Option<String>,
  doc: Option<crate::features::liner::lyrics::LyricsDoc>,
  layout: LyricsLayout,
  close: Option<Rc<dyn Fn(&mut App)>>,
}

impl NowPlaying {
  pub fn new(cx: &mut Context<Self>) -> Self {
    let prefs = liner::runtime().prefs();
    Self {
      lyrics: cx.new(|_| Lyrics::new(crate::shared::ui::lyrics::Song::new(Vec::new()))),
      track_id: None,
      doc: None,
      layout: prefs.lyrics_layout,
      close: None,
    }
  }

  pub fn lyrics_entity(&self) -> Entity<Lyrics> {
    self.lyrics.clone()
  }

  pub fn set_close(&mut self, close: Rc<dyn Fn(&mut App)>) {
    self.close = Some(close);
  }

  /// Synchronise les paroles et la position avec le moteur audio.
  pub fn sync(&mut self, cx: &mut Context<Self>) {
    let runtime = liner::runtime();
    let playback = runtime.player.snapshot();
    let prefs = runtime.prefs();
    if self.layout != prefs.lyrics_layout {
      self.layout = prefs.lyrics_layout;
      self.apply_layout(cx);
    }
    let track_id = playback.track.as_ref().map(|track| track.id.clone());
    if track_id != self.track_id {
      self.track_id = track_id.clone();
      let doc = track_id
        .as_deref()
        .and_then(|id| {
          runtime
            .library_snapshot()
            .tracks()
            .iter()
            .find(|t| t.id == id)
            .cloned()
        })
        .and_then(|track: Track| runtime.lyrics_local(&track));
      let song = doc
        .as_ref()
        .map(|doc| doc.to_song(prefs.lyrics_offset_ms))
        .unwrap_or_else(|| crate::shared::ui::lyrics::Song::new(Vec::new()));
      self.lyrics.update(cx, |lyrics, cx| {
        lyrics.set_song(song, cx);
        lyrics.set_fog(prefs.lyrics_fog, cx);
        lyrics.set_pinned_top(self.layout == LyricsLayout::Karaoke, cx);
        lyrics.set_footer(true, cx);
        lyrics.set_rate(playback.speed.max(0.5) as f64, cx);
      });
      self.doc = doc;
    }
    self.lyrics.update(cx, |lyrics, cx| {
      lyrics.set_playback(playback.position_ms as f64, playback.playing, cx);
      lyrics.set_rate(playback.speed.max(0.5) as f64, cx);
    });
  }

  fn apply_layout(&mut self, cx: &mut Context<Self>) {
    let prefs = liner::runtime().prefs();
    let layout = self.layout;
    self.lyrics.update(cx, |lyrics, cx| {
      lyrics.set_fog(prefs.lyrics_fog && layout != LyricsLayout::Focus, cx);
      lyrics.set_pinned_top(layout == LyricsLayout::Karaoke, cx);
    });
  }
}

impl Render for NowPlaying {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    self.sync(cx);
    let runtime = liner::runtime();
    let appearance = window.appearance();
    let palette = runtime.palette(appearance);
    let playback = runtime.player.snapshot();
    let track = playback.track.clone();
    let title: SharedString = track
      .as_ref()
      .map(|t| t.title.clone())
      .unwrap_or_else(|| "Aucune lecture en cours".to_string())
      .into();
    let artist: SharedString = track
      .as_ref()
      .map(|t| {
        if t.artist.trim().is_empty() {
          "Artiste inconnu".to_string()
        } else {
          t.artist.clone()
        }
      })
      .unwrap_or_default()
      .into();
    let album: SharedString = track
      .as_ref()
      .map(|t| t.album.clone())
      .unwrap_or_default()
      .into();
    let cover = track
      .as_ref()
      .and_then(|t| t.cover.as_ref())
      .and_then(|cover| {
        let path = std::path::Path::new(cover);
        path
          .is_file()
          .then(|| gpui::ImageSource::from(path.to_path_buf()))
      });
    let percent = {
      let gain = playback.gain.max(0.);
      if gain <= 1. {
        gain.sqrt() * 100.
      } else {
        100. + (gain - 1.) * 100.
      }
    };
    let position = format_time(playback.position_ms);
    let duration = format_time(if playback.duration_ms > 0 {
      playback.duration_ms
    } else {
      track.as_ref().map_or(0, |t| t.duration_ms)
    });
    let playing = playback.playing;
    let has_track = track.is_some();
    let progress = if playback.duration_ms > 0 {
      (playback.position_ms as f32 / playback.duration_ms as f32).clamp(0., 1.)
    } else {
      0.
    };
    let watermark = runtime.watermark();
    let lyrics_clone = self.lyrics.clone();
    let muted = palette.muted;
    let fg = palette.foreground;

    div()
      .id("now-playing")
      .occlude()
      .absolute()
      .inset_0()
      .flex()
      .flex_col()
      .bg(palette.canvas)
      .text_color(fg)
      .child(
        // Barre supérieure
        div()
          .h(px(48.))
          .flex_shrink_0()
          .px(px(20.))
          .flex()
          .items_center()
          .justify_between()
          .border_b_1()
          .border_color(palette.line)
          .child(
            div()
              .text_size(px(12.))
              .font_weight(FontWeight::SEMIBOLD)
              .text_color(muted)
              .child("EN COURS DE LECTURE"),
          )
          .child({
            let close = self.close.clone();
            div()
              .id("now-playing-close")
              .role(Role::Button)
              .tab_index(0)
              .cursor_pointer()
              .h(px(28.))
              .px(px(12.))
              .rounded(px(8.))
              .flex()
              .items_center()
              .bg(palette.hover)
              .text_color(fg)
              .text_size(px(12.))
              .hover(|style| style.opacity(0.86))
              .on_click(move |_, _, cx| {
                if let Some(close) = &close {
                  close(cx);
                }
              })
              .child("Fermer")
          }),
      )
      .child(
        div()
          .flex_1()
          .min_h_0()
          .flex()
          .child(
            // Colonne pochette + infos + transport
            div()
              .w(px(360.))
              .flex_shrink_0()
              .h_full()
              .flex()
              .flex_col()
              .gap(px(16.))
              .p(px(24.))
              .border_r_1()
              .border_color(palette.line)
              .child(
                div()
                  .w_full()
                  .aspect_ratio(1.)
                  .rounded(px(16.))
                  .overflow_hidden()
                  .bg(palette.surface)
                  .flex()
                  .items_center()
                  .justify_center()
                  .when_some(cover, |art, source| {
                    art.child(gpui::img(source).size_full())
                  }),
              )
              .child(
                div()
                  .flex()
                  .flex_col()
                  .gap(px(4.))
                  .child(
                    div()
                      .truncate()
                      .text_size(px(22.))
                      .font_weight(FontWeight::BOLD)
                      .child(title),
                  )
                  .child(
                    div()
                      .truncate()
                      .text_size(px(14.))
                      .text_color(muted)
                      .child(artist),
                  )
                  .when(!album.is_empty(), |col| {
                    col.child(
                      div()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(muted)
                        .child(album),
                    )
                  }),
              )
              .child(
                div()
                  .h(px(4.))
                  .w_full()
                  .rounded(px(2.))
                  .bg(palette.line)
                  .child(
                    div()
                      .h_full()
                      .w(gpui::relative(progress))
                      .rounded(px(2.))
                      .bg(palette.accent),
                  ),
              )
              .child(
                div()
                  .flex()
                  .justify_between()
                  .text_size(px(11.))
                  .text_color(muted)
                  .child(position)
                  .child(duration),
              )
              .child(
                div()
                  .flex()
                  .items_center()
                  .justify_center()
                  .gap(px(10.))
                  .child(transport_button(
                    if playback.shuffle { "⤨" } else { "⤨" },
                    playback.shuffle,
                    palette,
                    move |_| {
                      liner::runtime().player.toggle_shuffle();
                    },
                  ))
                  .child(transport_button("⏮", false, palette, move |_| {
                    liner::runtime().player.previous();
                  }))
                  .child(
                    transport_button(
                      if playing { "⏸" } else { "▶" },
                      true,
                      palette,
                      move |_| {
                        if !has_track {
                          let tracks = liner::runtime().wave_tracks();
                          if !tracks.is_empty() {
                            liner::runtime().play_shuffled(&tracks);
                          }
                        } else {
                          liner::runtime().player.toggle_pause();
                        }
                      },
                    )
                    .when(false, |b| b),
                  )
                  .child(transport_button("⏭", false, palette, move |_| {
                    liner::runtime().player.next();
                  }))
                  .child(transport_button(
                    "↻",
                    playback.repeat != liner::player::Repeat::Off,
                    palette,
                    move |_| {
                      liner::runtime().player.cycle_repeat();
                    },
                  )),
              )
              .child(
                div()
                  .flex()
                  .items_center()
                  .justify_between()
                  .text_size(px(12.))
                  .text_color(muted)
                  .child(format!("Volume {percent:.0} %"))
                  .when(percent > 100.5, |row| {
                    row.child(
                      div()
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .bg(palette.warning)
                        .text_color(rgb(0x1c1404))
                        .text_size(px(11.))
                        .child("⚠ Oreilles"),
                    )
                  }),
              )
              .when(percent > 100.5, |col| {
                col.child(
                  div()
                    .text_size(px(11.))
                    .line_height(px(15.))
                    .text_color(palette.warning)
                    .child(
                      "Au-dessus de 100 %, le volume peut abîmer l'audition. \
                       Le limiteur Liner arrondit les crêtes ; baissez le niveau \
                       dès que ça devient désagréable.",
                    ),
                )
              })
              .when_some(watermark, |col, (text, opacity)| {
                col.child(
                  div()
                    .mt_auto()
                    .text_size(px(11.))
                    .text_color(palette.muted)
                    .opacity((opacity + 0.25).clamp(0.2, 1.))
                    .child(text),
                )
              }),
          )
          .child(
            // Colonne paroles
            div()
              .flex_1()
              .min_w_0()
              .h_full()
              .flex()
              .flex_col()
              .child(
                div()
                  .flex_shrink_0()
                  .px(px(20.))
                  .py(px(10.))
                  .flex()
                  .items_center()
                  .gap(px(6.))
                  .border_b_1()
                  .border_color(palette.line)
                  .children(LyricsLayout::ALL.into_iter().map(|layout| {
                    let active = layout == self.layout;
                    div()
                      .id(SharedString::from(format!(
                        "lyrics-layout-{}",
                        layout.label()
                      )))
                      .role(Role::Button)
                      .tab_index(0)
                      .cursor_pointer()
                      .h(px(28.))
                      .px(px(12.))
                      .rounded(px(8.))
                      .flex()
                      .items_center()
                      .text_size(px(12.))
                      .font_weight(if active {
                        FontWeight::SEMIBOLD
                      } else {
                        FontWeight::NORMAL
                      })
                      .when(active, |chip| {
                        chip.bg(palette.accent).text_color(palette.accent_ink)
                      })
                      .when(!active, |chip| chip.bg(palette.surface).text_color(muted))
                      .hover(|style| style.opacity(0.86))
                      .on_click(move |_, _, cx| {
                        liner::runtime().update_prefs(|prefs| prefs.lyrics_layout = layout);
                        cx.refresh_windows();
                      })
                      .child(layout.label())
                  })),
              )
              .child(
                div()
                  .flex_1()
                  .min_h_0()
                  .when(self.doc.is_none(), |area| {
                    area.flex().items_center().justify_center().child(
                      div()
                        .text_size(px(14.))
                        .text_color(muted)
                        .child("Aucune parole synchronisée pour ce morceau."),
                    )
                  })
                  .child(
                    div()
                      .size_full()
                      .when(self.doc.is_some(), |area| area.child(lyrics_clone)),
                  ),
              ),
          ),
      )
  }
}

fn format_time(ms: u64) -> String {
  let seconds = ms / 1000;
  format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn transport_button(
  glyph: &'static str,
  active: bool,
  palette: crate::features::liner::themes::ThemePalette,
  on_click: impl Fn(&mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
  div()
    .id(SharedString::from(format!("transport-{glyph}")))
    .role(Role::Button)
    .tab_index(0)
    .cursor_pointer()
    .w(px(40.))
    .h(px(40.))
    .rounded(px(20.))
    .flex()
    .items_center()
    .justify_center()
    .text_size(px(16.))
    .when(active, |b| {
      b.bg(palette.accent).text_color(palette.accent_ink)
    })
    .when(!active, |b| {
      b.bg(palette.surface).text_color(palette.foreground)
    })
    .hover(|style| style.opacity(0.86))
    .on_click(move |_, _, cx| {
      on_click(cx);
      cx.refresh_windows();
    })
    .child(glyph)
}

/// Émet la position demandée par un clic sur une ligne de paroles.
pub fn seek_from_lyrics(event: &Seek) {
  liner::runtime().player.seek(event.0.max(0.) as u64);
}
