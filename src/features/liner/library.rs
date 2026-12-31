//! Bibliothèque locale : scan des dossiers, lecture des métadonnées, pochettes,
//! favoris, playlists et morceaux mis en cache pour le hors-ligne.

use std::{
  collections::HashSet,
  fs,
  path::{Path, PathBuf},
  time::{SystemTime, UNIX_EPOCH},
};

use lofty::{
  file::{AudioFile, TaggedFileExt},
  probe::Probe,
  tag::{Accessor, ItemKey},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use super::{Paths, read_json, write_json};

pub const AUDIO_EXTENSIONS: &[&str] = &[
  "mp3", "flac", "m4a", "aac", "ogg", "oga", "wav", "aiff", "aif", "alac", "mp4", "m4b",
];

pub fn is_audio_file(path: &Path) -> bool {
  path
    .extension()
    .and_then(|ext| ext.to_str())
    .map(|ext| AUDIO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
    .unwrap_or(false)
}

fn now_secs() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_secs())
    .unwrap_or(0)
}

pub fn hash_id(text: &str) -> String {
  let mut hasher = Sha256::new();
  hasher.update(text.as_bytes());
  let digest = hasher.finalize();
  digest.iter().take(10).map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Track {
  pub id: String,
  pub path: String,
  pub title: String,
  pub artist: String,
  pub album: String,
  pub album_artist: String,
  pub genre: String,
  pub year: Option<u32>,
  pub track_no: Option<u32>,
  pub duration_ms: u64,
  #[serde(default)]
  pub cover: Option<String>,
  #[serde(default)]
  pub remote: bool,
  #[serde(default)]
  pub source: String,
  #[serde(default)]
  pub url: Option<String>,
  #[serde(default)]
  pub added_at: u64,
}

impl Track {
  pub fn display_duration(&self) -> String {
    let seconds = self.duration_ms / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
  }

  pub fn file_exists(&self) -> bool {
    Path::new(&self.path).is_file()
  }

  /// Clé stable pour les paroles et les pochettes.
  pub fn cache_key(&self) -> String {
    super::lyrics::cache_key(&self.artist, &self.title)
  }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Playlist {
  pub id: String,
  pub name: String,
  #[serde(default)]
  pub description: String,
  #[serde(default)]
  pub track_ids: Vec<String>,
  #[serde(default)]
  pub created_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
struct LibraryFile {
  tracks: Vec<Track>,
  liked: Vec<String>,
  playlists: Vec<Playlist>,
  scanned_at: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Library {
  tracks: Vec<Track>,
  liked: HashSet<String>,
  playlists: Vec<Playlist>,
  scanned_at: u64,
  revision: u64,
  scanning: bool,
  scan_progress: String,
}

impl Library {
  pub fn load(paths: &Paths) -> Self {
    let file: LibraryFile = read_json(&paths.library).unwrap_or_default();
    let mut tracks = file.tracks;
    // Les morceaux distants sans cache local restent tant qu'une URL de flux existe.
    tracks.retain(|t| {
      !t.remote
        || Path::new(&t.path).is_file()
        || t.url.as_deref().is_some_and(|url| !url.is_empty())
    });
    Self {
      tracks,
      liked: file.liked.into_iter().collect(),
      playlists: file.playlists,
      scanned_at: file.scanned_at,
      revision: 1,
      scanning: false,
      scan_progress: String::new(),
    }
  }

  pub fn save(&self, paths: &Paths) {
    let file = LibraryFile {
      tracks: self.tracks.clone(),
      liked: self.liked.iter().cloned().collect(),
      playlists: self.playlists.clone(),
      scanned_at: self.scanned_at,
    };
    if let Err(error) = write_json(&paths.library, &file) {
      eprintln!("Liner : impossible d'enregistrer la bibliothèque : {error}");
    }
  }

  pub fn revision(&self) -> u64 {
    self.revision
  }

  pub fn scanning(&self) -> bool {
    self.scanning
  }

  pub fn is_scanning(&self) -> bool {
    self.scanning
  }

  pub fn scan_progress(&self) -> &str {
    &self.scan_progress
  }

  pub fn tracks(&self) -> &[Track] {
    &self.tracks
  }

  pub fn track(&self, id: &str) -> Option<&Track> {
    self.tracks.iter().find(|t| t.id == id)
  }

  pub fn find_by_path(&self, path: &Path) -> Option<&Track> {
    let path = path.to_string_lossy();
    self.tracks.iter().find(|t| t.path == path)
  }

  pub fn is_liked(&self, id: &str) -> bool {
    self.liked.contains(id)
  }

  pub fn liked_tracks(&self) -> Vec<Track> {
    self
      .tracks
      .iter()
      .filter(|t| self.liked.contains(&t.id))
      .cloned()
      .collect()
  }

  pub fn cached_tracks(&self) -> Vec<Track> {
    self
      .tracks
      .iter()
      .filter(|t| t.remote && t.file_exists())
      .cloned()
      .collect()
  }

  pub fn local_tracks(&self) -> Vec<Track> {
    let mut tracks: Vec<Track> = self.tracks.iter().filter(|t| !t.remote).cloned().collect();
    tracks.sort_by(|a, b| {
      a.artist
        .to_lowercase()
        .cmp(&b.artist.to_lowercase())
        .then(a.album.to_lowercase().cmp(&b.album.to_lowercase()))
        .then(a.track_no.cmp(&b.track_no))
        .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    tracks
  }

  /// Catalogue complet : morceaux locaux puis flux distants (Spotify) uniques.
  pub fn all_tracks(&self) -> Vec<Track> {
    let mut tracks = self.local_tracks();
    let mut seen: HashSet<String> = tracks.iter().map(|t| t.id.clone()).collect();
    for track in &self.tracks {
      if track.remote
        && track.url.as_deref().is_some_and(|url| !url.is_empty())
        && seen.insert(track.id.clone())
      {
        tracks.push(track.clone());
      }
    }
    tracks
  }

  /// Insère ou remplace une playlist (import Spotify, synchronisation).
  pub fn upsert_playlist(
    &mut self,
    id: &str,
    name: &str,
    description: &str,
    track_ids: Vec<String>,
  ) {
    let name = name.trim();
    if name.is_empty() {
      return;
    }
    let playlist = Playlist {
      id: id.to_string(),
      name: name.to_string(),
      description: description.to_string(),
      track_ids,
      created_at: now_secs(),
    };
    if let Some(slot) = self.playlists.iter_mut().find(|p| p.id == id) {
      let created = slot.created_at;
      *slot = Playlist {
        created_at: created,
        ..playlist
      };
    } else {
      self.playlists.push(playlist);
    }
    self.revision += 1;
  }

  pub fn playlists(&self) -> &[Playlist] {
    &self.playlists
  }

  pub fn playlist_tracks(&self, playlist_id: &str) -> Vec<Track> {
    let Some(playlist) = self.playlists.iter().find(|p| p.id == playlist_id) else {
      return Vec::new();
    };
    playlist
      .track_ids
      .iter()
      .filter_map(|id| self.track(id).cloned())
      .collect()
  }

  pub fn toggle_like(&mut self, id: &str) -> bool {
    let liked = if self.liked.contains(id) {
      self.liked.remove(id);
      false
    } else {
      self.liked.insert(id.to_string());
      true
    };
    self.revision += 1;
    liked
  }

  pub fn create_playlist(&mut self, name: &str) -> Playlist {
    let name = name.trim();
    let name = if name.is_empty() {
      "Nouvelle playlist"
    } else {
      name
    };
    let playlist = Playlist {
      id: format!("pl-{}", &hash_id(&format!("{name}-{}", now_secs()))[..10]),
      name: name.to_string(),
      description: String::new(),
      track_ids: Vec::new(),
      created_at: now_secs(),
    };
    self.playlists.push(playlist.clone());
    self.revision += 1;
    playlist
  }

  pub fn delete_playlist(&mut self, id: &str) {
    self.playlists.retain(|p| p.id != id);
    self.revision += 1;
  }

  pub fn add_to_playlist(&mut self, playlist_id: &str, track_id: &str) {
    if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == playlist_id)
      && !playlist.track_ids.iter().any(|id| id == track_id)
    {
      playlist.track_ids.push(track_id.to_string());
      self.revision += 1;
    }
  }

  pub fn remove_from_playlist(&mut self, playlist_id: &str, track_id: &str) {
    if let Some(playlist) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
      playlist.track_ids.retain(|id| id != track_id);
      self.revision += 1;
    }
  }

  /// Insère ou remplace un morceau (utilisé pour les extraits Spotify mis en cache).
  pub fn upsert_track(&mut self, track: Track) {
    if let Some(slot) = self.tracks.iter_mut().find(|t| t.id == track.id) {
      *slot = track;
    } else {
      self.tracks.push(track);
    }
    self.revision += 1;
  }

  pub fn remove_missing(&mut self) {
    let before = self.tracks.len();
    self.tracks.retain(|t| t.file_exists());
    if self.tracks.len() != before {
      self.revision += 1;
    }
  }

  pub fn begin_scan(&mut self) {
    self.scanning = true;
    self.scan_progress = "Préparation de l'analyse…".into();
    self.revision += 1;
  }

  pub fn abort_scan(&mut self) {
    self.scanning = false;
    self.scan_progress.clear();
    self.revision += 1;
  }

  /// Analyse `folders` sur un brouillon (sans verrouiller la bibliothèque live).
  pub fn scanned_copy(&self, folders: &[String], covers: &Path) -> Library {
    let mut draft = self.clone();
    draft.apply_scan(folders, covers);
    draft.scanning = false;
    draft.revision = self.revision + 1;
    draft
  }

  pub fn apply_scan(&mut self, folders: &[String], covers: &Path) {
    let mut scanned: Vec<Track> = Vec::new();
    let roots: Vec<PathBuf> = folders
      .iter()
      .map(PathBuf::from)
      .filter(|p| p.is_dir())
      .collect();
    let total_roots = roots.len().max(1) as u64;
    for (index, root) in roots.iter().enumerate() {
      self.scan_progress = format!(
        "Analyse de {} ({}/{})",
        root.display(),
        index + 1,
        total_roots
      );
      for entry in WalkDir::new(root)
        .follow_links(false)
        .max_depth(8)
        .into_iter()
        .filter_entry(|entry| {
          let name = entry.file_name().to_string_lossy();
          !entry.file_type().is_dir()
            || !(name.starts_with('.') || name == "node_modules" || name == "$RECYCLE.BIN")
        })
        .filter_map(Result::ok)
      {
        if !entry.file_type().is_file() {
          continue;
        }
        let path = entry.path();
        if !is_audio_file(path) {
          continue;
        }
        if let Some(track) = read_track(path, covers) {
          scanned.push(track);
        }
        if scanned.len() % 16 == 0 {
          self.scan_progress = format!(
            "{} morceaux · {}",
            scanned.len(),
            root
              .file_name()
              .map(|n| n.to_string_lossy())
              .unwrap_or_default()
          );
        }
      }
    }
    scanned.sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
    scanned.dedup_by(|a, b| a.path == b.path);
    // conserve les morceaux distants (cache Spotify)
    let mut remote: Vec<Track> = self.tracks.drain(..).filter(|t| t.remote).collect();
    for track in scanned {
      if !remote.iter().any(|r| r.path == track.path) {
        remote.push(track);
      }
    }
    self.tracks = remote;
    let tracks = &self.tracks;
    self.liked.retain(|id| tracks.iter().any(|t| &t.id == id));
    self.scanned_at = now_secs();
    self.scan_progress.clear();
  }
}

/// Lit les tags d'un fichier audio. Retourne `None` si le fichier est illisible.
pub fn read_track(path: &Path, covers: &Path) -> Option<Track> {
  let tagged = match Probe::open(path).and_then(|probe| probe.read()) {
    Ok(tagged) => tagged,
    Err(_) => return None,
  };
  let props = tagged.properties();
  let duration_ms = props.duration().as_millis() as u64;
  let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
  let stem = path
    .file_stem()
    .and_then(|s| s.to_str())
    .unwrap_or("Sans titre")
    .to_string();
  let clean = |value: Option<std::borrow::Cow<'_, str>>, fallback: &str| {
    value
      .map(|v| v.trim().to_string())
      .filter(|v| !v.is_empty())
      .unwrap_or_else(|| fallback.to_string())
  };
  let title = clean(tag.and_then(|t| t.title()), &stem);
  let artist = clean(tag.and_then(|t| t.artist()), "Artiste inconnu");
  let album = clean(tag.and_then(|t| t.album()), "Album inconnu");
  let album_artist = clean(
    tag.and_then(|t| t.get_string(&ItemKey::AlbumArtist).map(|s| s.into())),
    &artist,
  );
  let genre = clean(tag.and_then(|t| t.genre().map(|g| g.into())), "");
  let year = tag.and_then(|t| t.year());
  let track_no = tag.and_then(|t| t.track());
  let album_key = format!("{album_artist}|{album}");
  let mut cover = None;
  if let Some(picture) = tag.and_then(|t| t.pictures().first()) {
    cover = save_cover(covers, &album_key, picture.data(), picture.mime_type());
  }
  if cover.is_none() {
    if let Some(parent) = path.parent() {
      for name in [
        "cover.jpg",
        "cover.png",
        "folder.jpg",
        "folder.png",
        "front.jpg",
        "Front.jpg",
        "Cover.jpg",
      ] {
        let candidate = parent.join(name);
        if candidate.is_file() {
          cover = Some(candidate.to_string_lossy().into_owned());
          break;
        }
      }
    }
  }
  let path_text = path.to_string_lossy().into_owned();
  Some(Track {
    id: format!("loc-{}", hash_id(&path_text)),
    path: path_text,
    title,
    artist,
    album,
    album_artist,
    genre,
    year,
    track_no,
    duration_ms,
    cover,
    remote: false,
    source: "local".into(),
    url: None,
    added_at: fs::metadata(path)
      .and_then(|m| m.created().or_else(|_| m.modified()))
      .ok()
      .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
      .map(|d| d.as_secs())
      .unwrap_or(0),
  })
}

fn save_cover(
  covers: &Path,
  key: &str,
  data: &[u8],
  mime: Option<&lofty::picture::MimeType>,
) -> Option<String> {
  if data.is_empty() || data.len() > 12 * 1024 * 1024 {
    return None;
  }
  let ext = match mime.map(|m| format!("{m:?}").to_lowercase()) {
    Some(m) if m.contains("png") => "png",
    Some(m) if m.contains("webp") => "webp",
    _ => "jpg",
  };
  let _ = fs::create_dir_all(covers);
  let target = covers.join(format!("{}.{}", &hash_id(key)[..16], ext));
  if !target.is_file() {
    fs::write(&target, data).ok()?;
  }
  Some(target.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn detects_audio_extensions_case_insensitively() {
    assert!(is_audio_file(Path::new("a/B.flac")));
    assert!(is_audio_file(Path::new("x.mp3")));
    assert!(!is_audio_file(Path::new("cover.jpg")));
  }

  #[test]
  fn playlists_and_likes_update_revision() {
    let mut library = Library::default();
    let start = library.revision();
    let playlist = library.create_playlist("Soirée");
    assert!(library.revision() > start);
    assert_eq!(library.playlists().len(), 1);
    library.add_to_playlist(&playlist.id, "loc-1");
    library.add_to_playlist(&playlist.id, "loc-1");
    assert_eq!(library.playlists()[0].track_ids, vec!["loc-1".to_string()]);
    assert!(library.toggle_like("loc-1"));
    assert!(library.is_liked("loc-1"));
    assert!(!library.toggle_like("loc-1"));
    library.delete_playlist(&playlist.id);
    assert!(library.playlists().is_empty());
  }
}
