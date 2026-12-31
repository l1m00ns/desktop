//! Récupération des données du client Spotify installé sur le PC : historique
//! d'écoute (`list_player_play_history`), enrichissement des titres, albums et
//! playlists via les pages embed publiques de Spotify, puis fusion dans le cache
//! Liner et la bibliothèque (écoute par extraits mis en cache hors-ligne).

use std::{
  collections::{HashMap, HashSet},
  fs,
  path::{Path, PathBuf},
  thread,
  time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
  Liner,
  library::{self, Track},
  runtime, write, write_json,
  spotify::{SpotifyAlbum, SpotifyPlaylist, SpotifyTrack},
  spotify_web::{self, WebAlbum, WebLibrary, WebPlaylist, WebTrack},
};

pub const EMBED_BASE: &str = "https://open.spotify.com/embed";
const MAX_ALBUMS: usize = 70;
const MAX_PLAYLISTS: usize = 40;
const MAX_TRACKS: usize = 260;
const MAX_COVERS: usize = 160;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LocalImportInfo {
  pub user: String,
  pub imported_at: u64,
  pub history_tracks: usize,
  pub history_albums: usize,
  pub history_playlists: usize,
  pub albums_loaded: usize,
  pub playlists_loaded: usize,
  pub tracks: usize,
  pub previews: usize,
  pub covers: usize,
  pub liked: usize,
  pub artists: usize,
  pub account: bool,
}

fn now_secs() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_secs())
    .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Découverte des installations locales de Spotify
// ---------------------------------------------------------------------------

/// Dossiers `Spotify/Users` candidats selon la plateforme.
pub fn spotify_users_roots() -> Vec<PathBuf> {
  let mut roots = Vec::new();
  if let Some(local) = std::env::var_os("LOCALAPPDATA") {
    roots.push(PathBuf::from(local).join("Spotify").join("Users"));
  }
  if let Some(roaming) = std::env::var_os("APPDATA") {
    roots.push(PathBuf::from(roaming).join("Spotify").join("Users"));
  }
  if let Some(dirs) = directories::BaseDirs::new() {
    roots.push(dirs.data_local_dir().join("Spotify").join("Users"));
  }
  roots.dedup();
  roots
}

/// Fichiers d'historique d'écoute trouvés sur la machine.
pub fn discover_history_files() -> Vec<PathBuf> {
  let mut found = Vec::new();
  for root in spotify_users_roots() {
    let Ok(entries) = fs::read_dir(&root) else {
      continue;
    };
    for entry in entries.flatten() {
      let history = entry.path().join("list_player_play_history");
      if history.is_file() && !found.contains(&history) {
        found.push(history);
      }
    }
  }
  found
}

// ---------------------------------------------------------------------------
// Lecture protobuf de l'historique d'écoute
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalHistory {
  pub track_ids: Vec<String>,
  pub album_ids: Vec<String>,
  pub playlist_ids: Vec<String>,
  pub track_album: HashMap<String, String>,
}

fn read_varint(data: &[u8], pos: &mut usize) -> Option<u64> {
  let mut value = 0u64;
  let mut shift = 0u32;
  loop {
    let byte = *data.get(*pos)?;
    *pos += 1;
    if shift >= 64 {
      return None;
    }
    value |= u64::from(byte & 0x7f) << shift;
    if byte & 0x80 == 0 {
      return Some(value);
    }
    shift += 7;
  }
}

/// Parcourt les champs d'un message protobuf et rend les charges utiles length-delimited.
fn each_field<'a>(data: &'a [u8], mut visit: impl FnMut(u32, &'a [u8])) -> Option<()> {
  let mut pos = 0;
  while pos < data.len() {
    let key = read_varint(data, &mut pos)?;
    let field = (key >> 3) as u32;
    match key & 7 {
      0 => {
        read_varint(data, &mut pos)?;
      }
      1 => {
        pos += 8;
        if pos > data.len() {
          return None;
        }
      }
      2 => {
        let len = read_varint(data, &mut pos)? as usize;
        let end = pos.checked_add(len)?;
        if end > data.len() {
          return None;
        }
        visit(field, &data[pos..end]);
        pos = end;
      }
      5 => {
        pos += 4;
        if pos > data.len() {
          return None;
        }
      }
      _ => return None,
    }
  }
  Some(())
}

fn collect_uris(bytes: &[u8], depth: u8, out: &mut Vec<String>) {
  let mut direct = Vec::new();
  let _ = each_field(bytes, |_, payload| {
    if let Ok(text) = std::str::from_utf8(payload) {
      if text.starts_with("spotify:") && !text.contains('\0') {
        direct.push(text.to_string());
        return;
      }
      if depth > 0 {
        collect_uris(payload, depth - 1, &mut direct);
      }
    } else if depth > 0 {
      collect_uris(payload, depth - 1, &mut direct);
    }
  });
  out.extend(direct);
}

fn spotify_id_from_uri(uri: &str) -> Option<String> {
  let mut parts = uri.split(':');
  let kind = parts.next()?;
  if kind != "spotify" {
    return None;
  }
  let _entity = parts.next()?;
  let id = parts.next()?;
  (id.len() == 22 && id.chars().all(|c| c.is_ascii_alphanumeric())).then(|| id.to_string())
}

fn push_unique(list: &mut Vec<String>, id: String) {
  if !list.contains(&id) {
    list.push(id);
  }
}

