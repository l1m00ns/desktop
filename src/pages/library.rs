use std::collections::BTreeMap;

use gpui::{
  App, Div, Entity, ImgResourceLoader, IntoElement, RenderOnce, Resource, Role, Window, div,
  prelude::*, px,
};

use crate::{
  features::{
    liner::{self, library::Track},
    navigation::{Collection, Destination, Navigation, NavigationAction},
  },
  shared::{
    motion::Frame,
    ui::{FRAME_INSET, SIDEBAR_WIDTH},
  },
};

const PAGE_GUTTER: f32 = 24.;
const GRID_GAP: f32 = 24.;
const MIN_CARD_WIDTH: f32 = 165.;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Filter {
  #[default]
  All,
  Playlists,
  Albums,
  Artists,
}

impl Filter {
  const ALL: [Self; 4] = [Self::All, Self::Playlists, Self::Albums, Self::Artists];

  fn label(self) -> &'static str {
    match self {
      Self::All => "Tout",
      Self::Playlists => "Playlists",
      Self::Albums => "Albums",
      Self::Artists => "Artistes",
    }
  }
}

#[derive(Default)]
pub struct LibraryState {
  filter: Filter,
}

impl LibraryState {
  pub fn new(cx: &mut App) -> Self {
    for kind in Collection::ALL {
      for path in [kind.cover(), soft_cover(kind)] {
        cx.fetch_asset::<ImgResourceLoader>(&Resource::Embedded(path.into()));
      }
    }
    Self::default()
  }
}

#[derive(IntoElement)]
pub struct LibraryPage {
  pub navigation: Entity<Navigation>,
  pub state: Entity<LibraryState>,
  pub exiting: bool,
  pub motion: Frame,
  pub show_cached: bool,
}

impl RenderOnce for LibraryPage {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let current_filter = self.state.read(cx).filter;
    let grid_width =
      f32::from(window.viewport_size().width) - 3. * FRAME_INSET - SIDEBAR_WIDTH - 2. * PAGE_GUTTER;
    let columns = ((grid_width + GRID_GAP) / (MIN_CARD_WIDTH + GRID_GAP))
      .floor()
      .max(1.) as u16;
    let motion = self.motion;
    let runtime = liner::runtime();
    let dark = runtime.effective_dark(window.appearance());
    let library = runtime.library_snapshot();
    let counts = [
      (Collection::Liked, library.liked_tracks().len()),
      (Collection::Cached, library.cached_tracks().len()),
      (Collection::Local, library.local_tracks().len()),
    ];
    let count_of = |kind: Collection| {
      counts
        .iter()
        .find(|(candidate, _)| *candidate == kind)
        .map_or(0, |(_, count)| *count)
    };
    let local_tracks = library.local_tracks();
    let mut albums: BTreeMap<(String, String), Vec<Track>> = BTreeMap::new();
    let mut artists: BTreeMap<String, Vec<Track>> = BTreeMap::new();
    for track in &local_tracks {
      let album = if track.album.trim().is_empty() {
        "Album inconnu".to_string()
      } else {
        track.album.clone()
      };
      let album_artist = if !track.album_artist.trim().is_empty() {
        track.album_artist.clone()
      } else if !track.artist.trim().is_empty() {
        track.artist.clone()
      } else {
        "Artiste inconnu".to_string()
      };
      albums
        .entry((album, album_artist))
        .or_default()
        .push(track.clone());
      let artist = if track.artist.trim().is_empty() {
        "Artiste inconnu".to_string()
      } else {
        track.artist.clone()
      };
      artists.entry(artist).or_default().push(track.clone());
    }
    let playlists: Vec<(String, String, Vec<Track>)> = library
      .playlists()
      .iter()
      .map(|playlist| {
        (
          playlist.id.clone(),
          playlist.name.clone(),
          library.playlist_tracks(&playlist.id),
        )
      })
      .collect();
    let tabs = div()
      .flex()
      .gap(px(8.))
      .children(Filter::ALL.into_iter().map(|filter| {
        let selected = current_filter == filter;
        let state = self.state.clone();
        div()
          .id(filter.label())
          .when(!self.exiting, |tab| {
            tab
              .role(Role::Button)
              .aria_selected(selected)
              .tab_index(0)
              .cursor_pointer()
              .on_click(move |_, _, cx| {
                state.update(cx, |state, cx| {
                  state.filter = filter;
                  cx.notify();
                })
              })
          })
          .rounded(px(8.))
          .h(px(32.))
          .px(px(15.))
          .flex()
          .items_center()
          .text_size(px(13.))
          .when(selected, |tab| {
            tab.bg(gpui::rgb(0xf5f5f7)).text_color(gpui::rgb(0x18181b))
          })
          .when(!selected, |tab| {
            tab
              .bg(gpui::rgba(0x88888828))
              .hover(|style| style.bg(gpui::rgba(0x88888848)))
          })
          .focus_visible(|style| style.border_1().border_color(gpui::rgb(0x888888)))
          .child(motion.label(filter.label()))
      }));

