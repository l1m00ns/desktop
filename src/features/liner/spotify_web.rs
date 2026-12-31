//! Session du client Spotify desktop installé sur le PC : lecture de `dbrts`
//! (refresh token + clé DPoP), obtention d'un jeton d'accès via DPoP ES256,
//! puis lecture de la bibliothèque du compte par Pathfinder (GraphQL persisté) :
//! titres likés, albums enregistrés et playlists, avec métadonnées et pochettes.

use std::{
  collections::HashSet,
  env, fs,
  path::PathBuf,
  time::{SystemTime, UNIX_EPOCH},
};

use base64::{
  Engine as _,
  engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use ring::{
  rand::{SecureRandom, SystemRandom},
  signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use serde_json::{Value, json};

const DESKTOP_CLIENT_ID: &str = "65b708073fc0480ea92a077233ca87bd";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const PATHFINDER_URL: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
const SPOTIFY_UA: &str = "Spotify/1.3.14.3042";
const SPOTIFY_APP_VERSION: &str = "1.3.14.3042";
const Q_LIBRARY_TRACKS: &str = "087278b20b743578a6262c2b0b4bcd20d879c503cc359a2285baf083ef944240";
const Q_LIBRARY_V3: &str = "83c39c86ce0bd2f045ba068154ef1bf7a75483951fa1c7f1bf28a77b9540f38c";
const Q_PLAYLIST: &str = "9d10e82a075b6d371a5a8161fc8b1b802ca55971d52bb79d127a0251a432c57e";
const Q_ALBUM: &str = "0b6ce3511e1b02e4a40fa95440f992acbe85080eb308af9194322d708fc1914f";
const MAX_WEB_ALBUMS: usize = 80;
const MAX_WEB_PLAYLISTS: usize = 40;
const MAX_WEB_PAGES: usize = 24;

#[derive(Clone, Debug, Default)]
pub struct WebTrack {
  pub id: String,
  pub title: String,
  pub artist: String,
  pub album: String,
  pub duration_ms: u64,
  pub image_url: Option<String>,
  pub explicit: bool,
  pub added_at: String,
}

#[derive(Clone, Debug, Default)]
pub struct WebAlbum {
  pub id: String,
  pub name: String,
  pub artist: String,
  pub image_url: Option<String>,
  pub release_date: String,
  pub tracks: Vec<WebTrack>,
}

#[derive(Clone, Debug, Default)]
pub struct WebPlaylist {
  pub id: String,
  pub name: String,
  pub description: String,
  pub owner: String,
  pub image_url: Option<String>,
  pub tracks: Vec<WebTrack>,
}

#[derive(Clone, Debug, Default)]
pub struct WebLibrary {
  pub username: String,
  pub liked: Vec<WebTrack>,
  pub liked_count: usize,
  pub playlists: Vec<WebPlaylist>,
  pub albums: Vec<WebAlbum>,
  pub artists: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dbrts {
  pub refresh_token: String,
  pub pem_private_key: String,
  pub nonce: String,
  pub username: String,
}

// ---------------------------------------------------------------------------
// dbrts : protobuf { 1: { 1: { 1: refresh }, 2: { 1: { 1: pem }, 2: nonce }, 3: username } }
// ---------------------------------------------------------------------------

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

fn each_field<'a>(data: &'a [u8], mut visit: impl FnMut(u32, &'a [u8])) -> Option<()> {
  let mut pos = 0;
  while pos < data.len() {
    let key = read_varint(data, &mut pos)?;
    match key & 7 {
      0 => {
        read_varint(data, &mut pos)?;
      }
      1 => pos += 8,
      2 => {
        let len = read_varint(data, &mut pos)? as usize;
        let end = pos.checked_add(len)?;
        if end > data.len() {
          return None;
        }
        visit((key >> 3) as u32, &data[pos..end]);
        pos = end;
      }
      5 => pos += 4,
      _ => return None,
    }
    if pos > data.len() {
      return None;
    }
  }
  Some(())
}

fn payload<'a>(data: &'a [u8], field: u32) -> Option<&'a [u8]> {
  let mut found = None;
  each_field(data, |f, p| {
    if f == field && found.is_none() {
      found = Some(p);
    }
  })?;
  found
}

fn text_payload(data: &[u8], field: u32) -> String {
  payload(data, field)
    .and_then(|p| std::str::from_utf8(p).ok())
    .unwrap_or("")
    .to_string()
}

/// Décode le fichier `dbrts` du client Spotify installé.
pub fn parse_dbrts(bytes: &[u8]) -> Option<Dbrts> {
  let item = payload(bytes, 1)?;
  let token = payload(item, 1)?;
  let dpop = payload(item, 2)?;
  let key_wrap = payload(dpop, 1)?;
  let refresh_token = text_payload(token, 1);
  let pem_private_key = text_payload(key_wrap, 1);
  let nonce = text_payload(dpop, 2);
  let username = text_payload(item, 3);
  if refresh_token.is_empty() || pem_private_key.is_empty() {
    return None;
  }
  Some(Dbrts {
    refresh_token,
    pem_private_key,
    nonce,
    username,
  })
}

/// Emplacements connus du fichier d'identifiants Spotify local.
pub fn discover_dbrts() -> Option<PathBuf> {
  let mut candidates = Vec::new();
  if let Some(local) = env::var_os("LOCALAPPDATA") {
    candidates.push(PathBuf::from(local).join("Spotify").join("dbrts"));
  }
  if let Some(roaming) = env::var_os("APPDATA") {
    candidates.push(PathBuf::from(roaming).join("Spotify").join("dbrts"));
  }
  if let Some(dirs) = directories::BaseDirs::new() {
    candidates.push(dirs.data_local_dir().join("Spotify").join("dbrts"));
  }
  candidates.into_iter().find(|p| p.is_file())
}

pub fn load_dbrts() -> Option<Dbrts> {
  let path = discover_dbrts()?;
  let bytes = fs::read(path).ok()?;
  parse_dbrts(&bytes)
}

// ---------------------------------------------------------------------------
// Jeton d'accès DPoP (ES256, P-256)
// ---------------------------------------------------------------------------

fn unix_secs() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_secs())
    .unwrap_or(0)
}