fn record_entry(uris: &[String], history: &mut LocalHistory) {
  let mut entry_track: Option<String> = None;
  let mut entry_album: Option<String> = None;
  for uri in uris {
    let Some(id) = spotify_id_from_uri(uri) else {
      continue;
    };
    if uri.starts_with("spotify:track:") {
      push_unique(&mut history.track_ids, id.clone());
      entry_track.get_or_insert(id);
    } else if uri.starts_with("spotify:album:") {
      push_unique(&mut history.album_ids, id.clone());
      entry_album.get_or_insert(id);
    } else if uri.starts_with("spotify:playlist:") {
      push_unique(&mut history.playlist_ids, id);
    }
  }
  if let (Some(track), Some(album)) = (entry_track, entry_album) {
    history.track_album.entry(track).or_insert(album);
  }
}

/// Extrait les identifiants de titres, albums et playlists de l'historique Spotify.
pub fn parse_play_history(bytes: &[u8]) -> LocalHistory {
  let mut entries: Vec<&[u8]> = Vec::new();
  if each_field(bytes, |field, payload| {
    if field == 1 {
      entries.push(payload);
    }
  })
  .is_none()
  {
    entries.clear();
  }
  let mut history = LocalHistory::default();
  for entry in &entries {
    let mut uris = Vec::new();
    collect_uris(entry, 2, &mut uris);
    record_entry(&uris, &mut history);
  }
  if history.track_ids.is_empty() && history.album_ids.is_empty() {
    // Repli : l'historique n'est pas au format attendu, on balaie les URI lisibles.
    let text = String::from_utf8_lossy(bytes);
    for prefix in ["spotify:track:", "spotify:album:", "spotify:playlist:"] {
      let mut rest = text.as_ref();
      while let Some(pos) = rest.find(prefix) {
        let tail = &rest[pos + prefix.len()..];
        let id: String = tail.chars().take(22).collect();
        if id.len() == 22 && id.chars().all(|c| c.is_ascii_alphanumeric()) {
          record_entry(&[format!("{prefix}{id}")], &mut history);
        }
        rest = &rest[pos + prefix.len()..];
      }
    }
  }
  history
}

// ---------------------------------------------------------------------------
// Enrichissement via les pages embed publiques
// ---------------------------------------------------------------------------

fn text(value: &Value, key: &str) -> String {
  value
    .get(key)
    .and_then(Value::as_str)
    .unwrap_or("")
    .replace('\u{a0}', " ")
    .trim()
    .to_string()
}

fn image_url(entity: &Value) -> Option<String> {
  entity
    .pointer("/visualIdentity/image")?
    .as_array()?
    .iter()
    .find_map(|item| {
      item
        .get("url")
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("http"))
        .map(str::to_string)
    })
}

fn preview_url(item: &Value) -> Option<String> {
  item
    .pointer("/audioPreview/url")
    .and_then(Value::as_str)
    .filter(|url| !url.is_empty())
    .map(str::to_string)
}

/// Extrait le JSON `__NEXT_DATA__` d'une page embed Spotify.
pub fn extract_next_data(html: &str) -> Option<Value> {
  let marker = html.find("__NEXT_DATA__")?;
  let open = html[marker..].find('>')? + marker;
  let start = open + 1;
  let end = html[start..].find("</script>")? + start;
  serde_json::from_str(html[start..end].trim()).ok()
}

/// Entité `state.data.entity` d'une réponse `__NEXT_DATA__`.
pub fn embed_entity(next_data: &Value) -> Option<&Value> {
  let entity = next_data.pointer("/props/pageProps/state/data/entity")?;
  entity
    .get("type")
    .and_then(Value::as_str)
    .filter(|kind| !kind.is_empty())
    .map(|_| entity)
}

fn track_from_item(item: &Value, album: &str, image: Option<&str>) -> Option<SpotifyTrack> {
  let uri = text(item, "uri");
  let id = spotify_id_from_uri(&uri)?;
  if !uri.starts_with("spotify:track:") {
    return None;
  }
  let title = text(item, "title");
  if title.is_empty() {
    return None;
  }
  Some(SpotifyTrack {
    id,
    uri,
    title,
    artist: text(item, "subtitle"),
    album: album.to_string(),
    duration_ms: item.get("duration").and_then(Value::as_u64).unwrap_or(0),
    preview_url: preview_url(item),
    image_url: image.map(str::to_string),
    explicit: item
      .get("isExplicit")
      .and_then(Value::as_bool)
      .unwrap_or(false),
    added_at: String::new(),
  })
}

