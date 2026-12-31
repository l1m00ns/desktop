//! Noyau Liner : préférences persistées, chemins locaux, thèmes, bibliothèque,
//! lecteur audio, add-ons, paroles et Spotify. Un seul état par processus.

pub mod addons;
pub mod library;
pub mod lyrics;
pub mod overlay;
pub mod player;
pub mod spotify;
pub mod spotify_local;
pub mod spotify_web;
pub mod themes;

use std::{
  fs, io,
  path::{Path, PathBuf},
  sync::{Arc, Mutex, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard},
};

use directories::BaseDirs;
use gpui::{Rgba, WindowAppearance};
use serde::{Deserialize, Serialize};

use crate::shared::{
  local_file::{SyncFile, atomic_replace},
  ui::AccentTones,
};

pub use addons::AddonRegistry;
pub use library::Library;
pub use player::{Playable, Player};
pub use themes::{ThemeDef, ThemePalette};

pub const APP_DIR: &str = "Liner";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
  #[default]
  System,
  Light,
  Dark,
}

impl ThemeMode {
  pub fn label(self) -> &'static str {
    match self {
      Self::System => "Système",
      Self::Light => "Clair",
      Self::Dark => "Sombre",
    }
  }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LyricsLayout {
  #[default]
  Cinema,
  Focus,
  Karaoke,
  Text,
}

impl LyricsLayout {
  pub const ALL: [Self; 4] = [Self::Cinema, Self::Focus, Self::Karaoke, Self::Text];

  pub fn label(self) -> &'static str {
    match self {
      Self::Cinema => "Cinéma",
      Self::Focus => "Épuré",
      Self::Karaoke => "Karaoké",
      Self::Text => "Texte",
    }
  }

  pub fn description(self) -> &'static str {
    match self {
      Self::Cinema => "Grande scène, brouillard lumineux, ligne active au centre.",
      Self::Focus => "Sans brouillard, lecture posée, idéale pour suivre les mots.",
      Self::Karaoke => "Ligne active épinglée en haut, la suite défile dessous.",
      Self::Text => "Paroles en texte simple, ligne courante en surbrillance.",
    }
  }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
  pub theme_id: String,
  pub mode: ThemeMode,
  pub use_theme_accent: bool,
  /// Gain linéaire 0.0..=1.5 (1.0 = 100 %, 1.5 = 150 %).
  pub volume: f32,
  pub ear_warning_seen: bool,
  pub limiter: bool,
  pub limiter_ceiling: f32,
  pub playback_speed: f32,
  pub lyrics_layout: LyricsLayout,
  pub lyrics_font_scale: f32,
  pub lyrics_fog: bool,
  pub lyrics_offset_ms: f64,
  pub overlay_enabled: bool,
  pub overlay_watermark: bool,
  pub overlay_opacity: f32,
  pub show_watermark_main: bool,
  pub watermark_text: String,
  pub local_folders: Vec<String>,
  pub spotify_client_id: String,
  pub spotify_client_secret: String,
  pub spotify_redirect_port: u16,
  pub spotify_public_fallback: bool,
  pub enabled_addons: Vec<String>,
  pub disabled_addons: Vec<String>,
  pub onboarding_done: bool,
  pub language: String,
  pub audio_quality: String,
  pub normalize_volume: bool,
  pub crossfade_ms: u32,
  pub gapless: bool,
  pub show_covers: bool,
  pub cover_rounding: f32,
  pub cover_shadow: bool,
  pub cover_quality: String,
  pub favorite_genres: Vec<String>,
}