fn hex(bytes: &[u8]) -> String {
  const DIGITS: &[u8; 16] = b"0123456789abcdef";
  let mut out = String::with_capacity(bytes.len() * 2);
  for byte in bytes {
    out.push(DIGITS[(byte >> 4) as usize] as char);
    out.push(DIGITS[(byte & 15) as usize] as char);
  }
  out
}

fn b64_json(value: &Value) -> Option<String> {
  serde_json::to_vec(value)
    .ok()
    .map(|bytes| URL_SAFE_NO_PAD.encode(bytes))
}

fn dpop_proof(key: &EcdsaKeyPair, rng: &SystemRandom, nonce: &str) -> Option<String> {
  let public = key.public_key().as_ref();
  if public.len() != 65 || public[0] != 0x04 {
    return None;
  }
  let header = json!({
      "typ": "dpop+jwt",
      "alg": "ES256",
      "jwk": {
          "kty": "EC",
          "crv": "P-256",
          "x": URL_SAFE_NO_PAD.encode(&public[1..33]),
          "y": URL_SAFE_NO_PAD.encode(&public[33..65]),
      }
  });
  let mut jti = [0u8; 16];
  rng.fill(&mut jti).ok()?;
  let mut claims = json!({
      "jti": hex(&jti),
      "htm": "POST",
      "htu": TOKEN_URL,
      "iat": unix_secs(),
  });
  if !nonce.is_empty() {
    claims["nonce"] = Value::String(nonce.to_string());
  }
  let input = format!("{}.{}", b64_json(&header)?, b64_json(&claims)?);
  let signature = key.sign(rng, input.as_bytes()).ok()?;
  Some(format!(
    "{input}.{}",
    URL_SAFE_NO_PAD.encode(signature.as_ref())
  ))
}

fn form_encode(value: &str) -> String {
  let mut out = String::with_capacity(value.len());
  for byte in value.bytes() {
    if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
      out.push(byte as char);
    } else {
      out.push_str(&format!("%{byte:02X}"));
    }
  }
  out
}