fn track_from_entity(entity: &Value, album: &str, fallback_image: Option<&str>) -> Option<SpotifyTrack> {
  if text(entity, "type") != "track" {
    return None;
  }
  let uri = text(entity, "uri");
  let id = if !text(entity, "id").is_empty() {
    text(entity, "id")
  } else {
    spotify_id_from_uri(&uri)?
  };
  let title = text(entity, "name");
  if title.is_empty() {
    return None;
  }
  let artist = entity
    .get("artists")
    .and_then(Value::as_array)
    .map(|artists| {
      artists
        .iter()
        .filter_map(|a| a.get("name").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(", ")
    })
    .unwrap_or_default();
  Some(SpotifyTrack {
    id,
    uri: if uri.is_empty() {
      format!("spotify:track:{}", text(entity, "id"))
    } else {
      uri
    },
    title,
    artist,
    album: album.to_string(),
    duration_ms: entity.get("duration").and_then(Value::as_u64).unwrap_or(0),
    preview_url: preview_url(entity),
    image_url: image_url(entity).or_else(|| fallback_image.map(str::to_string)),
    explicit: entity
      .get("isExplicit")
      .and_then(Value::as_bool)
      .unwrap_or(false),
    added_at: String::new(),
  })
}

fn album_from_entity(entity: &Value, id: &str) -> Option<SpotifyAlbum> {
  if text(entity, "type") != "album" {
    return None;
  }
  let name = text(entity, "name");
  if name.is_empty() {
    return None;
  }
  let image = image_url(entity);
  let tracks = entity
    .get("trackList")
    .and_then(Value::as_array)
    .map(|items| {
      items
        .iter()
        .filter_map(|item| track_from_item(item, &name, image.as_deref()))
        .collect()
    })
    .unwrap_or_default();
  Some(SpotifyAlbum {
    id: id.to_string(),
    name,
    artist: text(entity, "subtitle"),
    image_url: image,
    release_date: entity
      .pointer("/releaseDate/isoString")
      .and_then(Value::as_str)
      .unwrap_or("")
      .to_string(),
    tracks,
  })
}

fn playlist_from_entity(entity: &Value, id: &str) -> Option<SpotifyPlaylist> {
  if text(entity, "type") != "playlist" {
    return None;
  }
  let name = text(entity, "name");
  if name.is_empty() {
    return None;
  }
  let image = image_url(entity);
  let tracks: Vec<SpotifyTrack> = entity
    .get("trackList")
    .and_then(Value::as_array)
    .map(|items| {
      items
        .iter()
        .filter_map(|item| track_from_item(item, "", image.as_deref()))
        .collect()
    })
    .unwrap_or_default();
  let subtitle = text(entity, "subtitle");
  let description = if subtitle.chars().any(|c| c.is_alphanumeric()) {
    subtitle
  } else {
    String::new()
  };
  Some(SpotifyPlaylist {
    id: id.to_string(),
    name,
    description,
    owner: text(entity, "owner"),
    image_url: image,
    track_count: tracks.len(),
    tracks,
  })
}

fn fetch_embed(
  http: &reqwest::blocking::Client,
  cache_dir: &Path,
  kind: &str,
  id: &str,
) -> Option<Value> {
  let path = cache_dir.join(format!("embed-{kind}-{id}.json"));
  if let Ok(bytes) = fs::read(&path) {
    if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
      if embed_entity(&value).is_some() {
        return Some(value);
      }
    }
  }
  let url = format!("{EMBED_BASE}/{kind}/{id}");
  for attempt in 0..3u64 {
    let Some(response) = http.get(&url).send().ok() else {
      thread::sleep(Duration::from_millis(200 * (attempt + 1)));
      continue;
    };
    if response.status().as_u16() == 429 || response.status().is_server_error() {
      thread::sleep(Duration::from_millis(200 * (attempt + 1)));
      continue;
    }
    if !response.status().is_success() {
      return None;
    }
    let Some(html) = response.text().ok() else {
      return None;
    };
    let value = extract_next_data(&html)?;
    embed_entity(&value)?;
    let _ = write_json(&path, &value);
    return Some(value);
  }
  None
}

fn download_cover(
  http: &reqwest::blocking::Client,
  covers_dir: &Path,
  url: &str,
) -> Option<String> {
  let path = covers_dir.join(format!("sp-{}.jpg", library::hash_id(url)));
  if path.is_file() {
    return Some(path.to_string_lossy().into_owned());
  }
  let response = http.get(url).send().ok()?;
  if !response.status().is_success() {
    return None;
  }
  let bytes = response.bytes().ok()?;
  if bytes.len() < 200 || bytes.len() > 6_000_000 {
    return None;
  }
  fs::write(&path, &bytes).ok()?;
  Some(path.to_string_lossy().into_owned())
}

// ---------------------------------------------------------------------------
// Import complet et fusion
// ---------------------------------------------------------------------------

fn set_stage(rt: &Liner, text: String) {
  let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
  state.import_progress = text;
  state.import_revision = state.import_revision.wrapping_add(1);
}

fn preview_cache_path(rt: &Liner, track_id: &str) -> PathBuf {
  let id = format!("sp-{track_id}");
  rt.paths
    .cache
    .join("streams")
    .join(format!("{}.mp3", library::hash_id(&id)))
}

fn push_track(order: &mut Vec<String>, resolved: &mut HashMap<String, SpotifyTrack>, track: SpotifyTrack) {
  if !resolved.contains_key(&track.id) {
    order.push(track.id.clone());
  }
  resolved.entry(track.id.clone()).or_insert(track);
}

struct Enriched {
  tracks: Vec<SpotifyTrack>,
  albums: Vec<SpotifyAlbum>,
  playlists: Vec<SpotifyPlaylist>,
  covers: HashMap<String, String>,
  liked: Vec<String>,
  artists: usize,
  account: bool,
}

fn web_track(track: &WebTrack) -> SpotifyTrack {
  SpotifyTrack {
    id: track.id.clone(),
    uri: format!("spotify:track:{}", track.id),
    title: track.title.clone(),
    artist: track.artist.clone(),
    album: track.album.clone(),
    duration_ms: track.duration_ms,
    preview_url: None,
    image_url: track.image_url.clone(),
    explicit: track.explicit,
    added_at: track.added_at.clone(),
  }
}

