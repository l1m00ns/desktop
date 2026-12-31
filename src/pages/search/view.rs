use std::collections::BTreeMap;

use gpui::{
  AnyElement, App, Div, Entity, IntoElement, RenderOnce, Role, SharedString, Stateful, Window, div,
  prelude::*, px, rgb, rgba, svg,
};
use gpui_base::input::{Input, InputEditorStyle};

use super::{Filter, SearchState};
use crate::{
  features::{
    i18n::{GENRES, Language, current, genre_label, t, t_in},
    liner::{self, library::Track},
  },
  shared::motion::Frame,
};

const GUTTER: f32 = 28.;

#[derive(IntoElement)]
pub struct SearchPage {
  pub state: Entity<SearchState>,
  pub exiting: bool,
  pub motion: Frame,
  pub appearance: gpui::WindowAppearance,
}

struct Results {
  tracks: Vec<Track>,
  artists: Vec<(String, Vec<Track>)>,
  albums: Vec<(String, String, Vec<Track>)>,
  playlists: Vec<(String, String, Vec<Track>)>,
}

pub(super) fn filter_label(filter: Filter, lang: Language) -> &'static str {
  match filter {
    Filter::All => t_in(lang, "search.filter.all"),
    Filter::Tracks => t_in(lang, "search.filter.tracks"),
    Filter::Artists => t_in(lang, "search.filter.artists"),
    Filter::Albums => t_in(lang, "search.filter.albums"),
    Filter::Playlists => t_in(lang, "search.filter.playlists"),
  }
}

fn collect(library: &liner::Library) -> Results {
  let tracks = library.local_tracks();
  let mut artists: BTreeMap<String, Vec<Track>> = BTreeMap::new();
  let mut albums: BTreeMap<(String, String), Vec<Track>> = BTreeMap::new();
  for track in &tracks {
    let artist = if track.artist.trim().is_empty() {
      t("search.unknown_artist").to_string()
    } else {
      track.artist.clone()
    };
    let album = if track.album.trim().is_empty() {
      t("search.unknown_album").to_string()
    } else {
      track.album.clone()
    };
    artists
      .entry(artist.clone())
      .or_default()
      .push(track.clone());
    albums
      .entry((album, artist))
      .or_default()
      .push(track.clone());
  }
  let playlists = library
    .playlists()
    .iter()
    .map(|p| (p.id.clone(), p.name.clone(), library.playlist_tracks(&p.id)))
    .collect();
  Results {
    tracks,
    artists: artists.into_iter().collect(),
    albums: albums
      .into_iter()
      .map(|((album, artist), tracks)| (album, artist, tracks))
      .collect(),
    playlists,
  }
}

fn matches(text: &str, query: &str) -> bool {
  text.to_lowercase().contains(query)
}

fn filtered(results: &Results, query: &str) -> Results {
  let query = query.trim().to_lowercase();
  Results {
    tracks: results
      .tracks
      .iter()
      .filter(|track| {
        matches(&track.title, &query)
          || matches(&track.artist, &query)
          || matches(&track.album, &query)
          || matches(&track.genre, &query)
      })
      .cloned()
      .collect(),
    artists: results
      .artists
      .iter()
      .filter(|(name, _)| matches(name, &query))
      .cloned()
      .collect(),
    albums: results
      .albums
      .iter()
      .filter(|(album, artist, _)| matches(album, &query) || matches(artist, &query))
      .cloned()
      .collect(),
    playlists: results
      .playlists
      .iter()
      .filter(|(_, name, _)| matches(name, &query))
      .cloned()
      .collect(),
  }
}

impl RenderOnce for SearchPage {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let runtime = liner::runtime();
    let palette = runtime.palette(self.appearance);
    let lang = current();
    let prefs = runtime.prefs();
    let library = runtime.library_snapshot();
    let state = self.state.read(cx);
    let query = state.query.clone();
    let filter = state.filter;
    let history: Vec<String> = state.history.items().to_vec();
    let input = state.input.clone();
    let needs_focus = !state.focused_once && !self.exiting;
    drop(state);
    if needs_focus {
      self.state.update(cx, |state, cx| {
        state.focused_once = true;
        state.input.update(cx, |input, cx| {
          input.set_editor_style(InputEditorStyle {
            foreground: palette.foreground.into(),
            caret: palette.accent.into(),
            muted_foreground: palette.muted.into(),
            ..Default::default()
          });
          input.focus(window, cx);
        });
      });
    }