fn decode_pem_or_der(input: &str) -> Result<Vec<u8>, String> {
  if !input.contains("-----BEGIN") {
    return Ok(input.as_bytes().to_vec());
  }
  let mut payload = String::new();
  for line in input.lines() {
    let line = line.trim();
    if line.starts_with("-----") {
      continue;
    }
    payload.push_str(line);
  }
  STANDARD
    .decode(payload.as_bytes())
    .map_err(|_| "Clé DPoP Spotify illisible.".to_string())
}

fn exchange_token(
  http: &reqwest::blocking::Client,
  dbrts: &Dbrts,
) -> Result<String, String> {
  let rng = SystemRandom::new();
  let pkcs8 = decode_pem_or_der(&dbrts.pem_private_key)?;
  let key = EcdsaKeyPair::from_pkcs8(
    &ECDSA_P256_SHA256_FIXED_SIGNING,
    &pkcs8,
    &rng,
  )
  .map_err(|_| "Clé DPoP Spotify illisible.".to_string())?;
  let body = format!(
    "grant_type=refresh_token&refresh_token={}&client_id={}",
    form_encode(&dbrts.refresh_token),
    form_encode(DESKTOP_CLIENT_ID)
  );
  let mut nonce = dbrts.nonce.clone();
  for attempt in 0..2 {
    let proof = dpop_proof(&key, &rng, &nonce).ok_or("Signature DPoP impossible.")?;
    let response = http
      .post(TOKEN_URL)
      .header("DPoP", proof)
      .header("Content-Type", "application/x-www-form-urlencoded")
      .header("User-Agent", SPOTIFY_UA)
      .body(body.clone())
      .send()
      .map_err(|e| format!("Connexion à Spotify impossible ({e})."))?;
    let status = response.status();
    let next_nonce = response
      .headers()
      .get("dpop-nonce")
      .and_then(|v| v.to_str().ok())
      .unwrap_or("")
      .to_string();
    let value: Value = response.json().unwrap_or(Value::Null);
    if status.is_success() {
      if let Some(token) = value
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
      {
        return Ok(token.to_string());
      }
      return Err("Jeton Spotify absent de la réponse.".into());
    }
    let error = value.get("error").and_then(Value::as_str).unwrap_or("");
    if attempt == 0 && error == "use_dpop_nonce" && !next_nonce.is_empty() {
      nonce = next_nonce;
      continue;
    }
    return Err(format!("Session Spotify locale refusée ({status})."));
  }
  Err("Session Spotify locale refusée.".into())
}

// ---------------------------------------------------------------------------
// Pathfinder (GraphQL persisté)
// ---------------------------------------------------------------------------

fn pathfinder(
  http: &reqwest::blocking::Client,
  token: &str,
  operation: &str,
  hash: &str,
  variables: Value,
) -> Result<Value, String> {
  let body = json!({
      "variables": variables,
      "operationName": operation,
      "extensions": { "persistedQuery": { "version": 1, "sha256Hash": hash } },
  });
  let response = http
    .post(PATHFINDER_URL)
    .header("Authorization", format!("Bearer {token}"))
    .header("App-Platform", "Win32")
    .header("Spotify-App-Version", SPOTIFY_APP_VERSION)
    .header("Accept-Language", "fr-FR,fr;q=0.9,en;q=0.7")
    .json(&body)
    .send()
    .map_err(|e| format!("Pathfinder {operation} : {e}"))?;
  if !response.status().is_success() {
    return Err(format!("Pathfinder {operation} : HTTP {}", response.status()));
  }
  let value: Value = response
    .json()
    .map_err(|e| format!("Pathfinder {operation} : {e}"))?;
  if let Some(errors) = value.get("errors").and_then(Value::as_array)
    && !errors.is_empty()
  {
    return Err(format!("Pathfinder {operation} : erreur GraphQL."));
  }
  Ok(value)
}

// ---------------------------------------------------------------------------
// Extraction des données
// ---------------------------------------------------------------------------