fn web_album(album: &WebAlbum) -> SpotifyAlbum {
  let tracks: Vec<SpotifyTrack> = album
    .tracks
    .iter()
    .map(|track| {
      let mut out = web_track(track);
      if out.album.is_empty() {
        out.album = album.name.clone();
      }
      if out.image_url.is_none() {
        out.image_url = album.image_url.clone();
      }
      out
    })
    .collect();
  SpotifyAlbum {
    id: album.id.clone(),
    name: album.name.clone(),
    artist: album.artist.clone(),
    image_url: album.image_url.clone(),
    release_date: album.release_date.clone(),
    tracks,
  }
}

fn web_playlist(playlist: &WebPlaylist) -> SpotifyPlaylist {
  let tracks: Vec<SpotifyTrack> = playlist
    .tracks
    .iter()
    .map(|track| {
      let mut out = web_track(track);
      if out.image_url.is_none() {
        out.image_url = playlist.image_url.clone();
      }
      out
    })
    .collect();
  SpotifyPlaylist {
    id: playlist.id.clone(),
    name: playlist.name.clone(),
    description: playlist.description.clone(),
    owner: playlist.owner.clone(),
    image_url: playlist.image_url.clone(),
    track_count: tracks.len(),
    tracks,
  }
}

fn enrich(
  rt: &Liner,
  http: &reqwest::blocking::Client,
  history: &LocalHistory,
  embed_dir: &Path,
  web: Option<&WebLibrary>,
) -> Enriched {
  let mut albums: Vec<SpotifyAlbum> = Vec::new();
  let mut playlists: Vec<SpotifyPlaylist> = Vec::new();
  let mut order: Vec<String> = Vec::new();
  let mut resolved: HashMap<String, SpotifyTrack> = HashMap::new();
  let mut album_names: HashMap<String, String> = history.track_album.clone();
  let mut album_images: HashMap<String, String> = HashMap::new();
  let mut liked: Vec<String> = Vec::new();
  let mut seen_liked: HashSet<String> = HashSet::new();
  let mut artists = 0usize;

  // Compte Spotify du PC (dbrts → DPoP → Pathfinder) : vrais titres aimés,
  // albums enregistrés et playlists complètes, sans scraping.
  if let Some(web) = web {
    artists = web.artists;
    for track in &web.liked {
      let entry = web_track(track);
      if seen_liked.insert(entry.id.clone()) {
        liked.push(entry.id.clone());
      }
      push_track(&mut order, &mut resolved, entry);
    }
    for album in &web.albums {
      let album = web_album(album);
      for track in &album.tracks {
        album_names
          .entry(track.id.clone())
          .or_insert_with(|| album.name.clone());
        push_track(&mut order, &mut resolved, track.clone());
      }
      albums.push(album);
    }
    for playlist in &web.playlists {
      let playlist = web_playlist(playlist);
      for track in &playlist.tracks {
        push_track(&mut order, &mut resolved, track.clone());
      }
      playlists.push(playlist);
    }
  }

  // Compléments : albums et playlists seulement écoutés (absents du compte),
  // lus via les pages embed publiques.
  let album_total = history.album_ids.len().min(MAX_ALBUMS);
  for (index, album_id) in history.album_ids.iter().take(MAX_ALBUMS).enumerate() {
    if albums.iter().any(|album| album.id == *album_id) {
      continue;
    }
    set_stage(
      rt,
      format!("Albums Spotify {}/{}…", index + 1, album_total),
    );
    let Some(data) = fetch_embed(http, embed_dir, "album", album_id) else {
      continue;
    };
    let Some(entity) = embed_entity(&data) else {
      continue;
    };
    let Some(album) = album_from_entity(entity, album_id) else {
      continue;
    };
    if let Some(image) = &album.image_url {
      album_images.insert(album_id.clone(), image.clone());
    }
    for track in &album.tracks {
      album_names.insert(track.id.clone(), album.name.clone());
      push_track(&mut order, &mut resolved, track.clone());
    }
    albums.push(album);
  }

  let playlist_total = history.playlist_ids.len().min(MAX_PLAYLISTS);
  for (index, playlist_id) in history.playlist_ids.iter().take(MAX_PLAYLISTS).enumerate() {
    set_stage(
      rt,
      format!("Playlists Spotify {}/{}…", index + 1, playlist_total),
    );
    if albums.iter().any(|album| album.id == *playlist_id)
      || playlists.iter().any(|playlist| playlist.id == *playlist_id)
    {
      continue;
    }
    let Some(data) = fetch_embed(http, embed_dir, "playlist", playlist_id) else {
      continue;
    };
    let Some(entity) = embed_entity(&data) else {
      continue;
    };
    let Some(playlist) = playlist_from_entity(entity, playlist_id) else {
      continue;
    };
    for track in &playlist.tracks {
      push_track(&mut order, &mut resolved, track.clone());
    }
    playlists.push(playlist);
  }

  let mut fetched = 0usize;
  for track_id in history.track_ids.iter().take(MAX_TRACKS) {
    if resolved.contains_key(track_id) {
      continue;
    }
    fetched += 1;
    if fetched % 8 == 0 {
      set_stage(rt, format!("Titres Spotify ({fetched})…"));
    }
    let Some(data) = fetch_embed(http, embed_dir, "track", track_id) else {
      continue;
    };
    let Some(entity) = embed_entity(&data) else {
      continue;
    };
    let album_id = history.track_album.get(track_id);
    let album_name = album_id
      .and_then(|id| album_names.get(id))
      .cloned()
      .unwrap_or_default();
    let fallback = album_id.and_then(|id| album_images.get(id).map(String::as_str));
    if let Some(track) = track_from_entity(entity, &album_name, fallback) {
      push_track(&mut order, &mut resolved, track);
    }
  }

  // Extraits de 30 s : les métadonnées viennent de Pathfinder, l'URL d'aperçu
  // des pages embed (cache disque d'abord, puis réseau).
  let missing: Vec<String> = order
    .iter()
    .filter(|id| {
      resolved
        .get(*id)
        .is_some_and(|track| track.preview_url.is_none())
    })
    .cloned()
    .collect();
  let missing_total = missing.len();
  if missing_total > 0 {
    struct Preview {
      id: String,
      preview: Option<String>,
      image: Option<String>,
      duration_ms: u64,
      artist: String,
    }
    let workers = missing_total.min(8).max(1);
    let (sender, receiver) = std::sync::mpsc::channel::<Preview>();
    std::thread::scope(|scope| {
      for worker in 0..workers {
        let sender = sender.clone();
        let ids: Vec<String> = missing.iter().skip(worker).step_by(workers).cloned().collect();
        scope.spawn(move || {
          for track_id in ids {
            let mut item = Preview {
              id: track_id.clone(),
              preview: None,
              image: None,
              duration_ms: 0,
              artist: String::new(),
            };
            if let Some(data) = fetch_embed(http, embed_dir, "track", &track_id)
              && let Some(entity) = embed_entity(&data)
              && let Some(partial) = track_from_entity(entity, "", None)
            {
              item.preview = partial.preview_url;
              item.image = partial.image_url;
              item.duration_ms = partial.duration_ms;
              item.artist = partial.artist;
            }
            if sender.send(item).is_err() {
              break;
            }
          }
        });
      }
      drop(sender);
      let mut done = 0usize;
      for item in receiver {
        done += 1;
        if done % 8 == 0 || done == missing_total {
          set_stage(rt, format!("Extraits Spotify {done}/{missing_total}…"));
        }
        let Some(track) = resolved.get_mut(&item.id) else {
          continue;
        };
        if track.preview_url.is_none() {
          track.preview_url = item.preview;
        }
        if track.image_url.is_none() {
          track.image_url = item.image;
        }
        if track.duration_ms == 0 {
          track.duration_ms = item.duration_ms;
        }
        if track.artist.is_empty() {
          track.artist = item.artist;
        }
      }
    });
  }

  // Complète les noms d'albums manquants sur les titres issus des playlists.
  for id in &order {
    if let Some(track) = resolved.get_mut(id) {
      if track.album.is_empty() {
        if let Some(album) = album_names.get(id) {
          track.album = album.clone();
        }
      }
    }
  }
  for playlist in &mut playlists {
    for track in &mut playlist.tracks {
      if track.album.is_empty() {
        if let Some(album) = album_names.get(&track.id) {
          track.album = album.clone();
        }
      }
      if let Some(full) = resolved.get(&track.id) {
        if !full.album.is_empty() {
          track.album = full.album.clone();
        }
        if track.preview_url.is_none() {
          track.preview_url = full.preview_url.clone();
        }
        if track.image_url.is_none() {
          track.image_url = full.image_url.clone();
        }
      }
    }
  }
  for album in &mut albums {
    for track in &mut album.tracks {
      if track.album.is_empty() {
        track.album = album.name.clone();
      }
      if let Some(full) = resolved.get(&track.id) {
        if track.preview_url.is_none() {
          track.preview_url = full.preview_url.clone();
        }
        if track.image_url.is_none() {
          track.image_url = full.image_url.clone();
        }
      }
    }
  }

  let tracks: Vec<SpotifyTrack> = order
    .iter()
    .filter_map(|id| resolved.remove(id))
    .collect();

  let mut covers: HashMap<String, String> = HashMap::new();
  let mut urls: Vec<String> = Vec::new();
  for url in tracks
    .iter()
    .filter_map(|track| track.image_url.as_ref())
    .chain(albums.iter().filter_map(|album| album.image_url.as_ref()))
    .chain(playlists.iter().filter_map(|playlist| playlist.image_url.as_ref()))
  {
    if !urls.contains(url) {
      urls.push(url.clone());
    }
  }
  let cover_total = urls.len().min(MAX_COVERS);
  for (index, url) in urls.iter().take(MAX_COVERS).enumerate() {
    set_stage(rt, format!("Pochettes {}/{}…", index + 1, cover_total));
    if let Some(path) = download_cover(http, &rt.paths.covers, url) {
      covers.insert(url.clone(), path);
    }
  }

  Enriched {
    tracks,
    albums,
    playlists,
    covers,
    liked,
    artists,
    account: web.is_some(),
  }
}