impl Default for Prefs {
  fn default() -> Self {
    Self {
      theme_id: "obsidienne".into(),
      mode: ThemeMode::System,
      use_theme_accent: true,
      volume: 0.7,
      ear_warning_seen: false,
      limiter: true,
      limiter_ceiling: 0.92,
      playback_speed: 1.,
      lyrics_layout: LyricsLayout::Cinema,
      lyrics_font_scale: 1.,
      lyrics_fog: true,
      lyrics_offset_ms: 0.,
      overlay_enabled: false,
      overlay_watermark: true,
      overlay_opacity: 0.94,
      show_watermark_main: true,
      watermark_text: "Liner".into(),
      local_folders: Vec::new(),
      spotify_client_id: String::new(),
      spotify_client_secret: String::new(),
      spotify_redirect_port: 8888,
      spotify_public_fallback: false,
      enabled_addons: Vec::new(),
      disabled_addons: Vec::new(),
      onboarding_done: false,
      language: "auto".into(),
      audio_quality: "high".into(),
      normalize_volume: false,
      crossfade_ms: 0,
      gapless: true,
      show_covers: true,
      cover_rounding: 12.,
      cover_shadow: true,
      cover_quality: "standard".into(),
      favorite_genres: Vec::new(),
    }
  }
}

impl Prefs {
  pub fn clamp(&mut self) {
    if !self.volume.is_finite() {
      self.volume = 0.7;
    }
    self.volume = self.volume.clamp(0., 1.5);
    if !self.limiter_ceiling.is_finite() {
      self.limiter_ceiling = 0.92;
    }
    self.limiter_ceiling = self.limiter_ceiling.clamp(0.5, 1.);
    if !self.playback_speed.is_finite() {
      self.playback_speed = 1.;
    }
    self.playback_speed = self.playback_speed.clamp(0.5, 2.);
    if !self.lyrics_font_scale.is_finite() {
      self.lyrics_font_scale = 1.;
    }
    self.lyrics_font_scale = self.lyrics_font_scale.clamp(0.75, 1.5);
    if !self.overlay_opacity.is_finite() {
      self.overlay_opacity = 0.94;
    }
    self.overlay_opacity = self.overlay_opacity.clamp(0.4, 1.);
    if self.spotify_redirect_port < 1024 {
      self.spotify_redirect_port = 8888;
    }
    if !self.cover_rounding.is_finite() {
      self.cover_rounding = 12.;
    }
    self.cover_rounding = self.cover_rounding.clamp(0., 32.);
    self.crossfade_ms = self.crossfade_ms.min(12_000);
    if !matches!(self.audio_quality.as_str(), "standard" | "high" | "studio") {
      self.audio_quality = "high".into();
    }
    if !matches!(self.cover_quality.as_str(), "standard" | "ultra") {
      self.cover_quality = "standard".into();
    }
    if self.watermark_text.trim().is_empty() {
      self.watermark_text = "Liner".into();
    }
    if self.lyrics_offset_ms.abs() > 30_000. {
      self.lyrics_offset_ms = self.lyrics_offset_ms.clamp(-30_000., 30_000.);
    }
  }
}

pub struct Paths {
  pub root: PathBuf,
  pub cache: PathBuf,
  pub addons: PathBuf,
  pub lyrics: PathBuf,
  pub downloads: PathBuf,
  pub covers: PathBuf,
  pub prefs: PathBuf,
  pub library: PathBuf,
  pub playlists: PathBuf,
  pub spotify_tokens: PathBuf,
  pub spotify_cache: PathBuf,
}

impl Paths {
  fn discover() -> Self {
    let root = BaseDirs::new()
      .map(|dirs| dirs.data_local_dir().join(APP_DIR))
      .unwrap_or_else(|| std::env::temp_dir().join(APP_DIR));
    let cache = root.join("cache");
    let addons = root.join("addons");
    let lyrics = root.join("lyrics");
    let downloads = root.join("downloads");
    let covers = cache.join("covers");
    let prefs = root.join("liner.json");
    let library = root.join("library.json");
    let playlists = root.join("playlists.json");
    let spotify_tokens = root.join("spotify-tokens.json");
    let spotify_cache = cache.join("spotify");
    for dir in [
      &root,
      &cache,
      &addons,
      &lyrics,
      &downloads,
      &covers,
      &spotify_cache,
    ] {
      let _ = fs::create_dir_all(dir);
    }
    Self {
      root,
      cache,
      addons,
      lyrics,
      downloads,
      covers,
      prefs,
      library,
      playlists,
      spotify_tokens,
      spotify_cache,
    }
  }
}

