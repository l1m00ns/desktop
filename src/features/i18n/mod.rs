//! Interface locales for Liner: 19 languages, system detection and instant switch.

mod ar;
mod de;
mod en;
mod es;
mod fr;
mod hi;
mod id;
mod it;
mod ja;
mod km;
mod ko;
mod nl;
mod pl;
mod pt;
mod ru;
mod tr;
mod uk;
mod vi;
mod zh;

use std::{env, fmt, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
  En,
  Fr,
  Es,
  De,
  It,
  Pt,
  Ru,
  Uk,
  Pl,
  Tr,
  Id,
  Vi,
  Km,
  Zh,
  Ja,
  Ko,
  Ar,
  Hi,
  Nl,
}

impl Language {
  pub const ALL: [Self; 19] = [
    Self::En,
    Self::Fr,
    Self::Es,
    Self::De,
    Self::It,
    Self::Pt,
    Self::Ru,
    Self::Uk,
    Self::Pl,
    Self::Tr,
    Self::Id,
    Self::Vi,
    Self::Km,
    Self::Zh,
    Self::Ja,
    Self::Ko,
    Self::Ar,
    Self::Hi,
    Self::Nl,
  ];

  pub fn code(self) -> &'static str {
    match self {
      Self::En => "en",
      Self::Fr => "fr",
      Self::Es => "es",
      Self::De => "de",
      Self::It => "it",
      Self::Pt => "pt-BR",
      Self::Ru => "ru",
      Self::Uk => "uk",
      Self::Pl => "pl",
      Self::Tr => "tr",
      Self::Id => "id",
      Self::Vi => "vi",
      Self::Km => "km",
      Self::Zh => "zh-CN",
      Self::Ja => "ja",
      Self::Ko => "ko",
      Self::Ar => "ar",
      Self::Hi => "hi",
      Self::Nl => "nl",
    }
  }

  pub fn native_name(self) -> &'static str {
    match self {
      Self::En => "English",
      Self::Fr => "Français",
      Self::Es => "Español",
      Self::De => "Deutsch",
      Self::It => "Italiano",
      Self::Pt => "Português (Brasil)",
      Self::Ru => "Русский",
      Self::Uk => "Українська",
      Self::Pl => "Polski",
      Self::Tr => "Türkçe",
      Self::Id => "Bahasa Indonesia",
      Self::Vi => "Tiếng Việt",
      Self::Km => "ភាសាខ្មែរ",
      Self::Zh => "简体中文",
      Self::Ja => "日本語",
      Self::Ko => "한국어",
      Self::Ar => "العربية",
      Self::Hi => "हिन्दी",
      Self::Nl => "Nederlands",
    }
  }

  pub fn from_code(code: &str) -> Option<Self> {
    let code = code.trim();
    if code.is_empty() {
      return None;
    }
    Self::ALL.into_iter().find(|lang| {
      lang.code().eq_ignore_ascii_case(code)
        || lang.code().split('-').next() == Some(code.to_ascii_lowercase().as_str())
    })
  }

  pub fn from_locale(raw: &str) -> Option<Self> {
    let lower = raw.trim().to_ascii_lowercase();
    let primary = lower.split(['-', '_', '.', '@']).next().unwrap_or_default();
    match primary {
      "en" => Some(Self::En),
      "fr" => Some(Self::Fr),
      "es" => Some(Self::Es),
      "de" => Some(Self::De),
      "it" => Some(Self::It),
      "pt" => Some(Self::Pt),
      "ru" => Some(Self::Ru),
      "uk" => Some(Self::Uk),
      "pl" => Some(Self::Pl),
      "tr" => Some(Self::Tr),
      "id" | "in" => Some(Self::Id),
      "vi" => Some(Self::Vi),
      "km" => Some(Self::Km),
      "zh" => Some(Self::Zh),
      "ja" => Some(Self::Ja),
      "ko" => Some(Self::Ko),
      "ar" => Some(Self::Ar),
      "hi" => Some(Self::Hi),
      "nl" => Some(Self::Nl),
      _ => None,
    }
  }

  pub fn rtl(self) -> bool {
    matches!(self, Self::Ar)
  }

  pub fn detect_system() -> Self {
    #[cfg(target_os = "windows")]
    {
      let primary = windows_primary_lang_id() & 0x03ff;
      if let Some(lang) = from_windows_primary(primary) {
        return lang;
      }
    }
    for key in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
      if let Ok(value) = env::var(key)
        && let Some(lang) = Self::from_locale(&value)
      {
        return lang;
      }
    }
    Self::En
  }
}