fn merge_into_library(rt: &Liner, enriched: &Enriched) -> (usize, usize) {
  let mut library = write(&rt.library);
  let mut present: HashSet<String> = HashSet::new();
  let mut imported = 0usize;
  for track in &enriched.tracks {
    let Some(_) = track.preview_url.as_ref().filter(|u| !u.is_empty()) else {
      continue;
    };
    let id = format!("sp-{}", track.id);
    let existing = library.track(&id).cloned();
    let cover = track
      .image_url
      .as_ref()
      .and_then(|url| enriched.covers.get(url))
      .cloned()
      .or_else(|| existing.as_ref().and_then(|t| t.cover.clone()));
    let entry = Track {
      id: id.clone(),
      path: preview_cache_path(rt, &track.id)
        .to_string_lossy()
        .into_owned(),
      title: track.title.clone(),
      artist: track.artist.clone(),
      album: track.album.clone(),
      album_artist: track.artist.clone(),
      genre: String::new(),
      year: None,
      track_no: None,
      duration_ms: if track.duration_ms > 0 {
        track.duration_ms
      } else {
        30_000
      },
      cover,
      remote: true,
      source: "spotify".into(),
      url: track.preview_url.clone(),
      added_at: existing.as_ref().map_or_else(now_secs, |t| t.added_at),
    };
    library.upsert_track(entry);
    present.insert(id);
    imported += 1;
  }
  let mut playlist_count = 0usize;
  for playlist in &enriched.playlists {
    let track_ids: Vec<String> = playlist
      .tracks
      .iter()
      .map(|t| format!("sp-{}", t.id))
      .filter(|id| present.contains(id))
      .collect();
    if track_ids.is_empty() {
      continue;
    }
    let mut seen = HashSet::new();
    let track_ids: Vec<String> = track_ids
      .into_iter()
      .filter(|id| seen.insert(id.clone()))
      .collect();
    library.upsert_playlist(
      &format!("sp-pl-{}", playlist.id),
      &playlist.name,
      &playlist.description,
      track_ids,
    );
    playlist_count += 1;
  }
  // Les titres aimés du compte Spotify rejoignent « Titres aimés » dans Liner.
  for id in &enriched.liked {
    let key = format!("sp-{id}");
    if present.contains(&key) && !library.is_liked(&key) {
      library.toggle_like(&key);
    }
  }
  library.save(&rt.paths);
  (imported, playlist_count)
}