    let cards = div().grid().grid_cols(columns).gap(px(GRID_GAP)).children(
      Collection::visible(self.show_cached).map(|kind| {
        let navigation = self.navigation.clone();
        let count = count_of(kind);
        let count_label = match count {
          0 => "Aucun morceau".to_string(),
          1 => "1 morceau".to_string(),
          n => format!("{n} morceaux"),
        };
        div()
          .id(kind.cover())
          .when(!self.exiting, |card| {
            card
              .role(Role::Button)
              .aria_label(kind.title())
              .tab_index(0)
              .cursor_pointer()
              .on_click(move |_, _, cx| {
                Navigation::send(
                  &navigation,
                  NavigationAction::Open(Destination::Collection(kind)),
                  cx,
                )
              })
          })
          .flex()
          .flex_col()
          .gap(px(8.))
          .focus_visible(|style| style.border_1().border_color(gpui::rgb(0x888888)))
          .child(
            motion
              .artwork(kind.cover(), soft_cover(kind), 9.)
              .w_full()
              .aspect_ratio(1.),
          )
          .child(
            div()
              .flex()
              .flex_col()
              .child(
                div()
                  .text_size(px(14.))
                  .line_height(px(20.))
                  .font_weight(gpui::FontWeight::MEDIUM)
                  .child(motion.label(kind.title())),
              )
              .child(
                div()
                  .text_size(px(13.))
                  .line_height(px(18.))
                  .opacity(0.55)
                  .child(motion.label(count_label)),
              ),
          )
      }),
    );

    let album_cards = group_cards(
      albums
        .into_iter()
        .map(|((album, artist), tracks)| (album, artist, tracks.len(), tracks))
        .collect(),
      columns,
      self.exiting,
      motion,
      dark,
      "Aucun album local — ajoutez un dossier dans Réglages › Stockage.",
    );
    let artist_cards = group_cards(
      artists
        .into_iter()
        .map(|(artist, tracks)| (artist, String::new(), tracks.len(), tracks))
        .collect(),
      columns,
      self.exiting,
      motion,
      dark,
      "Aucun artiste local pour le moment.",
    );
    let playlists_section = if playlists.is_empty() {
      div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(12.))
        .child(empty(
          "Aucune playlist. Les morceaux aimés et les extraits en cache restent disponibles.",
          motion,
        ))
        .child(create_playlist_button(self.exiting, motion))
    } else {
      div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(create_playlist_button(self.exiting, motion))
        .child(group_cards(
          playlists
            .into_iter()
            .map(|(id, name, tracks)| (name, id, tracks.len(), tracks))
            .collect(),
          columns,
          self.exiting,
          motion,
          dark,
          "Aucune playlist.",
        ))
    };

    div()
      .id("library-page")
      .size_full()
      .overflow_y_scroll()
      .flex()
      .flex_col()
      .p(px(PAGE_GUTTER))
      .gap(px(24.))
      .child(tabs)
      .map(|page| match current_filter {
        Filter::All => page.child(cards),
        Filter::Playlists => page.child(playlists_section),
        Filter::Albums => page.child(album_cards),
        Filter::Artists => page.child(artist_cards),
      })
  }
}