impl Default for Language {
  fn default() -> Self {
    Self::En
  }
}

impl fmt::Display for Language {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.native_name())
  }
}

impl FromStr for Language {
  type Err = ();

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    Self::from_code(s).ok_or(())
  }
}

#[cfg(target_os = "windows")]
fn windows_primary_lang_id() -> u16 {
  unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
  }
  // SAFETY: Win32 getter with no pointer arguments or lifetime concerns.
  unsafe { GetUserDefaultUILanguage() }
}

#[cfg(target_os = "windows")]
fn from_windows_primary(primary: u16) -> Option<Language> {
  Some(match primary {
    0x09 => Language::En,
    0x0c => Language::Fr,
    0x0a => Language::Es,
    0x07 => Language::De,
    0x10 => Language::It,
    0x16 => Language::Pt,
    0x19 => Language::Ru,
    0x22 => Language::Uk,
    0x15 => Language::Pl,
    0x1f => Language::Tr,
    0x21 => Language::Id,
    0x2a => Language::Vi,
    0x53 => Language::Km,
    0x04 => Language::Zh,
    0x11 => Language::Ja,
    0x12 => Language::Ko,
    0x01 => Language::Ar,
    0x39 => Language::Hi,
    0x13 => Language::Nl,
    _ => return None,
  })
}

pub const KEYS: &[&str] = &[
  "nav.home",
  "nav.search",
  "nav.library",
  "nav.settings",
  "nav.profile",
  "common.back",
  "common.next",
  "common.skip",
  "common.done",
  "common.no_results",
  "common.play",
  "search.kicker",
  "search.title",
  "search.subtitle",
  "search.placeholder",
  "search.filter.all",
  "search.filter.tracks",
  "search.filter.artists",
  "search.filter.albums",
  "search.filter.playlists",
  "search.quick",
  "search.recent",
  "search.genres",
  "search.tracks",
  "search.artists",
  "search.albums",
  "search.playlists",
  "search.empty",
  "search.hint",
  "search.results",
  "search.play_all",
  "search.liked",
  "search.unknown_artist",
  "search.unknown_album",
  "onboard.welcome",
  "onboard.subtitle",
  "onboard.step_language",
  "onboard.step_theme",
  "onboard.step_tastes",
  "onboard.step_ready",
  "onboard.language_title",
  "onboard.language_desc",
  "onboard.detected",
  "onboard.theme_title",
  "onboard.theme_desc",
  "onboard.tastes_title",
  "onboard.tastes_desc",
  "onboard.ready_title",
  "onboard.ready_desc",
  "onboard.start",
  "onboard.summary_language",
  "onboard.summary_theme",
  "onboard.summary_tastes",
  "onboard.genres_selected",
  "genre.pop",
  "genre.hiphop",
  "genre.rap",
  "genre.rnb",
  "genre.electro",
  "genre.rock",
  "genre.indie",
  "genre.jazz",
  "genre.classical",
  "genre.lofi",
  "genre.metal",
  "genre.latino",
  "genre.kpop",
  "genre.ambient",
  "settings.general",
  "settings.general_desc",
  "settings.sound",
  "settings.sound_desc",
  "settings.themes",
  "settings.themes_desc",
  "settings.lyrics",
  "settings.lyrics_desc",
  "settings.addons",
  "settings.addons_desc",
  "settings.spotify",
  "settings.spotify_desc",
  "settings.docs",
  "settings.docs_desc",
  "set.language",
  "set.language_desc",
  "set.auto",
  "set.restart_onboarding",
  "set.restart_onboarding_desc",
  "set.restart",
  "set.audio_quality",
  "set.audio_quality_desc",
  "set.quality_standard",
  "set.quality_high",
  "set.quality_studio",
  "set.normalize",
  "set.normalize_desc",
  "set.crossfade",
  "set.crossfade_desc",
  "set.gapless",
  "set.gapless_desc",
  "set.covers",
  "set.show_covers",
  "set.show_covers_desc",
  "set.cover_rounding",
  "set.cover_rounding_desc",
  "set.cover_shadow",
  "set.cover_shadow_desc",
  "set.cover_quality",
  "set.cover_quality_desc",
  "set.cq_standard",
  "set.cq_ultra",
  "set.glass",
  "set.glass_desc",
  "glass.badge",
  "boot.tagline",
  "boot.ready",
  "boot.engine",
  "boot.themes",
  "boot.library",
  "np.eyebrow",
  "np.close",
  "np.copy_lyrics",
  "np.lyrics_copied",
  "np.lyrics_none",
  "np.ear_warning",
  "queue.title",
  "queue.left",
  "home.wave.my",
  "home.wave.wave",
  "home.lane.mixes",
  "home.lane.albums",
  "home.lane.listening",
  "home.lane.recent",
  "home.lane.popular",
  "home.lane.saved",
  "home.offline",
  "home.failed.title",
  "home.failed.desc",
  "home.empty.title",
  "home.empty.desc",
  "home.retry",
  "set.spotify_import",
  "set.spotify_import_desc",
  "set.spotify_importing",
  "set.spotify_import_btn",
  "set.spotify_import_done",
  "set.spotify_imported",
  "set.spotify_play_preview",
];