fn upgrade_wanted(local_import: Option<&LocalImportInfo>) -> bool {
  local_import.is_some_and(|info| !info.account) && spotify_web::load_dbrts().is_some()
}

fn run_import(rt: &Liner, force: bool) -> Result<String, String> {
  if !force {
    let state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
    let local_import = state.cache.local_import.as_ref();
    if local_import.is_some() && !upgrade_wanted(local_import) {
      return Ok("Import Spotify local déjà effectué.".into());
    }
  }
  let files = discover_history_files();
  let dbrts = spotify_web::load_dbrts();
  if files.is_empty() && dbrts.is_none() {
    return Err("Aucune installation de Spotify avec historique trouvée sur ce PC.".into());
  }
  set_stage(rt, "Lecture de l'historique Spotify…".into());
  let mut history = LocalHistory::default();
  let mut user = String::new();
  for file in &files {
    let Ok(bytes) = fs::read(file) else {
      continue;
    };
    let parsed = parse_play_history(&bytes);
    if user.is_empty() {
      user = file
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    }
    for id in parsed.track_ids {
      push_unique(&mut history.track_ids, id);
    }
    for id in parsed.album_ids {
      push_unique(&mut history.album_ids, id);
    }
    for id in parsed.playlist_ids {
      push_unique(&mut history.playlist_ids, id);
    }
    for (track, album) in parsed.track_album {
      history.track_album.entry(track).or_insert(album);
    }
  }
  if history.track_ids.is_empty()
    && history.album_ids.is_empty()
    && history.playlist_ids.is_empty()
    && dbrts.is_none()
  {
    return Err("Historique Spotify vide ou illisible.".into());
  }

  let http = reqwest::blocking::Client::builder()
    .user_agent(format!("Mozilla/5.0 (Liner/{})", super::VERSION))
    .connect_timeout(Duration::from_secs(4))
    .timeout(Duration::from_secs(9))
    .build()
    .map_err(|e| format!("Client HTTP indisponible : {e}"))?;
  let embed_dir = rt.paths.spotify_cache.join("embed");
  let _ = fs::create_dir_all(&embed_dir);

  // Compte Spotify du client installé : dbrts → DPoP ES256 → jeton → Pathfinder.
  let mut web_error: Option<String> = None;
  let web = if dbrts.is_some() {
    match spotify_web::fetch_account_library(&http, &history.playlist_ids, &history.album_ids, &|msg| {
      set_stage(rt, msg)
    }) {
      Ok(library) => {
        if !library.username.is_empty() {
          user = library.username.clone();
        }
        Some(library)
      }
      Err(error) => {
        web_error = Some(error);
        None
      }
    }
  } else {
    None
  };

  let enriched = enrich(rt, &http, &history, &embed_dir, web.as_ref());
  if enriched.tracks.is_empty() {
    return Err(web_error.unwrap_or_else(|| {
      "Impossible de récupérer les métadonnées Spotify (hors-ligne ?).".into()
    }));
  }

  set_stage(rt, "Fusion dans la bibliothèque Liner…".into());
  let (imported, playlist_count) = merge_into_library(rt, &enriched);
  let info = LocalImportInfo {
    user,
    imported_at: now_secs(),
    history_tracks: history.track_ids.len(),
    history_albums: history.album_ids.len(),
    history_playlists: history.playlist_ids.len(),
    albums_loaded: enriched.albums.len(),
    playlists_loaded: playlist_count,
    tracks: enriched.tracks.len(),
    previews: imported,
    covers: enriched.covers.len(),
    liked: enriched
      .liked
      .len()
      .max(web.as_ref().map_or(0, |library| library.liked_count)),
    artists: enriched.artists,
    account: enriched.account,
  };
  {
    let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
    let mut cache = state.cache.clone();
    cache.imported_tracks = enriched.tracks.clone();
    cache.imported_albums = enriched.albums.clone();
    cache.imported_playlists = enriched.playlists.clone();
    cache.local_import = Some(info.clone());
    write_json(&rt.paths.spotify_cache.join("library.json"), &cache)
      .map_err(|e| format!("Écriture du cache Spotify : {e}"))?;
    state.cache = cache;
  }
  let origin = if info.account {
    format!("du compte Spotify ({})", info.user)
  } else {
    "du Spotify de ce PC".to_string()
  };
  let mut message = format!(
    "{} titres, {} albums, {} playlists importés {origin} — {} écoutables en extraits.",
    info.tracks, info.albums_loaded, info.playlists_loaded, imported
  );
  if info.account {
    message.push_str(&format!(
      " {} titres aimés, {} artistes suivis.",
      info.liked, info.artists
    ));
  }
  if let Some(error) = web_error {
    message.push_str(&format!(" Compte : {error}"));
  }
  Ok(message)
}