fn str_at<'a>(value: &'a Value, pointer: &str) -> &'a str {
  let path = if pointer.starts_with('/') {
    pointer.to_string()
  } else {
    format!("/{pointer}")
  };
  value.pointer(&path).and_then(Value::as_str).unwrap_or("")
}

fn clean(text: &str) -> String {
  text.replace('\u{a0}', " ").trim().to_string()
}

fn uri_id(uri: &str, kind: &str) -> Option<String> {
  let id = uri.strip_prefix(&format!("spotify:{kind}:"))?;
  (id.len() == 22 && id.chars().all(|c| c.is_ascii_alphanumeric())).then(|| id.to_string())
}

fn best_source(sources: &Value) -> Option<String> {
  sources
    .as_array()?
    .iter()
    .filter_map(|item| {
      let url = item.get("url").and_then(Value::as_str).filter(|u| u.starts_with("http"))?;
      let width = item.get("width").and_then(Value::as_u64).unwrap_or(0);
      Some((width, url.to_string()))
    })
    .max_by_key(|(width, _)| *width)
    .map(|(_, url)| url)
}

fn cover_of(value: &Value) -> Option<String> {
  best_source(value.get("sources")?)
}

fn playlist_image(images: &Value) -> Option<String> {
  images
    .get("items")?
    .as_array()?
    .iter()
    .find_map(|item| best_source(item.get("sources")?))
}

fn artists_of(data: &Value) -> String {
  data
    .pointer("/artists/items")
    .and_then(Value::as_array)
    .map(|items| {
      items
        .iter()
        .filter_map(|item| item.pointer("/profile/name").and_then(Value::as_str))
        .map(clean)
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
    })
    .unwrap_or_default()
}

fn track_of(
  data: &Value,
  uri_hint: &str,
  album_fallback: &str,
  image_fallback: Option<&str>,
  added_at: &str,
) -> Option<WebTrack> {
  if let Some(kind) = data.get("__typename").and_then(Value::as_str)
    && kind != "Track"
  {
    return None;
  }
  let uri = str_at(data, "uri");
  let uri = if uri.is_empty() { uri_hint } else { uri };
  let id = uri_id(uri, "track")?;
  let title = clean(str_at(data, "name"));
  if title.is_empty() {
    return None;
  }
  let album = clean(data.pointer("/albumOfTrack/name").and_then(Value::as_str).unwrap_or(""));
  let album = if album.is_empty() {
    album_fallback.to_string()
  } else {
    album
  };
  let image = data
    .pointer("/albumOfTrack/coverArt")
    .and_then(cover_of)
    .or_else(|| image_fallback.map(str::to_string));
  let explicit = str_at(data, "/contentRating/label") == "EXPLICIT";
  let duration_ms = data
    .pointer("/duration/totalMilliseconds")
    .or_else(|| data.pointer("/trackDuration/totalMilliseconds"))
    .and_then(Value::as_u64)
    .unwrap_or(0);
  Some(WebTrack {
    id,
    title,
    artist: artists_of(data),
    album,
    duration_ms,
    image_url: image,
    explicit,
    added_at: added_at.to_string(),
  })
}