pub const GENRES: [&str; 14] = [
  "pop",
  "hiphop",
  "rap",
  "rnb",
  "electro",
  "rock",
  "indie",
  "jazz",
  "classical",
  "lofi",
  "metal",
  "latino",
  "kpop",
  "ambient",
];

fn table(language: Language) -> &'static [&'static str] {
  match language {
    Language::En => en::VALUES,
    Language::Fr => fr::VALUES,
    Language::Es => es::VALUES,
    Language::De => de::VALUES,
    Language::It => it::VALUES,
    Language::Pt => pt::VALUES,
    Language::Ru => ru::VALUES,
    Language::Uk => uk::VALUES,
    Language::Pl => pl::VALUES,
    Language::Tr => tr::VALUES,
    Language::Id => id::VALUES,
    Language::Vi => vi::VALUES,
    Language::Km => km::VALUES,
    Language::Zh => zh::VALUES,
    Language::Ja => ja::VALUES,
    Language::Ko => ko::VALUES,
    Language::Ar => ar::VALUES,
    Language::Hi => hi::VALUES,
    Language::Nl => nl::VALUES,
  }
}

pub fn current() -> Language {
  let runtime = crate::features::liner::runtime();
  let code = runtime.prefs().language;
  Language::from_code(&code).unwrap_or_else(Language::detect_system)
}

pub fn t_in(language: Language, key: &'static str) -> &'static str {
  let Some(index) = KEYS.iter().position(|candidate| *candidate == key) else {
    return key;
  };
  let value = table(language).get(index).copied().unwrap_or("");
  if value.is_empty() {
    en::VALUES[index]
  } else {
    value
  }
}

pub fn t(key: &'static str) -> &'static str {
  t_in(current(), key)
}

pub fn genre_label(id: &'static str) -> &'static str {
  let key = match id {
    "pop" => "genre.pop",
    "hiphop" => "genre.hiphop",
    "rap" => "genre.rap",
    "rnb" => "genre.rnb",
    "electro" => "genre.electro",
    "rock" => "genre.rock",
    "indie" => "genre.indie",
    "jazz" => "genre.jazz",
    "classical" => "genre.classical",
    "lofi" => "genre.lofi",
    "metal" => "genre.metal",
    "latino" => "genre.latino",
    "kpop" => "genre.kpop",
    "ambient" => "genre.ambient",
    _ => return id,
  };
  t(key)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_language_has_every_key() {
    for language in Language::ALL {
      let values = table(language);
      assert_eq!(
        values.len(),
        KEYS.len(),
        "{} has a mismatched table",
        language.code()
      );
      for (index, value) in values.iter().enumerate() {
        assert!(
          !value.trim().is_empty(),
          "{} is missing {}",
          language.code(),
          KEYS[index]
        );
      }
    }
  }

  #[test]
  fn locale_detection_handles_system_formats() {
    assert_eq!(Language::from_locale("fr_FR.UTF-8"), Some(Language::Fr));
    assert_eq!(Language::from_locale("pt-BR"), Some(Language::Pt));
    assert_eq!(Language::from_locale("zh_CN"), Some(Language::Zh));
    assert_eq!(Language::from_locale("km_KH"), Some(Language::Km));
    assert_eq!(Language::from_locale("xx_YY"), None);
    assert_eq!(Language::from_code("ja"), Some(Language::Ja));
  }

  #[test]
  fn khmer_and_rtl_languages_are_registered() {
    assert_eq!(Language::from_code("km"), Some(Language::Km));
    assert!(Language::Ar.rtl());
    assert!(!Language::Fr.rtl());
  }
}