/// Exécute l'import (synchrone) ; utilisé par le thread d'arrière-plan et les tests.
pub fn import_local_spotify(rt: &Liner, force: bool) -> Result<String, String> {
  {
    let state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
    if state.importing {
      return Err("Import Spotify déjà en cours.".into());
    }
  }
  {
    let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
    state.importing = true;
    state.error = None;
    state.import_progress = "Préparation de l'import Spotify…".into();
    state.import_revision = state.import_revision.wrapping_add(1);
  }
  let result = run_import(rt, force);
  let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
  state.importing = false;
  state.import_progress.clear();
  state.import_revision = state.import_revision.wrapping_add(1);
  match &result {
    Ok(message) => {
      state.message = Some(message.clone());
      state.error = None;
    }
    Err(error) => {
      state.error = Some(error.clone());
    }
  }
  result
}

impl Liner {
  /// Lance l'import des données Spotify locales dans un thread dédié.
  pub fn spotify_import_local(&self, force: bool) {
    {
      let state = self.spotify.lock().unwrap_or_else(|e| e.into_inner());
      if state.importing {
        return;
      }
      if !force
        && state.cache.local_import.is_some()
        && !upgrade_wanted(state.cache.local_import.as_ref())
      {
        return;
      }
    }
    let rt = runtime().clone();
    let spawned = thread::Builder::new()
      .name("liner-spotify-import".into())
      .spawn(move || {
        let _ = import_local_spotify(&rt, force);
      });
    if spawned.is_err() {
      let mut state = self.spotify.lock().unwrap_or_else(|e| e.into_inner());
      state.importing = false;
      state.import_progress.clear();
      state.error = Some("Impossible de démarrer l'import Spotify.".into());
      state.import_revision = state.import_revision.wrapping_add(1);
    }
  }
}