fn create_playlist_button(exiting: bool, motion: Frame) -> gpui::Stateful<Div> {
  div()
    .id("library-create-playlist")
    .role(Role::Button)
    .tab_index(0)
    .cursor_pointer()
    .h(px(32.))
    .px(px(14.))
    .rounded(px(8.))
    .flex()
    .items_center()
    .bg(gpui::rgba(0x88888828))
    .hover(|style| style.bg(gpui::rgba(0x88888848)))
    .when(!exiting, |button| {
      button.on_click(|_, _, cx| {
        let runtime = liner::runtime();
        let mut library = liner::write(&runtime.library);
        let count = library.playlists().len() + 1;
        library.create_playlist(&format!("Playlist {count}"));
        library.save(&runtime.paths);
        cx.refresh_windows();
      })
    })
    .text_size(px(13.))
    .child(motion.label("Nouvelle playlist"))
}

fn group_cards(
  groups: Vec<(String, String, usize, Vec<Track>)>,
  columns: u16,
  exiting: bool,
  motion: Frame,
  dark: bool,
  empty_label: &'static str,
) -> Div {
  if groups.is_empty() {
    return empty(empty_label, motion);
  }
  div()
    .grid()
    .grid_cols(columns)
    .gap(px(GRID_GAP))
    .children(groups.into_iter().map(|(title, subtitle, count, tracks)| {
      let count_label = match count {
        1 => "1 morceau".to_string(),
        n => format!("{n} morceaux"),
      };
      let initial: String = title.chars().take(1).collect::<String>().to_uppercase();
      let accent = liner::runtime().accent_tones(if dark {
        gpui::WindowAppearance::Dark
      } else {
        gpui::WindowAppearance::Light
      });
      let queue = std::rc::Rc::new(tracks);
      div()
        .id(format!("group-card-{title}-{subtitle}"))
        .role(Role::Button)
        .tab_index(0)
        .cursor_pointer()
        .focus_visible(|style| style.border_1().border_color(gpui::rgb(0x888888)))
        .when(!exiting, |card| {
          card.on_click(move |_, _, cx| {
            if !queue.is_empty() {
              liner::runtime().play_tracks(&queue, 0);
              cx.refresh_windows();
            }
          })
        })
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
          div()
            .w_full()
            .aspect_ratio(1.)
            .rounded(px(12.))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(accent.fill)
            .text_color(accent.ink)
            .text_size(px(44.))
            .font_weight(gpui::FontWeight::BOLD)
            .child(if initial.is_empty() {
              "♪".to_string()
            } else {
              initial
            }),
        )
        .child(
          div()
            .flex()
            .flex_col()
            .child(
              div()
                .truncate()
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(motion.label(title)),
            )
            .child(
              div()
                .truncate()
                .text_size(px(13.))
                .line_height(px(18.))
                .opacity(0.55)
                .child(if subtitle.is_empty() {
                  count_label
                } else {
                  format!("{subtitle} · {count_label}")
                }),
            ),
        )
    }))
}

pub(super) fn soft_cover(kind: Collection) -> &'static str {
  match kind {
    Collection::Liked => "library/likes-cover-soft.png",
    Collection::Cached => "library/cached-songs-cover-soft.png",
    Collection::Local => "library/local-files-cover-soft.png",
  }
}

fn empty(label: &'static str, motion: Frame) -> Div {
  div()
    .w_full()
    .py(px(36.))
    .text_center()
    .opacity(0.6)
    .child(motion.label(label))
}