pub struct Liner {
  pub paths: Paths,
  prefs: RwLock<Prefs>,
  pub library: RwLock<Library>,
  pub player: Player,
  pub addons: RwLock<AddonRegistry>,
  pub spotify: Mutex<spotify::SpotifyState>,
  pub scans: Mutex<Vec<PathBuf>>,
}

static RUNTIME: OnceLock<Arc<Liner>> = OnceLock::new();

/// Accès global au noyau. Initialisé par `init` au démarrage de l'application.
pub fn runtime() -> &'static Arc<Liner> {
  RUNTIME.get_or_init(|| Arc::new(Liner::load(false)))
}

pub fn init() -> &'static Arc<Liner> {
  let runtime = RUNTIME.get_or_init(|| Arc::new(Liner::load(true)));
  runtime.apply_audio_prefs();
  spotify_local::auto_import(runtime);
  runtime
}

pub fn read<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
  lock.read().unwrap_or_else(|e| e.into_inner())
}

pub fn write<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
  lock.write().unwrap_or_else(|e| e.into_inner())
}

impl Liner {
  fn load(open_player: bool) -> Self {
    let paths = Paths::discover();
    let mut prefs = read_json::<Prefs>(&paths.prefs).unwrap_or_default();
    prefs.clamp();
    if prefs.local_folders.is_empty()
      && let Some(dirs) = directories::UserDirs::new()
      && let Some(music) = dirs.audio_dir()
      && music.is_dir()
    {
      prefs
        .local_folders
        .push(music.to_string_lossy().into_owned());
    }
    let library = Library::load(&paths);
    let addons = AddonRegistry::load(&paths, &prefs);
    let spotify = spotify::SpotifyState::load(&paths, &prefs);
    let player = if open_player {
      Player::new(
        paths.cache.clone(),
        prefs.volume,
        prefs.playback_speed,
        prefs.limiter,
        prefs.limiter_ceiling,
      )
    } else {
      Player::detached()
    };
    Self {
      paths,
      prefs: RwLock::new(prefs),
      library: RwLock::new(library),
      player,
      addons: RwLock::new(addons),
      spotify: Mutex::new(spotify),
      scans: Mutex::new(Vec::new()),
    }
  }

  pub fn prefs(&self) -> Prefs {
    read(&self.prefs).clone()
  }

  pub fn library_snapshot(&self) -> Library {
    read(&self.library).clone()
  }

  /// Signature légère (bibliothèque, import Spotify) pour réveiller l'interface.
  pub fn media_revision(&self) -> (u64, u64) {
    let library = read(&self.library).revision();
    let spotify = self
      .spotify
      .lock()
      .unwrap_or_else(|e| e.into_inner())
      .import_revision;
    (library, spotify)
  }

  pub fn set_prefs(&self, next: Prefs) {
    let mut next = next;
    next.clamp();
    {
      let mut prefs = write(&self.prefs);
      *prefs = next.clone();
    }
    if let Err(error) = write_json(&self.paths.prefs, &next) {
      eprintln!("Liner : impossible d'enregistrer les préférences : {error}");
    }
  }

  pub fn update_prefs(&self, edit: impl FnOnce(&mut Prefs)) {
    let mut prefs = self.prefs();
    edit(&mut prefs);
    prefs.clamp();
    self.set_prefs(prefs);
  }

  /// Met à jour le volume en mémoire sans toucher au disque (glissement du curseur).
  pub fn set_live_volume(&self, volume: f32) {
    write(&self.prefs).volume = if volume.is_finite() {
      volume.clamp(0., 1.5)
    } else {
      0.7
    };
  }

  /// Écrit les préférences courantes sur disque (à la fermeture de la fenêtre).
  pub fn save_prefs(&self) {
    let prefs = self.prefs();
    if let Err(error) = write_json(&self.paths.prefs, &prefs) {
      eprintln!("Liner : impossible d'enregistrer les préférences : {error}");
    }
  }

