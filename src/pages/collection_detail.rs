use std::rc::Rc;

use gpui::{
  App, Div, FontWeight, IntoElement, RenderOnce, Rgba, Role, SharedString, Window, div,
  linear_color_stop, linear_gradient, prelude::*, px, rgb, svg,
};

use super::library::soft_cover;
use crate::{
  features::navigation::Collection,
  shared::{
    motion::Frame,
    ui::{FRAME_INSET, PageContext, SIDEBAR_WIDTH, window_colors},
  },
};

#[derive(Clone)]
struct Artwork {
  asset: &'static str,
  soft: &'static str,
}

struct Track {
  title: SharedString,
  artist: SharedString,
  duration: SharedString,
  artwork: Option<Artwork>,
}

/// shared album and playlist layout. the caller owns data and navigation
struct Detail {
  title: SharedString,
  byline: Option<SharedString>,
  facts: Vec<SharedString>,
  artwork: Option<Artwork>,
  artwork_tint: Rgba,
  tracks: Vec<Track>,
  source: Rc<Vec<crate::features::liner::library::Track>>,
  empty_hint: &'static str,
}

#[derive(IntoElement)]
struct CollectionPage {
  detail: Detail,
  motion: Frame,
  context: PageContext,
}

pub fn collection(kind: Collection, motion: Frame, context: PageContext) -> impl IntoElement {
  // cover colors ignore the app accent. light artwork uses
  // the likes palette from main at 188cbe88
  let (artwork, tint) = match (kind, context.dark()) {
    (Collection::Liked, false) => (
      light_art(
        "library/likes-cover-light.png",
        "library/likes-cover-light-soft.png",
      ),
      0x8274d2,
    ),
    (Collection::Cached, false) => (
      light_art(
        "library/cached-songs-cover-light.png",
        "library/cached-songs-cover-light-soft.png",
      ),
      0xc47650,
    ),
    (Collection::Local, false) => (
      light_art(
        "library/local-files-cover-light.png",
        "library/local-files-cover-light-soft.png",
      ),
      0x58a8ad,
    ),
    (Collection::Liked, true) => (stock_art(kind), 0x423e80),
    (Collection::Cached, true) => (stock_art(kind), 0x874732),
    (Collection::Local, true) => (stock_art(kind), 0x355d64),
  };
  let runtime = crate::features::liner::runtime();
  let library = runtime.library_snapshot();
  let source = match kind {
    Collection::Liked => library.liked_tracks(),
    Collection::Cached => library.cached_tracks(),
    Collection::Local => library.local_tracks(),
  };
  let total_ms: u64 = source.iter().map(|track| track.duration_ms).sum();
  let tracks = source
    .iter()
    .map(|track| Track {
      title: track.title.clone().into(),
      artist: if track.artist.trim().is_empty() {
        "Artiste inconnu".into()
      } else {
        track.artist.clone().into()
      },
      duration: track.display_duration().into(),
      artwork: None,
    })
    .collect();
  let minutes = total_ms / 60_000;
  let mut facts: Vec<SharedString> = Vec::new();
  if minutes > 0 {
    facts.push(format!("{minutes} min").into());
  }
  let empty_hint = match kind {
    Collection::Liked => "Touchez le cœur d'un morceau pour le retrouver ici.",
    Collection::Cached => "Les extraits Spotify écoutés apparaissent ici, même hors-ligne.",
    Collection::Local => {
      "Ajoutez un dossier musical dans Réglages › Stockage puis lancez l'analyse."
    }
  };
  CollectionPage {
    detail: Detail {
      title: kind.title().into(),
      byline: None,
      facts,
      artwork: Some(artwork),
      artwork_tint: rgb(tint),
      tracks,
      source: Rc::new(source),
      empty_hint,
    },
    motion,
    context,
  }
}

fn stock_art(kind: Collection) -> Artwork {
  Artwork {
    asset: kind.cover(),
    soft: soft_cover(kind),
  }
}

fn light_art(asset: &'static str, soft: &'static str) -> Artwork {
  Artwork { asset, soft }
}

struct Palette {
  ink: Rgba,
  secondary: Rgba,
  affordance: Rgba,
  primary_fill: Rgba,
  primary_ink: Rgba,
  line: Rgba,
  tint: Rgba,
}

fn mix(a: Rgba, b: Rgba, fraction: f32) -> Rgba {
  let lerp = |x, y| x + (y - x) * fraction;
  Rgba {
    r: lerp(a.r, b.r),
    g: lerp(a.g, b.g),
    b: lerp(a.b, b.b),
    a: 1.,
  }
}

impl Palette {
  fn new(context: PageContext, hue: Rgba) -> Self {
    let window = window_colors(context.appearance);
    if context.dark() {
      Self {
        ink: window.foreground,
        secondary: rgb(0xb3b4be),
        affordance: gpui::rgba(0xffffff12),
        primary_fill: rgb(0x474852),
        primary_ink: rgb(0xd0d0d7),
        line: gpui::rgba(0xffffff10),
        tint: mix(window.panel, hue, 0.6),
      }
    } else {
      Self {
        ink: window.foreground,
        secondary: rgb(0x545665),
        affordance: gpui::rgba(0x1114250d),
        primary_fill: rgb(0xd9dae3),
        primary_ink: rgb(0x4e5060),
        line: gpui::rgba(0x11142516),
        tint: mix(window.panel, hue, 0.35),
      }
    }
  }
}

