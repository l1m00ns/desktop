//! Flux d'accueil construit depuis la bibliothèque réelle (fichiers locaux +
//! import Spotify) : playlists, albums, titres récents, populaires et favoris.

use std::{collections::HashMap, rc::Rc, sync::Arc};

use gpui::{App, RenderImage, Rgba, SharedString, Window, rgb};
use image::{Frame, imageops::FilterType};

use super::{Activate, Card, Feed, Mix, Sections};
use crate::features::liner::{
  self, Library,
  library::{Playlist, Track},
};

const ART: u32 = 350;

fn cover_art(path: Option<&str>) -> Option<Arc<RenderImage>> {
  let path = path?;
  let image = image::open(path).ok()?;
  let mut pixels = image
    .resize_to_fill(ART, ART, FilterType::CatmullRom)
    .into_rgba8();
  for pixel in pixels.pixels_mut() {
    pixel.0.swap(0, 2);
  }
  Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

fn play_list(tracks: Vec<Track>, start: usize) -> Activate {
  Rc::new(move |_window: &mut Window, _cx: &mut App| {
    liner::runtime().play_tracks(&tracks, start);
  })
}

fn card_from_track(track: &Track, art: &Option<Arc<RenderImage>>) -> Card {
  let subtitle = if track.artist.trim().is_empty() {
    "—".to_string()
  } else {
    track.artist.clone()
  };
  Card {
    id: SharedString::from(format!("home-track-{}", track.id)),
    title: SharedString::from(track.title.clone()),
    subtitle: SharedString::from(subtitle),
    cover_url: track.cover.clone(),
    art: art.clone(),
    explicit: false,
    duration_ms: (track.duration_ms > 0).then_some(track.duration_ms),
    activate: Some(play_list(vec![track.clone()], 0)),
  }
}

fn tint_for(key: &str) -> (Rgba, Rgba) {
  let digest = crate::features::liner::library::hash_id(key);
  let byte = |index: usize| u8::from_str_radix(&digest[index * 2..index * 2 + 2], 16).unwrap_or(0x80);
  let (r, g, b) = (byte(0), byte(1), byte(2));
  let mix = |channel: u8, floor: u8| -> u8 {
    (channel as u16 / 2 + floor as u16 * 2 / 5).min(255) as u8
  };
  let mark = rgb(
    (u32::from(mix(r, 0xc0)) << 16)
      | (u32::from(mix(g, 0xd0)) << 8)
      | u32::from(mix(b, 0xf0)),
  );
  (
    Rgba {
      r: r as f32 / 255.,
      g: g as f32 / 255.,
      b: b as f32 / 255.,
      a: 0.55,
    },
    mark,
  )
}

fn artist_list(tracks: &[Track]) -> String {
  let mut artists: Vec<String> = Vec::new();
  for track in tracks {
    let name = track.artist.trim();
    if !name.is_empty() && !artists.iter().any(|a| a.eq_ignore_ascii_case(name)) {
      artists.push(name.to_string());
    }
    if artists.len() == 3 {
      break;
    }
  }
  artists.join(", ")
}

fn mix_from_playlist(playlist: &Playlist, tracks: Vec<Track>, index: usize) -> Mix {
  let tint = tint_for(&playlist.id);
  let art = tracks
    .iter()
    .find_map(|track| cover_art(track.cover.as_deref()));
  Mix {
    card: Card {
      id: SharedString::from(format!("home-mix-{}-{index}", playlist.id)),
      title: SharedString::from(playlist.name.clone()),
      subtitle: SharedString::from(artist_list(&tracks)),
      cover_url: tracks.iter().find_map(|track| track.cover.clone()),
      art,
      explicit: false,
      duration_ms: None,
      activate: Some(play_list(tracks, 0)),
    },
    cover: None,
    tint: tint.0,
    mark: tint.1,
  }
}

fn album_cards(tracks: &[Track]) -> Vec<Card> {
  let mut albums: HashMap<(String, String), Vec<Track>> = HashMap::new();
  for track in tracks {
    if track.album.trim().is_empty() || track.album == "Album inconnu" {
      continue;
    }
    albums
      .entry((track.album.clone(), track.artist.clone()))
      .or_default()
      .push(track.clone());
  }
  let mut entries: Vec<((String, String), Vec<Track>)> = albums.into_iter().collect();
  entries.sort_by(|a, b| {
    b.1.len()
      .cmp(&a.1.len())
      .then_with(|| a.0 .0.to_lowercase().cmp(&b.0 .0.to_lowercase()))
  });
  entries
    .into_iter()
    .take(8)
    .map(|((album, artist), list)| {
      let art = list.iter().find_map(|track| cover_art(track.cover.as_deref()));
      let subtitle = if artist.trim().is_empty() {
        format!("{} titres", list.len())
      } else {
        artist
      };
      Card {
        id: SharedString::from(format!(
          "home-album-{}-{}-{}",
          album,
          list.len(),
          crate::features::liner::library::hash_id(&album)
        )),
        title: SharedString::from(album),
        subtitle: SharedString::from(subtitle),
        cover_url: list.first().and_then(|track| track.cover.clone()),
        art,
        explicit: false,
        duration_ms: None,
        activate: Some(play_list(list, 0)),
      }
    })
    .collect()
}

fn popular_cards(library: &Library, fallback: &[Track]) -> Vec<Card> {
  let mut counts: HashMap<String, usize> = HashMap::new();
  for playlist in library.playlists() {
    for id in &playlist.track_ids {
      *counts.entry(id.clone()).or_default() += 1;
    }
  }
  let mut tracks: Vec<(usize, Track)> = library
    .all_tracks()
    .into_iter()
    .map(|track| {
      let count = counts.get(&track.id).copied().unwrap_or(0);
      (count, track)
    })
    .collect();
  tracks.sort_by(|a, b| {
    b.0.cmp(&a.0)
      .then_with(|| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase()))
  });
  let chosen: Vec<Track> = tracks
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(_, track)| track)
    .take(8)
    .collect();
  let list = if chosen.is_empty() { fallback.to_vec() } else { chosen };
  list
    .iter()
    .take(8)
    .map(|track| {
      let art = cover_art(track.cover.as_deref());
      card_from_track(track, &art)
    })
    .collect()
}