    let meter = div()
      .h(px(4.))
      .w(px(72.))
      .rounded(px(2.))
      .bg(palette.accent);

    let header = div()
      .flex()
      .flex_col()
      .gap(px(8.))
      .child(meter)
      .child(
        div()
          .text_size(px(12.))
          .font_weight(gpui::FontWeight::SEMIBOLD)
          .text_color(palette.muted)
          .child(t("search.kicker")),
      )
      .child(
        div()
          .font_family(crate::shared::ui::DISPLAY_FONT)
          .text_size(px(38.))
          .font_weight(gpui::FontWeight::BOLD)
          .line_height(px(44.))
          .text_color(palette.foreground)
          .child(t("search.title")),
      )
      .child(
        div()
          .text_size(px(14.))
          .text_color(palette.muted)
          .child(t("search.subtitle")),
      );

    let clear = input.read(cx).value();
    let state_clear = self.state.clone();
    let input_clear = input.clone();
    let field = div()
      .id("search-field")
      .w_full()
      .min_w(px(0.))
      .overflow_hidden()
      .flex()
      .items_center()
      .gap(px(12.))
      .h(px(56.))
      .px(px(18.))
      .rounded(px(16.))
      .bg(palette.surface)
      .border_1()
      .border_color(palette.line)
      .child(
        svg()
          .path("navigation/search-line.svg")
          .size(px(20.))
          .text_color(palette.muted),
      )
      .child(
        div()
          .flex_1()
          .min_w(px(0.))
          .overflow_hidden()
          .font_family(crate::shared::ui::UI_FONT)
          .text_size(px(17.))
          .text_color(palette.foreground)
          .child(Input::new(&input)),
      )
      .when(!clear.is_empty(), |field| {
        field.child(
          div()
            .id("search-clear")
            .role(Role::Button)
            .aria_label("clear")
            .cursor_pointer()
            .size(px(28.))
            .rounded(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .bg(palette.hover)
            .text_color(palette.muted)
            .on_click(move |_, window, cx| {
              input_clear.update(cx, |input, cx| input.set_value("", window, cx));
              state_clear.update(cx, |state, cx| {
                state.query.clear();
                cx.notify();
              });
            })
            .child("×"),
        )
      });

    let chips = div()
      .flex()
      .flex_wrap()
      .gap(px(8.))
      .children(Filter::ALL.into_iter().map(|candidate| {
        let selected = candidate == filter;
        let state = self.state.clone();
        div()
          .id(format!("search-filter-{}", filter_label(candidate, lang)))
          .role(Role::Button)
          .aria_selected(selected)
          .tab_index(0)
          .cursor_pointer()
          .h(px(32.))
          .px(px(16.))
          .rounded(px(16.))
          .flex()
          .items_center()
          .text_size(px(13.))
          .font_weight(gpui::FontWeight::MEDIUM)
          .when(selected, |chip| {
            chip.bg(palette.accent).text_color(palette.accent_ink)
          })
          .when(!selected, |chip| {
            chip
              .bg(palette.surface)
              .text_color(palette.foreground)
              .hover(|style| style.bg(palette.hover))
          })
          .on_click(move |_, _, cx| {
            state.update(cx, |state, cx| {
              state.filter = candidate;
              cx.notify();
            });
          })
          .child(filter_label(candidate, lang))
      }));

    let results = collect(&library);
    let trimmed = query.trim().to_string();
    let content: AnyElement = if trimmed.is_empty() {
      empty_state(
        &self.state,
        &history,
        &prefs.favorite_genres,
        &results,
        &palette,
        lang,
        self.exiting,
      )
      .into_any_element()
    } else {
      let found = filtered(&results, &trimmed);
      result_view(
        &found,
        filter,
        &palette,
        lang,
        self.exiting,
        &prefs,
        &trimmed,
      )
      .into_any_element()
    };

    let _ = t;
    div()
      .id("search-page")
      .size_full()
      .font_family(crate::shared::ui::UI_FONT)
      .w_full()
      .min_w(px(0.))
      .overflow_y_scroll()
      .flex()
      .flex_col()
      .gap(px(20.))
      .px(px(GUTTER))
      .py(px(24.))
      .child(header)
      .child(field)
      .child(chips)
      .child(content)
      .into_any_element()
  }
}