fn metrics(width: f32) -> (f32, f32, f32) {
  if width < 430. {
    (16., 92., 32.)
  } else {
    (24., 140., 44.)
  }
}

impl RenderOnce for CollectionPage {
  fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
    let width = f32::from(window.viewport_size().width) - SIDEBAR_WIDTH - 3. * FRAME_INSET;
    let (gutter, cover, title_size) = metrics(width);
    let color = Palette::new(self.context, self.detail.artwork_tint);
    let motion = self.motion;
    let Detail {
      title,
      byline,
      facts,
      artwork,
      tracks,
      source,
      empty_hint,
      ..
    } = self.detail;
    let active_id = crate::features::liner::runtime()
      .player
      .snapshot()
      .track
      .map(|track| track.id);
    let has_tracks = !source.is_empty();
    let play_source = source.clone();
    let shuffle_source = source.clone();
    let subtitle = metadata(byline, facts, tracks.len());
    let has_cover = artwork.is_some();
    let artwork = artwork.map(|image| {
      motion
        .artwork(image.asset, image.soft, 6.)
        .size(px(cover))
        .flex_shrink_0()
    });
    let hero = div()
      .w_full()
      .flex_shrink_0()
      .flex()
      .flex_col()
      .gap(px(16.))
      .px(px(gutter))
      .pt(px(24.))
      .pb(px(20.))
      .rounded_t(px(14.))
      .when(has_cover, |hero| {
        hero.bg(linear_gradient(
          180.,
          linear_color_stop(color.tint, 0.42),
          linear_color_stop(
            Rgba {
              a: 0.,
              ..color.tint
            },
            1.,
          ),
        ))
      })
      .child(
        div()
          .min_w_0()
          .flex()
          .items_end()
          .gap(px(if width < 430. { 14. } else { 20. }))
          .children(artwork)
          .child(
            div()
              .flex_1()
              .min_w_0()
              .flex()
              .flex_col()
              .gap(px(6.))
              .pb(px(2.))
              .child(
                div()
                  .id("collection-title")
                  .role(Role::Heading)
                  .aria_label(title.clone())
                  .truncate()
                  .font_weight(FontWeight::MEDIUM)
                  .text_size(px(title_size))
                  .line_height(px((title_size * 1.25).ceil()))
                  .child(motion.label(title)),
              )
              .child(
                div()
                  .truncate()
                  .text_size(px(13.))
                  .line_height(px(18.))
                  .text_color(color.secondary)
                  .child(motion.label(subtitle)),
              ),
          ),
      )
      .child(
        div()
          .flex()
          .items_center()
          .gap(px(8.))
          .child(action_button(
            "Tout lire",
            "home/play.svg",
            Some("Tout lire"),
            true,
            has_tracks,
            &color,
            motion,
            move |cx| {
              crate::features::liner::runtime().play_tracks(&play_source, 0);
              cx.refresh_windows();
            },
          ))
          .child(action_button(
            "Aléatoire",
            "library/shuffle.svg",
            None,
            false,
            has_tracks,
            &color,
            motion,
            move |cx| {
              crate::features::liner::runtime().play_shuffled(&shuffle_source);
              cx.refresh_windows();
            },
          )),
      );
    let body = if tracks.is_empty() {
      div()
        .w_full()
        .h(px(230.))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .child(
          svg()
            .path("settings/shortcuts/PlaylistFill.svg")
            .size(px(34.))
            .text_color(color.secondary)
            .opacity(0.65),
        )
        .child(
          div()
            .text_size(px(15.))
            .font_weight(FontWeight::MEDIUM)
            .child(motion.label("Aucun morceau pour l'instant")),
        )
        .child(
          div()
            .max_w(px(360.))
            .text_center()
            .text_size(px(12.5))
            .line_height(px(18.))
            .text_color(color.secondary)
            .child(motion.label(empty_hint)),
        )
    } else {
      div()
        .w_full()
        .flex()
        .flex_col()
        .px(px(gutter))
        .pb(px(24.))
        .child(
          div()
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(30.))
            .text_size(px(12.))
            .text_color(color.secondary)
            .border_b_1()
            .border_color(color.line)
            .child(div().w(px(25.)).text_center().child("#"))
            .child(div().flex_1().child("Titre"))
            .child(div().w(px(52.)).text_right().child("Durée")),
        )
        .children(tracks.into_iter().enumerate().map(|(index, track)| {
          let active = source
            .get(index)
            .is_some_and(|item| active_id.as_deref() == Some(item.id.as_str()));
          let queue = source.clone();
          track_row(index, track, &color, motion, active, move |cx| {
            crate::features::liner::runtime().play_tracks(&queue, index);
            cx.refresh_windows();
          })
        }))
    };
    div()
      .id("collection-detail")
      .size_full()
      .overflow_y_scroll()
      .text_color(color.ink)
      .flex()
      .flex_col()
      .child(hero)
      .child(body)
  }
}