pub(crate) fn build_feed(library: &Library) -> Feed {
  let all = library.all_tracks();
  if all.is_empty() {
    return Feed::Failed(None);
  }

  let mut mixes: Vec<Mix> = Vec::new();
  for playlist in library.playlists() {
    let tracks = library.playlist_tracks(&playlist.id);
    if tracks.is_empty() {
      continue;
    }
    mixes.push(mix_from_playlist(playlist, tracks, mixes.len()));
    if mixes.len() == 6 {
      break;
    }
  }

  let popular_albums = album_cards(&all);

  let listening_now: Vec<Card> = all
    .iter()
    .filter(|track| track.remote)
    .take(9)
    .map(|track| {
      let art = cover_art(track.cover.as_deref());
      card_from_track(track, &art)
    })
    .collect();

  let mut recent: Vec<&Track> = all.iter().collect();
  recent.sort_by(|a, b| b.added_at.cmp(&a.added_at).then_with(|| a.title.cmp(&b.title)));
  let recently_played: Vec<Card> = recent
    .into_iter()
    .take(8)
    .map(|track| {
      let art = cover_art(track.cover.as_deref());
      card_from_track(track, &art)
    })
    .collect();

  let popular_tracks = popular_cards(library, &all);

  let most_saved: Vec<Card> = library
    .liked_tracks()
    .iter()
    .take(8)
    .map(|track| {
      let art = cover_art(track.cover.as_deref());
      card_from_track(track, &art)
    })
    .collect();

  Feed::Ready(Rc::new(Sections {
    mixes,
    mixes_pending: false,
    popular_albums,
    listening_now,
    recently_played,
    popular_tracks,
    most_saved,
    retry: None,
  }))
}