fn chip_button(
  id: String,
  label: impl Into<SharedString>,
  palette: &liner::ThemePalette,
  on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
  div()
    .id(id)
    .role(Role::Button)
    .tab_index(0)
    .cursor_pointer()
    .h(px(32.))
    .px(px(14.))
    .rounded(px(16.))
    .flex()
    .items_center()
    .text_size(px(13.))
    .bg(palette.surface)
    .text_color(palette.foreground)
    .hover(|style| style.bg(palette.hover))
    .on_click(move |_, window, cx| on_click(window, cx))
    .child(label.into())
}

fn section_title(text: impl Into<SharedString>, palette: &liner::ThemePalette) -> Div {
  div()
    .text_size(px(13.))
    .font_weight(gpui::FontWeight::SEMIBOLD)
    .text_color(palette.muted)
    .child(text.into())
}

fn empty_state(
  state: &Entity<SearchState>,
  history: &[String],
  favorites: &[String],
  results: &Results,
  palette: &liner::ThemePalette,
  lang: Language,
  exiting: bool,
) -> Div {
  let recent = if history.is_empty() {
    div().into_any_element()
  } else {
    let state = state.clone();
    div()
      .flex()
      .flex_col()
      .gap(px(10.))
      .child(section_title(t_in(lang, "search.recent"), palette))
      .child(
        div()
          .flex()
          .flex_wrap()
          .gap(px(8.))
          .children(history.iter().map(|item| {
            let value = item.clone();
            let state = state.clone();
            chip_button(
              format!("search-recent-{item}"),
              item.clone(),
              palette,
              move |window, cx| {
                if !exiting {
                  state.update(cx, |state, cx| {
                    state.select(&value, window, cx);
                    cx.notify();
                  });
                }
              },
            )
          })),
      )
      .into_any_element()
  };

  let genres: Vec<&str> = if favorites.is_empty() {
    GENRES.iter().take(8).copied().collect()
  } else {
    favorites
      .iter()
      .filter_map(|id| GENRES.iter().find(|g| **g == id.as_str()).copied())
      .collect()
  };
  let genre_section = div()
    .flex()
    .flex_col()
    .gap(px(10.))
    .child(section_title(t_in(lang, "search.genres"), palette))
    .child(
      div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .children(genres.into_iter().map(|id| {
          let state = state.clone();
          let value = genre_label(id).to_string();
          chip_button(
            format!("search-genre-{id}"),
            value.clone(),
            palette,
            move |window, cx| {
              if !exiting {
                state.update(cx, |state, cx| {
                  state.select(&value, window, cx);
                  cx.notify();
                });
              }
            },
          )
        })),
    );

  let picks: Vec<(&str, String, Vec<Track>)> = {
    let library = liner::runtime().library_snapshot();
    vec![
      (
        "search-pick-liked",
        t_in(lang, "search.liked").to_string(),
        library.liked_tracks(),
      ),
      (
        "search-pick-local",
        format!("{} · {}", t_in(lang, "nav.library"), results.tracks.len()),
        results.tracks.clone(),
      ),
    ]
  };

  let quick = div()
    .flex()
    .flex_col()
    .gap(px(10.))
    .child(section_title(t_in(lang, "search.quick"), palette))
    .child(
      div()
        .flex()
        .flex_wrap()
        .gap(px(12.))
        .children(picks.into_iter().map(|(id, label, tracks)| {
          let count = tracks.len();
          div()
            .id(id)
            .role(Role::Button)
            .tab_index(0)
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(18.))
            .py(px(14.))
            .min_w(px(180.))
            .rounded(px(14.))
            .bg(palette.surface)
            .border_1()
            .border_color(palette.line)
            .hover(|style| style.bg(palette.hover))
            .when(!exiting, |card| {
              card.on_click(move |_, _, cx| {
                if count > 0 {
                  liner::runtime().play_tracks(&tracks, 0);
                  cx.refresh_windows();
                }
              })
            })
            .child(
              div()
                .text_size(px(14.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(palette.foreground)
                .child(label),
            )
            .child(
              div()
                .text_size(px(12.))
                .text_color(palette.muted)
                .child(format!("{count}")),
            )
        })),
    );

  div()
    .flex()
    .flex_col()
    .gap(px(22.))
    .child(recent)
    .child(quick)
    .child(genre_section)
}

fn result_view(
  found: &Results,
  filter: Filter,
  palette: &liner::ThemePalette,
  lang: Language,
  exiting: bool,
  prefs: &liner::Prefs,
  query: &str,
) -> Div {
  let total = found.tracks.len() + found.artists.len() + found.albums.len() + found.playlists.len();
  let mut column = div().flex().flex_col().gap(px(24.));
  if total == 0 {
    return column.child(
      div()
        .py(px(40.))
        .text_center()
        .text_color(palette.muted)
        .child(format!("{} « {query} »", t_in(lang, "search.empty"))),
    );
  }

  if matches!(filter, Filter::All | Filter::Tracks) && !found.tracks.is_empty() {
    let queue = found.tracks.clone();
    let rows = div()
      .flex()
      .flex_col()
      .gap(px(2.))
      .children(found.tracks.iter().enumerate().map(|(index, track)| {
        let queue = queue.clone();
        track_row(track, index, queue, palette, exiting, prefs, lang)
      }));
    column = column.child(
      div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
          div()
            .flex()
            .items_center()
            .justify_between()
            .child(section_title(
              format!(
                "{} · {} {}",
                t_in(lang, "search.tracks"),
                found.tracks.len(),
                t_in(lang, "search.results")
              ),
              palette,
            ))
            .child({
              let queue = found.tracks.clone();
              let count = queue.len();
              chip_button(
                "search-play-all".into(),
                t_in(lang, "search.play_all"),
                palette,
                move |_, cx| {
                  if count > 0 {
                    liner::runtime().play_tracks(&queue, 0);
                    cx.refresh_windows();
                  }
                },
              )
              .bg(palette.accent)
              .text_color(palette.accent_ink)
            }),
        )
        .child(rows),
    );
  }

  if matches!(filter, Filter::All | Filter::Artists) && !found.artists.is_empty() {
    column = column.child(
      div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(section_title(t_in(lang, "search.artists"), palette))
        .child(
          div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .children(found.artists.iter().map(|(name, tracks)| {
              let queue = tracks.clone();
              let count = tracks.len();
              let initial: String = name.chars().take(1).collect::<String>().to_uppercase();
              group_tile(
                format!("search-artist-{name}"),
                initial,
                name.clone(),
                format!("{count} {}", t_in(lang, "search.results")),
                palette,
                exiting,
                queue,
              )
            })),
        ),
    );
  }

  if matches!(filter, Filter::All | Filter::Albums) && !found.albums.is_empty() {
    column = column.child(
      div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(section_title(t_in(lang, "search.albums"), palette))
        .child(
          div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .children(found.albums.iter().map(|(album, artist, tracks)| {
              let queue = tracks.clone();
              let count = tracks.len();
              let initial: String = album.chars().take(1).collect::<String>().to_uppercase();
              group_tile(
                format!("search-album-{album}-{artist}"),
                initial,
                album.clone(),
                format!("{artist} · {count}"),
                palette,
                exiting,
                queue,
              )
            })),
        ),
    );
  }

  if matches!(filter, Filter::All | Filter::Playlists) && !found.playlists.is_empty() {
    column = column.child(
      div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(section_title(t_in(lang, "search.playlists"), palette))
        .child(
          div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .children(found.playlists.iter().map(|(_, name, tracks)| {
              let queue = tracks.clone();
              let count = tracks.len();
              let initial: String = name.chars().take(1).collect::<String>().to_uppercase();
              group_tile(
                format!("search-playlist-{name}"),
                initial,
                name.clone(),
                format!("{count}"),
                palette,
                exiting,
                queue,
              )
            })),
        ),
    );
  }

  column
}