fn metadata(
  byline: Option<SharedString>,
  mut facts: Vec<SharedString>,
  track_count: usize,
) -> String {
  if facts.is_empty() {
    facts.push(song_count(track_count).into());
  }
  byline
    .into_iter()
    .chain(facts)
    .map(|part| part.to_string())
    .collect::<Vec<_>>()
    .join(" · ")
}

fn song_count(count: usize) -> String {
  match count {
    0 => "0 morceau".into(),
    1 => "1 morceau".into(),
    _ => format!("{count} morceaux"),
  }
}

#[allow(clippy::too_many_arguments)]
fn action_button(
  label: &'static str,
  icon: &'static str,
  title: Option<&'static str>,
  primary: bool,
  enabled: bool,
  color: &Palette,
  motion: Frame,
  on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
  div()
    .id(label)
    .role(Role::Button)
    .aria_label(label)
    .h(px(32.))
    .rounded(px(9.))
    .flex()
    .items_center()
    .justify_center()
    .gap(px(6.))
    .bg(if primary {
      color.primary_fill
    } else {
      color.affordance
    })
    .text_color(color.primary_ink)
    .text_size(px(13.))
    .font_weight(FontWeight::MEDIUM)
    .when(enabled, |button| {
      button.cursor_pointer().hover(|style| style.opacity(0.86))
    })
    .when(!enabled, |button| button.opacity(0.45))
    .when(title.is_some(), |button| button.px(px(18.)))
    .when(title.is_none(), |button| button.w(px(52.)))
    .when(enabled, |button| {
      button.on_click(move |_, _, cx| on_click(cx))
    })
    .child(svg().path(icon).size(px(16.)).text_color(color.primary_ink))
    .children(title.map(|title| motion.label(title)))
}

fn track_row(
  index: usize,
  track: Track,
  color: &Palette,
  motion: Frame,
  active: bool,
  on_click: impl Fn(&mut App) + 'static,
) -> gpui::Stateful<Div> {
  let title_color = if active { color.ink } else { color.ink };
  div()
    .id(("collection-track", index))
    .role(Role::Button)
    .tab_index(0)
    .cursor_pointer()
    .h(px(48.))
    .w_full()
    .flex()
    .items_center()
    .gap(px(12.))
    .px(px(6.))
    .mr(px(-6.))
    .rounded(px(8.))
    .hover(|style| style.bg(color.affordance))
    .when(active, |row| row.bg(color.affordance))
    .border_b_1()
    .border_color(color.line)
    .on_click(move |_, _, cx| on_click(cx))
    .child(
      div()
        .w(px(25.))
        .text_center()
        .text_color(if active {
          color.primary_ink
        } else {
          color.secondary
        })
        .text_size(px(12.))
        .child((index + 1).to_string()),
    )
    .children(track.artwork.map(|art| {
      motion
        .artwork(art.asset, art.soft, 4.)
        .size(px(32.))
        .flex_shrink_0()
    }))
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
            .line_height(px(18.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(title_color)
            .child(motion.label(track.title)),
        )
        .child(
          div()
            .truncate()
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(color.secondary)
            .child(motion.label(track.artist)),
        ),
    )
    .child(
      div()
        .w(px(52.))
        .text_right()
        .text_size(px(12.))
        .text_color(color.secondary)
        .child(motion.label(track.duration)),
    )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn reference_geometry_adapts_to_compact_width() {
    assert_eq!(metrics(860.), (24., 140., 44.));
    assert_eq!(metrics(360.), (16., 92., 32.));
    assert_eq!(song_count(0), "0 morceau");
    assert_eq!(song_count(1), "1 morceau");
    assert_eq!(song_count(3), "3 morceaux");
  }

  #[test]
  fn shared_metadata_does_not_duplicate_album_or_playlist_facts() {
    assert_eq!(
      metadata(
        Some("Artist".into()),
        vec!["2026".into(), "7 tracks".into(), "13 min".into()],
        7
      ),
      "Artist · 2026 · 7 tracks · 13 min"
    );
    assert_eq!(
      metadata(Some("Owner".into()), vec![], 3),
      "Owner · 3 morceaux"
    );
    assert_eq!(metadata(None, vec![], 0), "0 morceau");
  }

  #[test]
  fn cover_color_tints_light_and_dark_without_inverting_contrast() {
    let hue = rgb(0x423e80);
    let context = |appearance| PageContext {
      show_cached: true,
      appearance,
      accent: crate::shared::ui::AccentTones {
        fill: hue,
        ink: hue,
        text: hue,
      },
    };
    let (light, dark) = (
      Palette::new(context(gpui::WindowAppearance::Light), hue),
      Palette::new(context(gpui::WindowAppearance::Dark), hue),
    );
    assert!(dark.tint.b > dark.tint.r && light.tint.b > light.tint.r);
    assert!(dark.tint.r < dark.ink.r && light.ink.r < light.tint.r);
  }
}
