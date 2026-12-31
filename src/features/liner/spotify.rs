//! Spotify : connexion OAuth PKCE (sans secret embarqué), synchronisation de la
//! bibliothèque personnelle dans un cache hors-ligne, recherche publique facultative
//! (client credentials fournis par l'utilisateur) et lecture des extraits disponibles.

use std::{
  fs,
  io::{BufRead, BufReader, Write},
  net::TcpListener,
  path::PathBuf,
  sync::atomic::{AtomicBool, Ordering},
  thread,
  time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::Engine as _;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Liner, Paths, Playable, Prefs, read_json, runtime, write_json};

const AUTHORIZE_URL: &str = "https://accounts.spotify.com/authorize";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const API: &str = "https://api.spotify.com/v1";
const SCOPES: &str = "user-library-read playlist-read-private playlist-read-collaborative user-read-private user-read-email";
const REDIRECT_PATH: &str = "/callback";

fn now_secs() -> i64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_secs() as i64)
    .unwrap_or(0)
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SpotifyProfile {
  pub id: String,
  pub display_name: String,
  pub email: String,
  pub product: String,
  pub image_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct SpotifyTrack {
  pub id: String,
  pub uri: String,
  pub title: String,
  pub artist: String,
  pub album: String,
  pub duration_ms: u64,
  pub preview_url: Option<String>,
  pub image_url: Option<String>,
  #[serde(default)]
  pub explicit: bool,
  #[serde(default)]
  pub added_at: String,
}

impl SpotifyTrack {
  pub fn has_preview(&self) -> bool {
    self.preview_url.as_deref().is_some_and(|u| !u.is_empty())
  }

  pub fn display_duration(&self) -> String {
    let seconds = self.duration_ms / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
  }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SpotifyPlaylist {
  pub id: String,
  pub name: String,
  pub description: String,
  pub owner: String,
  pub image_url: Option<String>,
  pub track_count: usize,
  pub tracks: Vec<SpotifyTrack>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SpotifyAlbum {
  pub id: String,
  pub name: String,
  pub artist: String,
  pub image_url: Option<String>,
  pub release_date: String,
  pub tracks: Vec<SpotifyTrack>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SpotifyCache {
  pub profile: Option<SpotifyProfile>,
  pub playlists: Vec<SpotifyPlaylist>,
  pub saved_tracks: Vec<SpotifyTrack>,
  pub albums: Vec<SpotifyAlbum>,
  pub recent: Vec<SpotifyTrack>,
  pub synced_at: u64,
  #[serde(default)]
  pub imported_tracks: Vec<SpotifyTrack>,
  #[serde(default)]
  pub imported_albums: Vec<SpotifyAlbum>,
  #[serde(default)]
  pub imported_playlists: Vec<SpotifyPlaylist>,
  #[serde(default)]
  pub local_import: Option<super::spotify_local::LocalImportInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Tokens {
  client_id: String,
  access_token: String,
  refresh_token: String,
  expires_at: i64,
  #[serde(default)]
  scope: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PendingAuth {
  state: String,
  verifier: String,
  redirect_uri: String,
  client_id: String,
}

pub struct SpotifyState {
  pub tokens: Option<Tokens>,
  pub cache: SpotifyCache,
  pub busy: bool,
  pub message: Option<String>,
  pub error: Option<String>,
  pub search_query: String,
  pub search_results: Vec<SpotifyTrack>,
  pub importing: bool,
  pub import_progress: String,
  /// Incrémenté à chaque étape de l'import pour réveiller l'interface.
  pub import_revision: u64,
  public_token: Option<(String, i64)>,
  pending: Option<PendingAuth>,
}

pub static LOGIN_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

impl SpotifyState {
  pub fn load(paths: &Paths, _prefs: &Prefs) -> Self {
    Self {
      tokens: read_json::<Tokens>(&paths.spotify_tokens),
      cache: read_json::<SpotifyCache>(&paths.spotify_cache.join("library.json"))
        .unwrap_or_default(),
      busy: false,
      message: None,
      error: None,
      search_query: String::new(),
      search_results: Vec::new(),
      importing: false,
      import_progress: String::new(),
      import_revision: 0,
      public_token: None,
      pending: None,
    }
  }

  pub fn connected(&self) -> bool {
    self.tokens.is_some()
  }

  pub fn profile(&self) -> Option<&SpotifyProfile> {
    if self.tokens.is_some() {
      self.cache.profile.as_ref()
    } else {
      None
    }
  }
}

fn client_id(prefs: &Prefs) -> String {
  let id = prefs.spotify_client_id.trim();
  if !id.is_empty() {
    return id.to_string();
  }
  std::env::var("LINER_SPOTIFY_CLIENT_ID")
    .unwrap_or_default()
    .trim()
    .to_string()
}

fn client_secret(prefs: &Prefs) -> String {
  let secret = prefs.spotify_client_secret.trim();
  if !secret.is_empty() {
    return secret.to_string();
  }
  std::env::var("LINER_SPOTIFY_CLIENT_SECRET")
    .unwrap_or_default()
    .trim()
    .to_string()
}

fn redirect_uri(port: u16) -> String {
  format!("http://127.0.0.1:{port}{REDIRECT_PATH}")
}

fn http() -> Result<reqwest::blocking::Client, String> {
  reqwest::blocking::Client::builder()
    .user_agent(format!("Liner/{} (desktop)", super::VERSION))
    .connect_timeout(Duration::from_secs(6))
    .timeout(Duration::from_secs(15))
    .build()
    .map_err(|e| e.to_string())
}

fn base64url(data: &[u8]) -> String {
  base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

fn pkce_pair() -> (String, String) {
  use sha2::{Digest, Sha256};
  let verifier: String = rand::thread_rng()
    .sample_iter(&rand::distributions::Alphanumeric)
    .take(64)
    .map(char::from)
    .collect();
  let challenge = base64url(&Sha256::digest(verifier.as_bytes()));
  (verifier, challenge)
}

fn random_state() -> String {
  let bytes: [u8; 16] = rand::random();
  base64url(&bytes)
}

pub fn open_in_browser(url: &str) {
  #[cfg(target_os = "windows")]
  {
    let _ = std::process::Command::new("cmd")
      .args(["/C", "start", "", url])
      .spawn();
  }
  #[cfg(target_os = "macos")]
  {
    let _ = std::process::Command::new("open").arg(url).spawn();
  }
  #[cfg(all(unix, not(target_os = "macos")))]
  {
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
  }
}

// ---------------------------------------------------------------------------
// API publique appelée par l'interface
// ---------------------------------------------------------------------------

impl Liner {
  pub fn spotify_login(&self) {
    let prefs = self.prefs();
    let client = client_id(&prefs);
    if client.is_empty() {
      self.set_spotify_error(
        "Renseignez votre Client ID Spotify (et ajoutez http://127.0.0.1:8888/callback dans votre application Spotify).",
      );
      return;
    }
    if LOGIN_IN_PROGRESS.swap(true, Ordering::SeqCst) {
      return;
    }
    {
      let mut state = self.spotify.lock().unwrap_or_else(|e| e.into_inner());
      state.busy = true;
      state.error = None;
      state.message = Some("Ouverture du navigateur pour l'autorisation Spotify…".into());
    }
    let port = prefs.spotify_redirect_port;
    thread::Builder::new()
      .name("liner-spotify-auth".into())
      .spawn(move || {
        let result = run_login_flow(&client, port);
        LOGIN_IN_PROGRESS.store(false, Ordering::SeqCst);
        match result {
          Ok((tokens, message)) => {
            let rt = runtime();
            {
              let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
              state.tokens = Some(tokens);
              state.busy = false;
              state.message = Some(message);
              state.error = None;
            }
            rt.persist_spotify_tokens();
            rt.spotify_sync();
          }
          Err(error) => {
            let rt = runtime();
            let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
            state.busy = false;
            state.error = Some(error);
            state.message = None;
          }
        }
      })
      .ok();
  }

  pub fn spotify_cancel_login(&self) {
    LOGIN_IN_PROGRESS.store(false, Ordering::SeqCst);
    let mut state = self.spotify.lock().unwrap_or_else(|e| e.into_inner());
    state.busy = false;
    state.pending = None;
    state.message = Some("Connexion Spotify annulée.".into());
  }

  pub fn spotify_logout(&self) {
    let mut state = self.spotify.lock().unwrap_or_else(|e| e.into_inner());
    state.tokens = None;
    state.cache = SpotifyCache::default();
    state.public_token = None;
    state.error = None;
    state.message = Some("Déconnecté de Spotify. Le cache hors-ligne a été vidé.".into());
    state.search_results.clear();
    drop(state);
    let _ = fs::remove_file(&self.paths.spotify_tokens);
    let _ = fs::remove_file(self.paths.spotify_cache.join("library.json"));
  }

  fn set_spotify_error(&self, message: &str) {
    let mut state = self.spotify.lock().unwrap_or_else(|e| e.into_inner());
    state.error = Some(message.to_string());
  }

  fn persist_spotify_tokens(&self) {
    let state = self.spotify.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tokens) = &state.tokens {
      let _ = write_json(&self.paths.spotify_tokens, tokens);
    }
  }

  /// Synchronise profil, titres enregistrés, playlists, albums et écoutes récentes.
  pub fn spotify_sync(&self) {
    if self
      .spotify
      .lock()
      .map(|s| s.tokens.is_none())
      .unwrap_or(true)
    {
      return;
    }
    if self.spotify.lock().map(|s| s.busy).unwrap_or(false) {
      return;
    }
    self.spotify.lock().unwrap().busy = true;
    let rt = runtime();
    let _ = thread::Builder::new()
      .name("liner-spotify-sync".into())
      .spawn(move || {
        let result = sync_library(rt);
        let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
        state.busy = false;
        match result {
          Ok(summary) => {
            state.message = Some(summary);
            state.error = None;
          }
          Err(error) => state.error = Some(error),
        }
      });
  }

  /// Recherche : bibliothèque si connecté, sinon catalogue public (client credentials).
  pub fn spotify_search(&self, query: String, force_public: bool) {
    let query = query.trim().to_string();
    if query.is_empty() {
      return;
    }
    let prefs = self.prefs();
    let connected = self
      .spotify
      .lock()
      .map(|s| s.tokens.is_some())
      .unwrap_or(false)
      && !force_public;
    self.spotify.lock().unwrap().search_query = query.clone();
    if self.spotify.lock().map(|s| s.busy).unwrap_or(false) {
      return;
    }
    self.spotify.lock().unwrap().busy = true;
    let rt = runtime();
    let _ = thread::Builder::new()
      .name("liner-spotify-search".into())
      .spawn(move || {
        let result = if connected {
          search_with_library(rt, &query)
        } else {
          search_public(rt, &prefs, &query)
        };
        let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
        state.busy = false;
        match result {
          Ok(results) => {
            state.search_results = results;
            state.error = None;
          }
          Err(error) => {
            state.search_results.clear();
            state.error = Some(error);
          }
        }
      });
  }

  /// Lit un morceau Spotify via son extrait (30 s) téléchargé et mis en cache.
  pub fn spotify_play(&self, track: &SpotifyTrack) -> Result<(), String> {
    let playable = crate::features::liner::spotify::playable_for(self, track)?;
    self.player.play_track(playable);
    Ok(())
  }
}

fn run_login_flow(client_id: &str, port: u16) -> Result<(Tokens, String), String> {
  let redirect = redirect_uri(port);
  let listener = TcpListener::bind(("127.0.0.1", port))
    .map_err(|e| format!("Impossible d'écouter sur 127.0.0.1:{port} ({e}). Choisissez un autre port dans les réglages Spotify."))?;
  listener.set_nonblocking(true).map_err(|e| e.to_string())?;
  let (verifier, challenge) = pkce_pair();
  let state_value = random_state();
  let url = format!(
    "{AUTHORIZE_URL}?client_id={}&response_type=code&redirect_uri={}&code_challenge_method=S256&code_challenge={}&state={}&scope={}",
    urlencode(client_id),
    urlencode(&redirect),
    challenge,
    state_value,
    urlencode(SCOPES),
  );
  open_in_browser(&url);
  let deadline = std::time::Instant::now() + Duration::from_secs(240);
  let (code, received_state) = loop {
    if !LOGIN_IN_PROGRESS.load(Ordering::SeqCst) {
      return Err("Connexion annulée.".into());
    }
    if std::time::Instant::now() > deadline {
      return Err("Délai dépassé : relancez la connexion Spotify.".into());
    }
    match listener.accept() {
      Ok((mut stream, _)) => {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut request_line = String::new();
        let _ = reader.read_line(&mut request_line);
        let target = request_line
          .split_whitespace()
          .nth(1)
          .unwrap_or("/")
          .to_string();
        let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
        let params = parse_query(query);
        let code = params.get("code").cloned();
        let state = params.get("state").cloned();
        let error = params.get("error").cloned();
        let body = if error.is_some() {
          "<h1>Liner — autorisation refusée</h1><p>Vous pouvez fermer cet onglet.</p>"
        } else if code.is_some() {
          "<!doctype html><meta charset=utf-8><title>Liner × Spotify</title><body style=\"font-family:system-ui;background:#0b0b0d;color:#f5f5f7;display:grid;place-items:center;height:100vh;margin:0\"><div style=\"text-align:center\"><h1 style=\"font-weight:600\">Liner est connecté à Spotify</h1><p style=\"opacity:.65\">Vous pouvez fermer cet onglet et revenir à Liner.</p></div></body>"
        } else {
          "<h1>Liner</h1><p>En attente du retour de Spotify…</p>"
        };
        let response = format!(
          "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
          body.len(),
          body
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
        if let Some(error) = error {
          return Err(format!("Spotify a refusé l'autorisation ({error})."));
        }
        if let (Some(code), Some(state)) = (code, state) {
          if state != state_value {
            return Err("Réponse OAuth invalide (état différent).".into());
          }
          break (code, state);
        }
      }
      Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
        thread::sleep(Duration::from_millis(120));
      }
      Err(error) => return Err(format!("Écoute du retour OAuth : {error}")),
    }
  };
  let _ = received_state;
  let http = http()?;
  let response = http
    .post(TOKEN_URL)
    .form(&[
      ("grant_type", "authorization_code"),
      ("code", code.as_str()),
      ("redirect_uri", redirect.as_str()),
      ("client_id", client_id),
      ("code_verifier", verifier.as_str()),
    ])
    .send()
    .map_err(|e| format!("Échange du jeton : {e}"))?;
  let status = response.status();
  let value: Value = response.json().map_err(|e| e.to_string())?;
  if !status.is_success() {
    return Err(format!(
      "Spotify a refusé l'échange du jeton ({}): {}",
      status.as_u16(),
      value
        .get("error_description")
        .or_else(|| value.get("error"))
        .and_then(|v| v.as_str())
        .unwrap_or("erreur inconnue")
    ));
  }
  let tokens = tokens_from_value(client_id, value)?;
  Ok((
    tokens,
    "Connecté à Spotify. Synchronisation de la bibliothèque…".into(),
  ))
}

fn tokens_from_value(client_id: &str, value: Value) -> Result<Tokens, String> {
  let access_token = value
    .get("access_token")
    .and_then(|v| v.as_str())
    .ok_or("jeton d'accès manquant")?
    .to_string();
  let expires_in = value
    .get("expires_in")
    .and_then(|v| v.as_i64())
    .unwrap_or(3600);
  Ok(Tokens {
    client_id: client_id.to_string(),
    access_token,
    refresh_token: value
      .get("refresh_token")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .to_string(),
    expires_at: now_secs() + expires_in - 30,
    scope: value
      .get("scope")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .to_string(),
  })
}

fn urlencode(input: &str) -> String {
  url::form_urlencoded::byte_serialize(input.as_bytes()).collect()
}

fn parse_query(query: &str) -> std::collections::HashMap<String, String> {
  url::form_urlencoded::parse(query.as_bytes())
    .into_owned()
    .collect()
}

/// Retourne un jeton d'accès valide (rafraîchit si besoin) et le met à jour dans l'état.
fn valid_access_token(rt: &Liner) -> Result<String, String> {
  let tokens = rt
    .spotify
    .lock()
    .unwrap_or_else(|e| e.into_inner())
    .tokens
    .clone()
    .ok_or("Non connecté à Spotify.")?;
  if now_secs() < tokens.expires_at {
    return Ok(tokens.access_token);
  }
  if tokens.refresh_token.is_empty() {
    return Err("Session Spotify expirée : reconnectez-vous.".into());
  }
  let http = http()?;
  let response = http
    .post(TOKEN_URL)
    .form(&[
      ("grant_type", "refresh_token"),
      ("refresh_token", tokens.refresh_token.as_str()),
      ("client_id", tokens.client_id.as_str()),
    ])
    .send()
    .map_err(|e| format!("Rafraîchissement du jeton : {e}"))?;
  let status = response.status();
  let value: Value = response.json().map_err(|e| e.to_string())?;
  if !status.is_success() {
    return Err("Session Spotify expirée : reconnectez-vous.".into());
  }
  let mut next = tokens.clone();
  next.access_token = value
    .get("access_token")
    .and_then(|v| v.as_str())
    .ok_or("jeton manquant")?
    .to_string();
  next.expires_at = now_secs()
    + value
      .get("expires_in")
      .and_then(|v| v.as_i64())
      .unwrap_or(3600)
    - 30;
  if let Some(refresh) = value.get("refresh_token").and_then(|v| v.as_str()) {
    next.refresh_token = refresh.to_string();
  }
  let access = next.access_token.clone();
  {
    let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
    state.tokens = Some(next.clone());
  }
  rt.persist_spotify_tokens();
  Ok(access)
}

fn api_get(http: &reqwest::blocking::Client, token: &str, url: &str) -> Result<Value, String> {
  let response = http
    .get(url)
    .bearer_auth(token)
    .send()
    .map_err(|e| format!("Réseau : {e}"))?;
  let status = response.status();
  if status.as_u16() == 401 {
    return Err("Session Spotify expirée : reconnectez-vous.".into());
  }
  if status.as_u16() == 429 {
    return Err("Limite de requêtes Spotify atteinte : réessayez dans quelques minutes.".into());
  }
  if !status.is_success() {
    return Err(format!("Spotify a répondu HTTP {}", status.as_u16()));
  }
  response
    .json()
    .map_err(|e| format!("Réponse Spotify illisible : {e}"))
}

fn sync_library(rt: &Liner) -> Result<String, String> {
  let http = http()?;
  let token = valid_access_token(rt)?;
  let mut cache = SpotifyCache {
    synced_at: now_secs() as u64,
    ..SpotifyCache::default()
  };
  // Profil
  let profile: Value = api_get(&http, &token, &format!("{API}/me"))?;
  cache.profile = Some(SpotifyProfile {
    id: string_field(&profile, "id"),
    display_name: string_field(&profile, "display_name"),
    email: string_field(&profile, "email"),
    product: string_field(&profile, "product"),
    image_url: profile
      .get("images")
      .and_then(|i| i.get(0))
      .and_then(|i| i.get("url"))
      .and_then(|u| u.as_str())
      .map(str::to_string),
  });
  // Titres enregistrés
  let saved: Value = api_get(&http, &token, &format!("{API}/me/tracks?limit=50&offset=0"))?;
  cache.saved_tracks = saved
    .get("items")
    .and_then(|i| i.as_array())
    .map(|items| {
      items
        .iter()
        .filter_map(|item| track_from_value(item.get("track").unwrap_or(item), Some(item)))
        .collect()
    })
    .unwrap_or_default();
  // Playlists
  let playlists: Value = api_get(
    &http,
    &token,
    &format!("{API}/me/playlists?limit=50&offset=0"),
  )?;
  let mut playlist_entries = Vec::new();
  for item in playlists
    .get("items")
    .and_then(|i| i.as_array())
    .cloned()
    .unwrap_or_default()
  {
    if item.is_null() {
      continue;
    }
    playlist_entries.push(SpotifyPlaylist {
      id: string_field(&item, "id"),
      name: string_field(&item, "name"),
      description: string_field(&item, "description"),
      owner: item
        .get("owner")
        .and_then(|o| o.get("display_name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string(),
      image_url: first_image(&item),
      track_count: item
        .get("tracks")
        .and_then(|t| t.get("total"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize,
      tracks: Vec::new(),
    });
  }
  for playlist in &mut playlist_entries {
    if playlist.id.is_empty() {
      continue;
    }
    let url = format!("{API}/playlists/{}/tracks?limit=100&offset=0", playlist.id);
    if let Ok(value) = api_get(&http, &token, &url) {
      playlist.tracks = value
        .get("items")
        .and_then(|i| i.as_array())
        .map(|items| {
          items
            .iter()
            .filter_map(|item| track_from_value(item.get("track").unwrap_or(item), Some(item)))
            .collect()
        })
        .unwrap_or_default();
    }
  }
  cache.playlists = playlist_entries;
  // Albums enregistrés
  let albums: Value = api_get(&http, &token, &format!("{API}/me/albums?limit=50&offset=0"))?;
  let mut album_entries = Vec::new();
  for item in albums
    .get("items")
    .and_then(|i| i.as_array())
    .cloned()
    .unwrap_or_default()
  {
    let album = item.get("album").cloned().unwrap_or(Value::Null);
    let id = string_field(&album, "id");
    if id.is_empty() {
      continue;
    }
    let mut tracks = Vec::new();
    if let Ok(detail) = api_get(&http, &token, &format!("{API}/albums/{id}/tracks?limit=50")) {
      for track in detail
        .get("items")
        .and_then(|i| i.as_array())
        .cloned()
        .unwrap_or_default()
      {
        let mut track = track;
        if let Some(obj) = track.as_object_mut() {
          // l'album n'est pas répété dans la liste des pistes
          obj
            .entry("album".to_string())
            .or_insert_with(|| album.clone());
        }
        if let Some(parsed) = track_from_value(&track, None) {
          tracks.push(parsed);
        }
      }
    }
    album_entries.push(SpotifyAlbum {
      id,
      name: string_field(&album, "name"),
      artist: album
        .get("artists")
        .and_then(|a| a.as_array())
        .map(|artists| join_artists(artists, ", "))
        .unwrap_or_default(),
      image_url: first_image(&album),
      release_date: string_field(&album, "release_date"),
      tracks,
    });
  }
  cache.albums = album_entries;
  // Écoutes récentes
  if let Ok(recent) = api_get(
    &http,
    &token,
    &format!("{API}/me/player/recently-played?limit=30"),
  ) {
    cache.recent = recent
      .get("items")
      .and_then(|i| i.as_array())
      .map(|items| {
        items
          .iter()
          .filter_map(|item| track_from_value(item.get("track").unwrap_or(item), Some(item)))
          .collect()
      })
      .unwrap_or_default();
  }
  let _ = fs::create_dir_all(&rt.paths.spotify_cache);
  write_json(&rt.paths.spotify_cache.join("library.json"), &cache)
    .map_err(|e| format!("Cache Spotify non enregistré : {e}"))?;
  let summary = format!(
    "{} titres enregistrés · {} playlists · {} albums synchronisés (cache hors-ligne)",
    cache.saved_tracks.len(),
    cache.playlists.len(),
    cache.albums.len()
  );
  let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
  state.cache = cache;
  Ok(summary)
}

fn string_field(value: &Value, key: &str) -> String {
  value
    .get(key)
    .and_then(|v| v.as_str())
    .unwrap_or("")
    .to_string()
}

fn first_image(value: &Value) -> Option<String> {
  value
    .get("images")
    .or_else(|| value.get("album").and_then(|a| a.get("images")))
    .and_then(|i| i.as_array())
    .and_then(|images| images.first())
    .and_then(|image| image.get("url"))
    .and_then(|u| u.as_str())
    .map(str::to_string)
}

fn join_artists(artists: &[Value], sep: &str) -> String {
  artists
    .iter()
    .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
    .collect::<Vec<_>>()
    .join(sep)
}

fn track_from_value(value: &Value, context: Option<&Value>) -> Option<SpotifyTrack> {
  let item = value;
  let id = string_field(item, "id");
  let title = string_field(item, "name");
  if title.is_empty() {
    return None;
  }
  let artist = item
    .get("artists")
    .and_then(|a| a.as_array())
    .map(|artists| join_artists(artists, ", "))
    .unwrap_or_else(|| "Artiste inconnu".into());
  let album_value = item.get("album");
  let album = album_value
    .map(|a| string_field(a, "name"))
    .unwrap_or_default();
  let image_url = first_image(item);
  Some(SpotifyTrack {
    id,
    uri: string_field(item, "uri"),
    title,
    artist,
    album,
    duration_ms: item
      .get("duration_ms")
      .and_then(|v| v.as_u64())
      .unwrap_or(0),
    preview_url: item
      .get("preview_url")
      .and_then(|v| v.as_str())
      .filter(|s| !s.is_empty())
      .map(str::to_string),
    image_url,
    explicit: item
      .get("explicit")
      .and_then(|v| v.as_bool())
      .unwrap_or(false),
    added_at: context
      .and_then(|c| c.get("added_at"))
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .to_string(),
  })
}

fn search_with_library(rt: &Liner, query: &str) -> Result<Vec<SpotifyTrack>, String> {
  let token = valid_access_token(rt)?;
  let http = http()?;
  let url = format!("{API}/search?q={}&type=track&limit=30", urlencode(query));
  let value = api_get(&http, &token, &url)?;
  Ok(
    value
      .get("tracks")
      .and_then(|t| t.get("items"))
      .and_then(|i| i.as_array())
      .map(|items| {
        items
          .iter()
          .filter_map(|t| track_from_value(t, None))
          .collect()
      })
      .unwrap_or_default(),
  )
}

fn public_token(rt: &Liner, prefs: &Prefs) -> Result<String, String> {
  {
    let state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((token, expires)) = &state.public_token
      && now_secs() < *expires
    {
      return Ok(token.clone());
    }
  }
  let id = client_id(prefs);
  let secret = client_secret(prefs);
  if id.is_empty() || secret.is_empty() {
    return Err(
      "Recherche publique : renseignez un Client ID et un Client Secret Spotify dans les réglages (ou connectez-vous avec PKCE).".into(),
    );
  }
  let http = http()?;
  let basic = base64::engine::general_purpose::STANDARD.encode(format!("{id}:{secret}"));
  let response = http
    .post(TOKEN_URL)
    .header("Authorization", format!("Basic {basic}"))
    .form(&[("grant_type", "client_credentials")])
    .send()
    .map_err(|e| format!("Jeton public : {e}"))?;
  let status = response.status();
  let value: Value = response.json().map_err(|e| e.to_string())?;
  if !status.is_success() {
    return Err(format!(
      "Spotify a refusé les identifiants publics (HTTP {}).",
      status.as_u16()
    ));
  }
  let token = value
    .get("access_token")
    .and_then(|v| v.as_str())
    .ok_or("jeton public manquant")?
    .to_string();
  let expires = now_secs()
    + value
      .get("expires_in")
      .and_then(|v| v.as_i64())
      .unwrap_or(3600)
    - 30;
  let mut state = rt.spotify.lock().unwrap_or_else(|e| e.into_inner());
  state.public_token = Some((token.clone(), expires));
  Ok(token)
}

fn search_public(rt: &Liner, prefs: &Prefs, query: &str) -> Result<Vec<SpotifyTrack>, String> {
  let token = public_token(rt, prefs)?;
  let http = http()?;
  let url = format!("{API}/search?q={}&type=track&limit=30", urlencode(query));
  let value = api_get(&http, &token, &url)?;
  Ok(
    value
      .get("tracks")
      .and_then(|t| t.get("items"))
      .and_then(|i| i.as_array())
      .map(|items| {
        items
          .iter()
          .filter_map(|t| track_from_value(t, None))
          .collect()
      })
      .unwrap_or_default(),
  )
}

/// Convertit un morceau Spotify en entrée de file Liner (extrait 30 s).
pub fn playable_for(rt: &Liner, track: &SpotifyTrack) -> Result<Playable, String> {
  let url = track
    .preview_url
    .clone()
    .filter(|u| !u.is_empty())
    .ok_or("Aperçu indisponible pour ce titre.")?;
  let id = format!(
    "sp-{}",
    if track.id.is_empty() {
      super::library::hash_id(&track.title)
    } else {
      track.id.clone()
    }
  );
  let cache_name = format!(
    "{}.{}",
    super::library::hash_id(&id),
    url
      .split('?')
      .next()
      .and_then(|u| u.rsplit('.').next())
      .filter(|ext| ext.len() <= 4)
      .unwrap_or("mp3")
  );
  let cached_path = rt.paths.cache.join("streams").join(cache_name);
  let existing = {
    let library = super::read(&rt.library);
    library.track(&id).cloned()
  };
  let (entry, needs_upsert) = match existing {
    Some(mut track) => {
      let changed = track.url.as_deref() != Some(url.as_str());
      track.url = Some(url);
      (track, changed)
    }
    None => (
      super::library::Track {
        id,
        path: cached_path.to_string_lossy().into_owned(),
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
        cover: None,
        remote: true,
        source: "spotify".into(),
        url: Some(url),
        added_at: now_secs() as u64,
      },
      true,
    ),
  };
  if needs_upsert {
    let mut library = super::write(&rt.library);
    library.upsert_track(entry.clone());
    library.save(&rt.paths);
  }
  Ok(Playable::from_track(&entry, &rt.paths.cache))
}

/// Chemin du cache d'un extrait Spotify (utile aux tests et à l'UI).
pub fn cached_preview_path(rt: &Liner, track: &SpotifyTrack) -> Option<PathBuf> {
  let url = track.preview_url.as_ref()?;
  let id = format!("sp-{}", track.id);
  let cache_name = format!(
    "{}.{}",
    super::library::hash_id(&id),
    url
      .split('?')
      .next()
      .and_then(|u| u.rsplit('.').next())
      .filter(|ext| ext.len() <= 4)
      .unwrap_or("mp3")
  );
  Some(rt.paths.cache.join("streams").join(cache_name))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parses_track_and_playlist_payloads() {
    let value: Value = serde_json::from_str(
      r#"{
        "added_at": "2026-01-01T00:00:00Z",
        "track": {
          "id": "abc", "uri": "spotify:track:abc", "name": "Titre",
          "duration_ms": 123000, "preview_url": "https://p.scdn.co/mp3/abc.mp3", "explicit": true,
          "artists": [{"name": "A"}, {"name": "B"}],
          "album": {"name": "Album", "images": [{"url": "https://img/cover.jpg"}]}
        }
      }"#,
    )
    .unwrap();
    let track = track_from_value(value.get("track").unwrap(), Some(&value)).unwrap();
    assert_eq!(track.title, "Titre");
    assert_eq!(track.artist, "A, B");
    assert_eq!(track.album, "Album");
    assert_eq!(track.added_at, "2026-01-01T00:00:00Z");
    assert!(track.has_preview());
    assert_eq!(track.display_duration(), "2:03");
  }

  #[test]
  fn pkce_challenge_is_url_safe_and_deterministic() {
    use sha2::{Digest, Sha256};
    let (verifier, challenge) = pkce_pair();
    assert_eq!(verifier.len(), 64);
    assert_eq!(challenge, base64url(&Sha256::digest(verifier.as_bytes())));
    assert!(!challenge.contains('='));
    assert!(!challenge.contains('+'));
  }

  #[test]
  fn redirect_and_env_resolution() {
    assert_eq!(redirect_uri(8888), "http://127.0.0.1:8888/callback");
    let prefs = Prefs {
      spotify_client_id: "  id123  ".into(),
      ..Prefs::default()
    };
    assert_eq!(client_id(&prefs), "id123");
  }
}