fn track_row(
  track: &Track,
  index: usize,
  queue: Vec<Track>,
  palette: &liner::ThemePalette,
  exiting: bool,
  prefs: &liner::Prefs,
  lang: Language,
) -> AnyElement {
  let accent = palette.accent;
  let initial: String = track
    .title
    .chars()
    .take(1)
    .collect::<String>()
    .to_uppercase();
  let artist = if track.artist.trim().is_empty() {
    t_in(lang, "search.unknown_artist").to_string()
  } else {
    track.artist.clone()
  };
  let duration = track.display_duration();
  let id = format!("search-track-{}-{index}", track.id);
  div()
    .id(id)
    .role(Role::Button)
    .tab_index(0)
    .cursor_pointer()
    .flex()
    .items_center()
    .gap(px(12.))
    .px(px(10.))
    .py(px(7.))
    .rounded(px(10.))
    .hover(|style| style.bg(palette.hover))
    .when(!exiting, |row| {
      row.on_click(move |_, _, cx| {
        liner::runtime().play_tracks(&queue, index);
        cx.refresh_windows();
      })
    })
    .child(
      div()
        .size(px(40.))
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .bg(if prefs.show_covers {
          accent
        } else {
          palette.surface
        })
        .text_color(palette.accent_ink)
        .text_size(px(16.))
        .font_weight(gpui::FontWeight::BOLD)
        .when(prefs.cover_shadow, |cover| {
          cover.border_1().border_color(rgba(0xffffff20))
        })
        .child(if initial.is_empty() {
          "♪".to_string()
        } else {
          initial
        }),
    )
    .child(
      div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .child(
          div()
            .truncate()
            .text_size(px(14.))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(palette.foreground)
            .child(track.title.clone()),
        )
        .child(
          div()
            .truncate()
            .text_size(px(12.))
            .text_color(palette.muted)
            .child(format!("{artist} · {}", track.album)),
        ),
    )
    .child(
      div()
        .text_size(px(12.))
        .text_color(palette.muted)
        .child(duration),
    )
    .into_any_element()
}