#[derive(Clone, Debug, Default)]
struct PlaylistRef {
  id: String,
  name: String,
  description: String,
  owner: String,
  image_url: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct AlbumRef {
  id: String,
  name: String,
  artist: String,
  image_url: Option<String>,
  release_date: String,
}

#[derive(Clone, Debug, Default)]
struct LibraryRefs {
  liked_count: usize,
  playlists: Vec<PlaylistRef>,
  albums: Vec<AlbumRef>,
  artists: usize,
}

fn library_page_items(value: &Value) -> &[Value] {
  value
    .pointer("/data/me/libraryV3/items")
    .and_then(Value::as_array)
    .map(Vec::as_slice)
    .unwrap_or(&[])
}

fn library_total(value: &Value) -> usize {
  value
    .pointer("/data/me/libraryV3/totalCount")
    .and_then(Value::as_u64)
    .unwrap_or(0) as usize
}

fn parse_library_items(value: &Value, refs: &mut LibraryRefs) {
  for entry in library_page_items(value) {
    let Some(wrapper) = entry.get("item") else {
      continue;
    };
    let Some(data) = wrapper.get("data") else {
      continue;
    };
    let kind = str_at(data, "__typename");
    let uri = str_at(wrapper, "_uri");
    match kind {
      "PseudoPlaylist" => {
        if uri.contains("collection:tracks") {
          refs.liked_count = data.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
        }
      }
      "Playlist" => {
        let Some(id) = uri_id(uri, "playlist") else {
          continue;
        };
        let name = clean(str_at(data, "name"));
        if name.is_empty() {
          continue;
        }
        refs.playlists.push(PlaylistRef {
          id,
          name,
          description: clean(str_at(data, "description")),
          owner: clean(str_at(data, "/ownerV2/data/name")),
          image_url: data.get("images").and_then(playlist_image),
        });
      }
      "Album" => {
        let Some(id) = uri_id(uri, "album") else {
          continue;
        };
        let name = clean(str_at(data, "name"));
        if name.is_empty() {
          continue;
        }
        let date = str_at(data, "/date/isoString");
        refs.albums.push(AlbumRef {
          id,
          name,
          artist: artists_of(data),
          image_url: data.get("coverArt").and_then(cover_of),
          release_date: date.get(..10).unwrap_or(date).to_string(),
        });
      }
      "Artist" => refs.artists += 1,
      _ => {}
    }
  }
}

fn fetch_library_refs(
  http: &reqwest::blocking::Client,
  token: &str,
) -> Result<LibraryRefs, String> {
  let mut refs = LibraryRefs::default();
  let mut offset = 0usize;
  for _ in 0..MAX_WEB_PAGES {
    let value = pathfinder(
      http,
      token,
      "libraryV3",
      Q_LIBRARY_V3,
      json!({
          "filters": null,
          "order": null,
          "textFilter": null,
          "features": ["LIKED_SONGS", "YOUR_EPISODES_V2", "PRERELEASES", "PRERELEASES_V2", "EVENTS"],
          "limit": 100,
          "offset": offset,
          "flatten": false,
          "expandedFolders": null,
          "folderUri": null,
          "includeFoldersWhenFlattening": true,
      }),
    )?;
    let raw = library_page_items(&value).len();
    parse_library_items(&value, &mut refs);
    offset += raw;
    if raw == 0 || offset >= library_total(&value) {
      break;
    }
  }
  Ok(refs)
}

fn fetch_liked_tracks(
  http: &reqwest::blocking::Client,
  token: &str,
) -> Result<Vec<WebTrack>, String> {
  let mut tracks = Vec::new();
  let mut offset = 0usize;
  for _ in 0..MAX_WEB_PAGES {
    let value = pathfinder(
      http,
      token,
      "fetchLibraryTracks",
      Q_LIBRARY_TRACKS,
      json!({ "offset": offset, "limit": 500 }),
    )?;
    let items = value
      .pointer("/data/me/library/tracks/items")
      .and_then(Value::as_array)
      .map(Vec::as_slice)
      .unwrap_or(&[]);
    let total = value
      .pointer("/data/me/library/tracks/totalCount")
      .and_then(Value::as_u64)
      .unwrap_or(0) as usize;
    for entry in items {
      let Some(wrapper) = entry.get("track") else {
        continue;
      };
      let Some(data) = wrapper.get("data") else {
        continue;
      };
      let added = str_at(entry, "/addedAt/isoString");
      if let Some(track) = track_of(data, str_at(wrapper, "_uri"), "", None, added) {
        tracks.push(track);
      }
    }
    let raw = items.len();
    offset += raw;
    if raw == 0 || offset >= total {
      break;
    }
  }
  Ok(tracks)
}

fn fetch_album(
  http: &reqwest::blocking::Client,
  token: &str,
  album: &AlbumRef,
) -> Option<WebAlbum> {
  let uri = format!("spotify:album:{}", album.id);
  let mut tracks = Vec::new();
  let mut name = album.name.clone();
  let mut artist = album.artist.clone();
  let mut image = album.image_url.clone();
  let mut release_date = album.release_date.clone();
  let mut offset = 0usize;
  for _ in 0..MAX_WEB_PAGES {
    let value = pathfinder(
      http,
      token,
      "getAlbum",
      Q_ALBUM,
      json!({ "uri": uri, "locale": "", "offset": offset, "limit": 50 }),
    )
    .ok()?;
    let Some(union) = value.pointer("/data/albumUnion") else {
      break;
    };
    let page_name = clean(str_at(union, "name"));
    if !page_name.is_empty() {
      name = page_name;
    }
    let page_artist = artists_of(union);
    if !page_artist.is_empty() {
      artist = page_artist;
    }
    if let Some(cover) = union.get("coverArt").and_then(cover_of) {
      image = Some(cover);
    }
    let date = str_at(union, "/date/isoString");
    if !date.is_empty() {
      release_date = date.get(..10).unwrap_or(date).to_string();
    }
    let items = union
      .pointer("/tracksV2/items")
      .and_then(Value::as_array)
      .map(Vec::as_slice)
      .unwrap_or(&[]);
    for entry in items {
      let Some(data) = entry.get("track") else {
        continue;
      };
      if let Some(track) = track_of(data, "", &name, image.as_deref(), "") {
        tracks.push(track);
      }
    }
    let raw = items.len();
    let total = union
      .pointer("/tracksV2/totalCount")
      .and_then(Value::as_u64)
      .unwrap_or(0) as usize;
    offset += raw;
    if raw == 0 || offset >= total {
      break;
    }
  }
  if name.is_empty() {
    return None;
  }
  Some(WebAlbum {
    id: album.id.clone(),
    name,
    artist,
    image_url: image,
    release_date,
    tracks,
  })
}

fn fetch_playlist(
  http: &reqwest::blocking::Client,
  token: &str,
  playlist: &PlaylistRef,
) -> Option<WebPlaylist> {
  let uri = format!("spotify:playlist:{}", playlist.id);
  let mut tracks = Vec::new();
  let mut name = playlist.name.clone();
  let mut description = playlist.description.clone();
  let mut owner = playlist.owner.clone();
  let mut image = playlist.image_url.clone();
  let mut offset = 0usize;
  for _ in 0..MAX_WEB_PAGES {
    let value = pathfinder(
      http,
      token,
      "fetchPlaylist",
      Q_PLAYLIST,
      json!({
          "uri": uri,
          "offset": offset,
          "limit": 500,
          "enableWatchFeedEntrypoint": false,
          "includeEpisodeContentRatingsV2": false,
      }),
    )
    .ok()?;
    let Some(pl) = value.pointer("/data/playlistV2") else {
      break;
    };
    let page_name = clean(str_at(pl, "name"));
    if !page_name.is_empty() {
      name = page_name;
    }
    let page_desc = clean(str_at(pl, "description"));
    if !page_desc.is_empty() {
      description = page_desc;
    }
    let page_owner = clean(str_at(pl, "/ownerV2/data/name"));
    if !page_owner.is_empty() {
      owner = page_owner;
    }
    if let Some(img) = pl.get("images").and_then(playlist_image) {
      image = Some(img);
    }
    let items = pl
      .pointer("/content/items")
      .and_then(Value::as_array)
      .map(Vec::as_slice)
      .unwrap_or(&[]);
    for entry in items {
      let Some(wrapper) = entry.get("itemV2") else {
        continue;
      };
      let Some(data) = wrapper.get("data") else {
        continue;
      };
      let uri_hint = str_at(wrapper, "_uri");
      let added = str_at(entry, "/addedAt/isoString");
      if let Some(track) = track_of(data, uri_hint, "", image.as_deref(), added) {
        tracks.push(track);
      }
    }
    let raw = items.len();
    let total = pl
      .pointer("/content/totalCount")
      .and_then(Value::as_u64)
      .unwrap_or(0) as usize;
    offset += raw;
    if raw == 0 || offset >= total {
      break;
    }
  }
  if name.is_empty() {
    return None;
  }
  Some(WebPlaylist {
    id: playlist.id.clone(),
    name,
    description,
    owner,
    image_url: image,
    tracks,
  })
}

/// Charge toute la bibliothèque du compte Spotify lié au client desktop local.
/// `history_playlists` / `history_albums` complètent la bibliothèque du compte
/// avec ce qui a été écouté mais pas enregistré.
pub fn fetch_account_library(
  http: &reqwest::blocking::Client,
  history_playlists: &[String],
  history_albums: &[String],
  on_progress: &dyn Fn(String),
) -> Result<WebLibrary, String> {
  let dbrts = load_dbrts().ok_or("Aucun compte Spotify local (fichier dbrts introuvable).")?;
  on_progress("Connexion au compte Spotify du PC…".into());
  let token = exchange_token(http, &dbrts)?;
  on_progress("Lecture de la bibliothèque Spotify…".into());
  let refs = fetch_library_refs(http, &token)?;

  on_progress("Lecture des titres aimés…".into());
  let liked = fetch_liked_tracks(http, &token).unwrap_or_default();
  if liked.is_empty() && refs.playlists.is_empty() && refs.albums.is_empty() {
    return Err("Bibliothèque du compte Spotify inaccessible.".into());
  }

  let mut playlist_refs = refs.playlists.clone();
  let mut seen_playlists: HashSet<String> = playlist_refs.iter().map(|p| p.id.clone()).collect();
  for id in history_playlists {
    if seen_playlists.insert(id.clone()) {
      playlist_refs.push(PlaylistRef {
        id: id.clone(),
        ..Default::default()
      });
    }
  }
  playlist_refs.truncate(MAX_WEB_PLAYLISTS);

  let mut album_refs = refs.albums.clone();
  let mut seen_albums: HashSet<String> = album_refs.iter().map(|a| a.id.clone()).collect();
  for id in history_albums {
    if seen_albums.insert(id.clone()) {
      album_refs.push(AlbumRef {
        id: id.clone(),
        ..Default::default()
      });
    }
  }
  album_refs.truncate(MAX_WEB_ALBUMS);

  let mut albums = Vec::new();
  for (index, album_ref) in album_refs.iter().enumerate() {
    on_progress(format!("Albums Spotify {}/{}…", index + 1, album_refs.len()));
    if let Some(album) = fetch_album(http, &token, album_ref)
      && !album.name.is_empty()
    {
      albums.push(album);
    }
  }

  let mut playlists = Vec::new();
  for (index, playlist_ref) in playlist_refs.iter().enumerate() {
    on_progress(format!(
      "Playlists Spotify {}/{}…",
      index + 1,
      playlist_refs.len()
    ));
    if let Some(playlist) = fetch_playlist(http, &token, playlist_ref) {
      playlists.push(playlist);
    }
  }

  Ok(WebLibrary {
    username: dbrts.username,
    liked,
    liked_count: refs.liked_count,
    playlists,
    albums,
    artists: refs.artists,
  })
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

  #[test]
  fn parses_dbrts_blob() {
    let token = field_bytes(1, b"refresh-token-value");
    let key_wrap = field_bytes(1, b"-----BEGIN PRIVATE KEY-----\nkey\n-----END PRIVATE KEY-----");
    let mut dpop = field_bytes(1, &key_wrap);
    dpop.extend(field_bytes(2, b"nonce-123"));
    let mut item = field_bytes(1, &token);
    item.extend(field_bytes(2, &dpop));
    item.extend(field_bytes(3, b"someuser"));
    let blob = field_bytes(1, &item);
    let parsed = parse_dbrts(&blob).expect("dbrts");
    assert_eq!(parsed.refresh_token, "refresh-token-value");
    assert_eq!(parsed.username, "someuser");
    assert_eq!(parsed.nonce, "nonce-123");
    assert!(parsed.pem_private_key.contains("BEGIN PRIVATE KEY"));
    assert!(parse_dbrts(b"\x00\x01").is_none());
  }

  #[test]
  fn parses_library_track_response() {
    let data: Value = serde_json::from_str(
      r#"{"__typename":"Track","albumOfTrack":{"name":"VYZEE (Slowed)","coverArt":{"sources":[{"height":64,"url":"https://i.scdn.co/image/small","width":64},{"height":640,"url":"https://i.scdn.co/image/big","width":640}]}},"artists":{"items":[{"profile":{"name":"sweetiele"}},{"profile":{"name":"mikeeysmind"}}]},"contentRating":{"label":"EXPLICIT"},"duration":{"totalMilliseconds":245816},"name":"VYZEE - Slowed","uri":"spotify:track:5aq8VvZ3vnbhICd6uHCQE9"}"#,
    )
    .unwrap();
    let track = track_of(&data, "", "", None, "2026-12-30T08:54:28Z").expect("track");
    assert_eq!(track.id, "5aq8VvZ3vnbhICd6uHCQE9");
    assert_eq!(track.title, "VYZEE - Slowed");
    assert_eq!(track.artist, "sweetiele, mikeeysmind");
    assert_eq!(track.album, "VYZEE (Slowed)");
    assert_eq!(track.duration_ms, 245816);
    assert!(track.explicit);
    assert_eq!(track.image_url.as_deref(), Some("https://i.scdn.co/image/big"));
    assert_eq!(track.added_at, "2026-12-30T08:54:28Z");
  }

  #[test]
  fn parses_library_v3_refs() {
    let value: Value = serde_json::from_str(
      r#"{"data":{"me":{"libraryV3":{"totalCount":4,"items":[
        {"item":{"_uri":"spotify:collection:tracks","data":{"__typename":"PseudoPlaylist","name":"Liked","count":292}}},
        {"item":{"_uri":"spotify:album:1TP95xOGiWqdVOu4hGbuug","data":{"__typename":"Album","name":"Rebel","artists":{"items":[{"profile":{"name":"EsDeeKid"}}]},"coverArt":{"sources":[{"url":"https://img/rebel","width":300}]},"date":{"isoString":"2025-06-20T00:00:00Z"}}}},
        {"item":{"_uri":"spotify:playlist:5SYgI15H1UstOgEdcn9o61","data":{"__typename":"Playlist","name":"Ayo Chill","description":"d","images":{"items":[{"sources":[{"url":"https://img/pl","width":300}]}]},"ownerV2":{"data":{"name":"me"}}}}},
        {"item":{"_uri":"spotify:artist:abc","data":{"__typename":"Artist"}}}
      ]}}}}"#,
    )
    .unwrap();
    let mut refs = LibraryRefs::default();
    parse_library_items(&value, &mut refs);
    assert_eq!(refs.liked_count, 292);
    assert_eq!(refs.artists, 1);
    assert_eq!(refs.albums.len(), 1);
    assert_eq!(refs.albums[0].id, "1TP95xOGiWqdVOu4hGbuug");
    assert_eq!(refs.albums[0].artist, "EsDeeKid");
    assert_eq!(refs.albums[0].release_date, "2025-06-20");
    assert_eq!(refs.playlists.len(), 1);
    assert_eq!(refs.playlists[0].id, "5SYgI15H1UstOgEdcn9o61");
    assert_eq!(refs.playlists[0].image_url.as_deref(), Some("https://img/pl"));
  }

  #[test]
  fn parses_playlist_items_and_skips_episodes() {
    let data: Value = serde_json::from_str(
      r#"{"__typename":"Track","albumOfTrack":{"name":"Alb","coverArt":{"sources":[{"url":"https://img/a","width":300}]}},"artists":{"items":[{"profile":{"name":"Art"}}]},"duration":{"totalMilliseconds":1000},"name":"T","uri":"spotify:track:5SYgI15H1UstOgEdcn9p61"}"#,
    )
    .unwrap();
    let track = track_of(&data, "", "", None, "").expect("track");
    assert_eq!(track.album, "Alb");
    let episode: Value = serde_json::from_str(r#"{"__typename":"Episode","name":"Ep"}"#).unwrap();
    assert!(track_of(&episode, "", "", None, "").is_none());
    assert!(uri_id("spotify:track:bad", "track").is_none());
    assert_eq!(uri_id("spotify:track:5SYgI15H1UstOgEdcn9o61", "track").as_deref(), Some("5SYgI15H1UstOgEdcn9o61"));
  }
}