  pub fn effective_dark(&self, appearance: WindowAppearance) -> bool {
    let mode = read(&self.prefs).mode;
    match mode {
      ThemeMode::System => matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
      ),
      ThemeMode::Light => false,
      ThemeMode::Dark => true,
    }
  }

  pub fn theme_defs(&self) -> Vec<ThemeDef> {
    let mut themes = themes::builtin_themes();
    let addon_themes = read(&self.addons).theme_defs();
    for theme in addon_themes {
      if !themes.iter().any(|t| t.id == theme.id) {
        themes.push(theme);
      } else if let Some(slot) = themes.iter_mut().find(|t| t.id == theme.id) {
        *slot = theme;
      }
    }
    themes
  }

  pub fn active_theme(&self) -> ThemeDef {
    let id = read(&self.prefs).theme_id.clone();
    self
      .theme_defs()
      .into_iter()
      .find(|theme| theme.id == id)
      .unwrap_or_else(|| themes::builtin_themes().remove(0))
  }

  pub fn palette(&self, appearance: WindowAppearance) -> ThemePalette {
    let dark = self.effective_dark(appearance);
    self.active_theme().palette(dark)
  }

  pub fn accent_tones(&self, appearance: WindowAppearance) -> AccentTones {
    let palette = self.palette(appearance);
    AccentTones {
      fill: palette.accent,
      text: palette.accent,
      ink: palette.accent_ink,
    }
  }

  /// Les plugins actifs peuvent ajuster le limiteur, le fondu et le watermark.
  pub fn plugin_effects(&self) -> addons::Effects {
    read(&self.addons).effects()
  }

  pub fn watermark(&self) -> Option<(String, f32)> {
    let prefs = self.prefs();
    let effects = self.plugin_effects();
    let text = effects
      .watermark_text
      .clone()
      .filter(|t| !t.trim().is_empty())
      .unwrap_or_else(|| prefs.watermark_text.trim().to_string());
    (!text.is_empty()).then_some((text, effects.watermark_opacity.unwrap_or(0.42)))
  }

  pub fn enable_addon(&self, id: &str, enabled: bool) {
    self.update_prefs(|prefs| {
      prefs.disabled_addons.retain(|x| x != id);
      prefs.enabled_addons.retain(|x| x != id);
      if enabled {
        prefs.enabled_addons.push(id.to_string());
      } else {
        prefs.disabled_addons.push(id.to_string());
      }
    });
    self.apply_audio_prefs();
  }

  pub fn apply_audio_prefs(&self) {
    let prefs = self.prefs();
    let effects = self.plugin_effects();
    let ceiling = effects
      .limiter_ceiling
      .unwrap_or(prefs.limiter_ceiling)
      .clamp(0.5, 1.);
    self
      .player
      .configure(prefs.volume, prefs.playback_speed, prefs.limiter, ceiling);
  }
}

impl Liner {
  /// Lance l'analyse des dossiers locaux dans un thread dédié (sans bloquer l'UI).
  pub fn start_scan(&self) {
    {
      let mut library = write(&self.library);
      if library.scanning() {
        return;
      }
      library.begin_scan();
    }
    let spawned = std::thread::Builder::new()
      .name("liner-scan".into())
      .spawn(|| {
        let rt = runtime();
        let folders = rt.prefs().local_folders;
        let covers = rt.paths.covers.clone();
        let draft = {
          let library = read(&rt.library);
          library.scanned_copy(&folders, &covers)
        };
        draft.save(&rt.paths);
        {
          let mut library = write(&rt.library);
          *library = draft;
        }
      });
    if spawned.is_err() {
      write(&self.library).abort_scan();
    }
  }

  pub fn playable(&self, track: &library::Track) -> Playable {
    Playable::from_track(track, &self.paths.cache)
  }

  pub fn play_tracks(&self, tracks: &[library::Track], start: usize) {
    let queue: Vec<Playable> = tracks.iter().map(|track| self.playable(track)).collect();
    self.player.play_queue(queue, start);
  }