fn group_tile(
  id: String,
  initial: String,
  title: String,
  subtitle: String,
  palette: &liner::ThemePalette,
  exiting: bool,
  queue: Vec<Track>,
) -> AnyElement {
  let count = queue.len();
  div()
    .id(id)
    .role(Role::Button)
    .tab_index(0)
    .cursor_pointer()
    .flex()
    .items_center()
    .gap(px(12.))
    .p(px(10.))
    .w(px(220.))
    .rounded(px(14.))
    .bg(palette.surface)
    .border_1()
    .border_color(palette.line)
    .hover(|style| style.bg(palette.hover))
    .when(!exiting, |tile| {
      tile.on_click(move |_, _, cx| {
        if count > 0 {
          liner::runtime().play_tracks(&queue, 0);
          cx.refresh_windows();
        }
      })
    })
    .child(
      div()
        .size(px(44.))
        .rounded(px(22.))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(0xffffff14))
        .text_color(palette.accent)
        .font_weight(gpui::FontWeight::BOLD)
        .child(if initial.is_empty() {
          "♪".to_string()
        } else {
          initial
        }),
    )
    .child(
      div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .child(
          div()
            .truncate()
            .text_size(px(14.))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(palette.foreground)
            .child(title),
        )
        .child(
          div()
            .truncate()
            .text_size(px(12.))
            .text_color(palette.muted)
            .child(subtitle),
        ),
    )
    .into_any_element()
}