/// Reconstruit les entrées manquantes de la bibliothèque à partir du cache
/// d'import (démarrage, cache restauré ou import interrompu). Aucun réseau.
pub fn reconcile_cached(rt: &Liner) -> usize {
  let (tracks, playlists) = {
    let state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
    (
      state.cache.imported_tracks.clone(),
      state.cache.imported_playlists.clone(),
    )
  };
  if tracks.is_empty() {
    return 0;
  }
  let mut added = 0usize;
  let mut changed = false;
  let mut present: HashSet<String> = HashSet::new();
  let mut library = write(&rt.library);
  for track in &tracks {
    let Some(url) = track.preview_url.as_ref().filter(|u| !u.is_empty()) else {
      continue;
    };
    let id = format!("sp-{}", track.id);
    let existing = library.track(&id).cloned();
    let cover = existing.as_ref().and_then(|t| t.cover.clone()).or_else(|| {
      track.image_url.as_ref().and_then(|image| {
        let path = rt
          .paths
          .covers
          .join(format!("sp-{}.jpg", library::hash_id(image)));
        path.is_file().then(|| path.to_string_lossy().into_owned())
      })
    });
    if existing.is_none() {
      library.upsert_track(Track {
        id: id.clone(),
        path: preview_cache_path(rt, &track.id)
          .to_string_lossy()
          .into_owned(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone(),
        album_artist: track.artist.clone(),
        genre: String::new(),
        year: None,
        track_no: None,
        duration_ms: if track.duration_ms > 0 {
          track.duration_ms
        } else {
          30_000
        },
        cover,
        remote: true,
        source: "spotify".into(),
        url: Some(url.clone()),
        added_at: now_secs(),
      });
      added += 1;
    }
    present.insert(id);
  }
  for playlist in &playlists {
    let mut seen = HashSet::new();
    let track_ids: Vec<String> = playlist
      .tracks
      .iter()
      .map(|t| format!("sp-{}", t.id))
      .filter(|id| present.contains(id) && seen.insert(id.clone()))
      .collect();
    if track_ids.is_empty() {
      continue;
    }
    let id = format!("sp-pl-{}", playlist.id);
    let unchanged = library
      .playlists()
      .iter()
      .any(|p| p.id == id && p.track_ids == track_ids);
    if !unchanged {
      library.upsert_playlist(&id, &playlist.name, &playlist.description, track_ids);
      changed = true;
    }
  }
  if added > 0 || changed {
    library.save(&rt.paths);
  }
  added
}

/// Import automatique au démarrage si aucune donnée locale n'a encore été récupérée.
pub fn auto_import(rt: &Liner) {
  reconcile_cached(rt);
  let needs = {
    let state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
    state.cache.local_import.is_none()
      || upgrade_wanted(state.cache.local_import.as_ref())
  };
  if needs && (!discover_history_files().is_empty() || spotify_web::load_dbrts().is_some()) {
    rt.spotify_import_local(false);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn field_bytes(field: u32, payload: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = vec![((field << 3) | 2) as u8];
    let mut len = payload.len();
    loop {
      if len < 0x80 {
        out.push(len as u8);
        break;
      }
      out.push((len as u8 & 0x7f) | 0x80);
      len >>= 7;
    }
    out.extend_from_slice(payload);
    out
  }

  fn entry(track: &str, context: &str, hash: &str) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend(field_bytes(1, format!("spotify:track:{track}").as_bytes()));
    payload.extend(field_bytes(2, context.as_bytes()));
    payload.extend(field_bytes(3, hash.as_bytes()));
    field_bytes(1, &payload)
  }

  #[test]
  fn parses_history_entries_in_order_with_context() {
    let t1 = "1oYH3wuTAcnBbwTkauQpnv";
    let t2 = "7eCiTvwXk0GEEhWyNmZ7Rv";
    let a1 = "5cWszAPwSqaro8pl1WsxJ7";
    let p1 = "5SYgI15H1UstOgEdcn9o61";
    let mut data = entry(t1, &format!("spotify:album:{a1}"), "f655ca2042acec7b7c5e");
    data.extend(entry(t2, &format!("spotify:playlist:{p1}"), "89cab61b69a352072e5f12"));
    data.extend(entry(t1, &format!("spotify:album:{a1}"), "aa"));
    let history = parse_play_history(&data);
    assert_eq!(history.track_ids, vec![t1.to_string(), t2.to_string()]);
    assert_eq!(history.album_ids, vec![a1.to_string()]);
    assert_eq!(history.playlist_ids, vec![p1.to_string()]);
    assert_eq!(history.track_album.get(t1).map(String::as_str), Some(a1));
    assert!(!history.track_album.contains_key(t2));
  }

  #[test]
  fn falls_back_to_raw_scan_on_garbage() {
    let raw = b"\x00\xff garbage spotify:track:47UFoOuvrkt4khE7c5aap6 \x01 spotify:playlist:5SYgI15H1UstOgEdcn9o61!";
    let history = parse_play_history(raw);
    assert_eq!(history.track_ids, vec!["47UFoOuvrkt4khE7c5aap6".to_string()]);
    assert_eq!(history.playlist_ids, vec!["5SYgI15H1UstOgEdcn9o61".to_string()]);
  }

  #[test]
  fn parses_embed_entities() {
    let html = r#"<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":{"type":"track","name":"MEOW","uri":"spotify:track:1oYH3wuTAcnBbwTkauQpnv","id":"1oYH3wuTAcnBbwTkauQpnv","artists":[{"name":"A"},{"name":"B"}],"duration":85090,"isExplicit":true,"audioPreview":{"url":"https://p.scdn.co/mp3-preview/x"},"visualIdentity":{"image":[{"url":"https://img/a.jpg"}]}}}}}}}</script></html>"#;
    let data = extract_next_data(html).expect("next data");
    let entity = embed_entity(&data).expect("entity");
    let track = track_from_entity(entity, "Alb", None).expect("track");
    assert_eq!(track.id, "1oYH3wuTAcnBbwTkauQpnv");
    assert_eq!(track.artist, "A, B");
    assert_eq!(track.duration_ms, 85090);
    assert_eq!(track.preview_url.as_deref(), Some("https://p.scdn.co/mp3-preview/x"));
    assert_eq!(track.image_url.as_deref(), Some("https://img/a.jpg"));
    assert!(track.explicit);

    let album_html = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":{"type":"album","name":"Alb","subtitle":"Art","visualIdentity":{"image":[{"url":"https://img/b.jpg"}]},"trackList":[{"uri":"spotify:track:1oYH3wuTAcnBbwTkauQpnv","title":"T","subtitle":"Art","duration":1000,"audioPreview":{"url":"https://p"}}]}}}}}}</script>"#;
    let album_data = extract_next_data(album_html).unwrap();
    let album_entity = embed_entity(&album_data).unwrap();
    let album = album_from_entity(album_entity, "5cWszAPwSqaro8pl1WsxJ7").expect("album");
    assert_eq!(album.artist, "Art");
    assert_eq!(album.tracks.len(), 1);
    assert_eq!(album.tracks[0].album, "Alb");
    assert_eq!(album.tracks[0].preview_url.as_deref(), Some("https://p"));
  }
}