  /// File mélangée (Fisher-Yates) sur les morceaux fournis.
  pub fn play_shuffled(&self, tracks: &[library::Track]) {
    let mut queue: Vec<Playable> = tracks.iter().map(|track| self.playable(track)).collect();
    for index in (1..queue.len()).rev() {
      let swap = (rand::random::<u64>() % (index as u64 + 1)) as usize;
      queue.swap(index, swap);
    }
    if !queue.is_empty() {
      self.player.play_queue(queue, 0);
    }
  }

  /// Source de « Ma Vague » hors-ligne : favoris puis tout le catalogue local.
  pub fn wave_tracks(&self) -> Vec<library::Track> {
    let library = read(&self.library);
    let mut tracks = library.liked_tracks();
    for track in library.local_tracks() {
      if !tracks.iter().any(|liked| liked.id == track.id) {
        tracks.push(track);
      }
    }
    tracks
  }

  /// Morceaux Spotify (extraits 30 s) mis en cache ou dans la bibliothèque.
  pub fn remote_tracks(&self) -> Vec<library::Track> {
    read(&self.library)
      .tracks()
      .iter()
      .filter(|track| track.remote)
      .cloned()
      .collect()
  }

  /// Paroles locales (fichier .lrc voisin, cache ou tags embarqués).
  pub fn lyrics_local(&self, track: &library::Track) -> Option<lyrics::LyricsDoc> {
    let key = track.cache_key();
    if track.remote || track.path.ends_with(".mp3") && !Path::new(&track.path).is_file() {
      let path = self.paths.lyrics.join(format!("{key}.json"));
      return read_json(&path);
    }
    lyrics::load_local(Path::new(&track.path), &self.paths.lyrics, &key)
  }

  /// Lance une récupération LRCLIB en arrière-plan si aucune parole locale n'existe.
  pub fn fetch_lyrics(&self, track: &library::Track) {
    if track.remote {
      return;
    }
    let key = track.cache_key();
    if self.paths.lyrics.join(format!("{key}.json")).is_file() {
      return;
    }
    let audio = PathBuf::from(&track.path);
    if audio.with_extension("lrc").is_file() {
      return;
    }
    if !audio.is_file() {
      return;
    }
    let dir = self.paths.lyrics.clone();
    let artist = track.artist.clone();
    let title = track.title.clone();
    let album = track.album.clone();
    let duration = track.duration_ms;
    let _ = std::thread::Builder::new()
      .name("liner-lyrics".into())
      .spawn(move || {
        let _ = lyrics::fetch_lrclib(dir, key, artist, title, album, duration);
      });
  }
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
  let bytes = fs::read(path).ok()?;
  serde_json::from_slice(&bytes).ok()
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
  atomic_replace(path, SyncFile::BeforeReplace, |file| {
    serde_json::to_writer(file, value).map_err(Into::into)
  })
}

/// Convertit une couleur de thème en Rgba gpui.
pub fn rgba(hex: u32) -> Rgba {
  themes::hex_color(hex)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn prefs_clamp_volume_and_offsets() {
    let mut prefs = Prefs::default();
    prefs.volume = 9.;
    prefs.limiter_ceiling = 0.1;
    prefs.lyrics_offset_ms = 999_999.;
    prefs.spotify_redirect_port = 80;
    prefs.watermark_text = "  ".into();
    prefs.clamp();
    assert_eq!(prefs.volume, 1.5);
    assert_eq!(prefs.limiter_ceiling, 0.5);
    assert_eq!(prefs.lyrics_offset_ms, 30_000.);
    assert_eq!(prefs.spotify_redirect_port, 8888);
    assert_eq!(prefs.watermark_text, "Liner");
  }

  #[test]
  fn default_prefs_target_70_percent_with_limiter() {
    let prefs = Prefs::default();
    assert!((prefs.volume - 0.7).abs() < 1e-6);
    assert!(prefs.limiter);
    assert!(prefs.use_theme_accent);
  }
}
