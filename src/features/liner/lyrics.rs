//! Paroles : lecture LRC (ligne et mot à mot), paroles embarquées, cache local
//! et récupération facultative depuis LRCLIB. Tout est mis en cache pour le hors-ligne.

use std::{
  fs,
  path::{Path, PathBuf},
  time::Duration,
};

use lofty::{file::TaggedFileExt, probe::Probe, tag::ItemKey};
use serde::{Deserialize, Serialize};

use crate::shared::ui::lyrics::{Line, Part, Song};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct LyricsDoc {
  #[serde(default)]
  pub synced: bool,
  #[serde(default)]
  pub source: String,
  #[serde(default)]
  pub lines: Vec<LyricLine>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct LyricLine {
  pub time_ms: f64,
  pub text: String,
  #[serde(default)]
  pub words: Vec<(f64, String)>,
}

impl LyricsDoc {
  pub fn plain(text: &str) -> Self {
    let lines = text
      .lines()
      .map(|line| line.trim_end())
      .filter(|line| !line.trim().is_empty())
      .map(|line| LyricLine {
        time_ms: 0.,
        text: clean_line(line),
        words: Vec::new(),
      })
      .collect::<Vec<_>>();
    Self {
      synced: false,
      source: "texte".into(),
      lines,
    }
  }

  /// Construit un `Song` natif pour le moteur de rendu existant.
  pub fn to_song(&self, offset_ms: f64) -> Song {
    let lines = self.render_lines(true);
    if !self.synced {
      return Song::new(
        lines
          .into_iter()
          .map(|(_, text, _)| Line::new(0., 0., &text))
          .collect(),
      );
    }
    let stamps: Vec<f64> = lines.iter().map(|(t, _, _)| *t).collect();
    let song_lines = lines
      .into_iter()
      .enumerate()
      .map(|(index, (time, text, words))| {
        let next = stamps.get(index + 1).copied().unwrap_or(time + 6_000.);
        let duration = (next - time).max(400.);
        if text.trim().is_empty() || is_instrumental(&text) {
          return Line::new((time + offset_ms).max(0.), duration, "").instrumental();
        }
        let line = Line::new((time + offset_ms).max(0.), duration, &text);
        if words.is_empty() {
          line
        } else {
          let parts = words
            .iter()
            .map(|(start, word)| Part::new((*start + offset_ms).max(0.), 280., word))
            .collect();
          line.parts(parts)
        }
      })
      .collect();
    Song::new(song_lines)
  }

  /// Lignes nettoyées (crédits retirés si `clean`), avec temps.
  pub fn render_lines(&self, clean: bool) -> Vec<(f64, String, Vec<(f64, String)>)> {
    let mut out: Vec<(f64, String, Vec<(f64, String)>)> = Vec::new();
    for line in &self.lines {
      let text = if clean {
        clean_line(&line.text)
      } else {
        line.text.clone()
      };
      if clean && is_credit(&text) {
        continue;
      }
      if clean
        && out
          .last()
          .is_some_and(|last| last.1 == text && !text.is_empty())
      {
        continue;
      }
      if text.trim().is_empty() && out.last().is_some_and(|last| last.1.trim().is_empty()) {
        continue;
      }
      let words: Vec<(f64, String)> = line.words.iter().map(|(t, w)| (*t, w.clone())).collect();
      out.push((line.time_ms, text, words));
    }
    out
  }

  pub fn line_at(&self, position_ms: f64) -> Option<usize> {
    if !self.synced || self.lines.is_empty() {
      return None;
    }
    let lines = self.render_lines(true);
    let mut current = None;
    for (index, (time, _, _)) in lines.iter().enumerate() {
      if *time <= position_ms {
        current = Some(index);
      } else {
        break;
      }
    }
    current
  }
}

fn is_instrumental(text: &str) -> bool {
  let trimmed = text.trim();
  trimmed == "♪" || trimmed == "🎶" || trimmed.eq_ignore_ascii_case("[instrumental]")
}

fn is_credit(text: &str) -> bool {
  let lower = text.trim().to_lowercase();
  const PREFIXES: &[&str] = &[
    "paroles par",
    "paroles :",
    "paroles:",
    "auteur",
    "auteurs",
    "compositeur",
    "compositeurs",
    "producteur",
    "producteurs",
    "éditeur",
    "editeur",
    "mix",
    "mastering",
    "masterisé",
    "written by",
    "lyrics by",
    "produced by",
    "composed by",
    "publisher",
  ];
  PREFIXES.iter().any(|prefix| lower.starts_with(prefix))
}

pub fn clean_line(text: &str) -> String {
  let mut out = String::with_capacity(text.len());
  let mut last_space = false;
  for c in text.trim().chars() {
    if c.is_whitespace() {
      if !last_space {
        out.push(' ');
      }
      last_space = true;
    } else {
      out.push(c);
      last_space = false;
    }
  }
  out
}

fn parse_timestamp(raw: &str) -> Option<f64> {
  let mut parts = raw.split(':');
  let minutes: f64 = parts.next()?.trim().parse().ok()?;
  let seconds_raw = parts.next()?.trim();
  if parts.next().is_some() {
    return None;
  }
  let (seconds, fraction) = match seconds_raw.split_once(['.', ',']) {
    Some((s, f)) => (s, Some(f)),
    None => (seconds_raw, None),
  };
  let seconds: f64 = seconds.parse().ok()?;
  let frac = fraction
    .map(|f| {
      let digits: String = f.chars().take(3).collect();
      let padded = format!("{digits:0<3}");
      padded.parse::<f64>().unwrap_or(0.) / 1000.
    })
    .unwrap_or(0.);
  Some(minutes * 60_000. + seconds * 1000. + frac * 1000.)
}

/// Analyse un fichier LRC, y compris les horodatages mot à mot `<mm:ss.xx>`.
pub fn parse_lrc(text: &str) -> LyricsDoc {
  let mut doc = LyricsDoc {
    synced: true,
    source: "lrc".into(),
    lines: Vec::new(),
  };
  let mut offset_ms = 0.;
  for raw in text.lines() {
    let mut rest = raw.trim();
    if rest.is_empty() {
      continue;
    }
    let mut stamps: Vec<f64> = Vec::new();
    loop {
      rest = rest.trim_start();
      if !rest.starts_with('[') {
        break;
      }
      let Some(end) = rest.find(']') else {
        break;
      };
      let inner = &rest[1..end];
      if let Some(tag) = parse_timestamp(inner) {
        stamps.push(tag);
        rest = &rest[end + 1..];
      } else {
        if let Some(value) = inner.strip_prefix("offset:") {
          offset_ms = value
            .trim()
            .trim_end_matches("ms")
            .trim()
            .parse::<f64>()
            .unwrap_or(0.);
        }
        rest = "";
        break;
      }
    }
    if stamps.is_empty() {
      continue;
    }
    let (text_part, words) = parse_words(rest);
    if words.is_empty() {
      for stamp in stamps {
        doc.lines.push(LyricLine {
          time_ms: stamp + offset_ms,
          text: clean_line(&text_part),
          words: Vec::new(),
        });
      }
    } else if let Some(&stamp) = stamps.first() {
      let shifted = words.into_iter().map(|(t, w)| (t + offset_ms, w)).collect();
      doc.lines.push(LyricLine {
        time_ms: stamp + offset_ms,
        text: clean_line(&text_part),
        words: shifted,
      });
    }
  }
  doc.lines.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
  if doc.lines.is_empty() {
    doc.synced = false;
  }
  doc
}

fn parse_words(text: &str) -> (String, Vec<(f64, String)>) {
  let mut plain = String::new();
  let mut words: Vec<(f64, String)> = Vec::new();
  let mut segment = String::new();
  let mut last_stamp: Option<f64> = None;
  let mut index = 0;
  while index < text.len() {
    let rest = &text[index..];
    if let Some(stripped) = rest.strip_prefix('<')
      && let Some(close) = stripped.find('>')
    {
      let inner = &stripped[..close];
      if let Some(stamp) = parse_timestamp(inner) {
        if !segment.is_empty() {
          words.push((stamp, std::mem::take(&mut segment)));
        }
        last_stamp = Some(stamp);
        index += 1 + close + 1;
        continue;
      }
    }
    let Some(c) = rest.chars().next() else {
      break;
    };
    plain.push(c);
    segment.push(c);
    index += c.len_utf8();
  }
  if let Some(last) = last_stamp
    && !segment.is_empty()
  {
    words.push((last + 400., segment));
  }
  (plain, words)
}

/// Cherche les paroles : fichier `.lrc` à côté du morceau, cache local, puis tags embarqués.
pub fn load_local(audio: &Path, cache_dir: &Path, cache_key: &str) -> Option<LyricsDoc> {
  let sidecar = audio.with_extension("lrc");
  if let Ok(text) = fs::read_to_string(&sidecar)
    && let doc = parse_lrc(&text)
    && !doc.lines.is_empty()
  {
    return Some(doc);
  }
  let cached = cache_dir.join(format!("{cache_key}.lrc"));
  if let Ok(text) = fs::read_to_string(&cached)
    && let doc = parse_lrc(&text)
    && !doc.lines.is_empty()
  {
    return Some(doc);
  }
  let cached_json = cache_dir.join(format!("{cache_key}.json"));
  if let Some(doc) = crate::features::liner::read_json::<LyricsDoc>(&cached_json)
    && !doc.lines.is_empty()
  {
    return Some(doc);
  }
  embedded_lyrics(audio)
}

fn embedded_lyrics(audio: &Path) -> Option<LyricsDoc> {
  let tagged = Probe::open(audio).ok()?.read().ok()?;
  let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
  let raw = tag.get_string(&ItemKey::Lyrics)?;
  let raw = raw.trim();
  if raw.is_empty() {
    return None;
  }
  let doc = parse_lrc(raw);
  if doc.synced && !doc.lines.is_empty() {
    Some(doc)
  } else {
    Some(LyricsDoc::plain(raw))
  }
}

pub fn cache_key(artist: &str, title: &str) -> String {
  use sha2::{Digest, Sha256};
  let mut hasher = Sha256::new();
  hasher.update(artist.trim().to_lowercase().as_bytes());
  hasher.update(b"\0");
  hasher.update(title.trim().to_lowercase().as_bytes());
  let digest = hasher.finalize();
  let mut out = String::with_capacity(20);
  for byte in digest.iter().take(10) {
    out.push_str(&format!("{byte:02x}"));
  }
  out
}

/// Enregistre un document JSON (LRCLIB) dans le cache hors-ligne.
pub fn cache_doc(cache_dir: &Path, key: &str, doc: &LyricsDoc) -> std::io::Result<()> {
  crate::features::liner::write_json(&cache_dir.join(format!("{key}.json")), doc)
}

/// Récupère les paroles synchronisées sur LRCLIB (sans clé) et les met en cache.
pub fn fetch_lrclib(
  cache_dir: PathBuf,
  key: String,
  artist: String,
  title: String,
  album: String,
  duration_ms: u64,
) -> Option<LyricsDoc> {
  let client = reqwest::blocking::Client::builder()
    .user_agent(format!(
      "Liner/{} (desktop)",
      crate::features::liner::VERSION
    ))
    .timeout(Duration::from_secs(8))
    .build()
    .ok()?;
  let mut request = client.get("https://lrclib.net/api/get").query(&[
    ("artist_name", artist.as_str()),
    ("track_name", title.as_str()),
  ]);
  if !album.trim().is_empty() {
    request = request.query(&[("album_name", album.as_str())]);
  }
  if duration_ms > 0 {
    request = request.query(&[("duration", &format!("{}", duration_ms / 1000))]);
  }
  let response = request.send().ok()?;
  if !response.status().is_success() {
    return None;
  }
  let value: serde_json::Value = response.json().ok()?;
  let doc = value
    .get("syncedLyrics")
    .and_then(|v| v.as_str())
    .filter(|s| !s.trim().is_empty())
    .map(parse_lrc)
    .filter(|doc| !doc.lines.is_empty())
    .or_else(|| {
      value
        .get("plainLyrics")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(LyricsDoc::plain)
    })?;
  let _ = cache_doc(&cache_dir, &key, &doc);
  Some(doc)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parses_line_and_word_timestamps() {
    let doc = parse_lrc(
      "[ar:Test]\n[offset:0]\n[00:01.00]Hello <00:01.50>world <00:02.00>again\n[00:05.25][00:09.25]Refrain\n[00:12.00]\n",
    );
    assert!(doc.synced);
    assert_eq!(doc.lines.len(), 4);
    assert_eq!(doc.lines[0].time_ms, 1000.);
    assert_eq!(doc.lines[0].words.len(), 3);
    assert_eq!(doc.lines[0].words[1].0, 2000.);
    assert_eq!(doc.lines[1].text, "Refrain");
    assert_eq!(doc.lines[2].time_ms, 9250.);
    assert_eq!(doc.lines[3].text, "");
  }

  #[test]
  fn cleans_credits_and_duplicate_lines() {
    let doc = LyricsDoc {
      synced: true,
      source: "test".into(),
      lines: vec![
        LyricLine {
          time_ms: 0.,
          text: "Paroles par Jean".into(),
          words: vec![],
        },
        LyricLine {
          time_ms: 1000.,
          text: "  Bonjour   toi ".into(),
          words: vec![],
        },
        LyricLine {
          time_ms: 2000.,
          text: "Bonjour toi".into(),
          words: vec![],
        },
      ],
    };
    let lines = doc.render_lines(true);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].1, "Bonjour toi");
  }

  #[test]
  fn plain_text_has_no_timestamps_but_produces_a_song() {
    let doc = LyricsDoc::plain("Première ligne\n\nSeconde ligne");
    assert!(!doc.synced);
    assert_eq!(doc.lines.len(), 2);
    let song = doc.to_song(0.);
    assert!(!song.timed);
  }
}
