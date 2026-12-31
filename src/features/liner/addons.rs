//! Add-ons Liner : manifestes validés, thèmes et plugins déclaratifs, catalogue
//! groupé (Marketplace hors-ligne) et installation depuis un fichier JSON ou un ZIP.

use std::{
  collections::BTreeMap,
  fs::{self, File},
  io::Read,
  path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Prefs, ThemeDef, themes::parse_hex};

pub const MAX_ADDON_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AddonKind {
  Theme,
  Plugin,
}

impl AddonKind {
  pub fn label(self) -> &'static str {
    match self {
      Self::Theme => "Thème",
      Self::Plugin => "Plugin",
    }
  }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
  #[serde(default)]
  pub lyrics_clean: bool,
  pub lyrics_fog: Option<bool>,
  pub lyrics_font_scale: Option<f32>,
  pub watermark_text: Option<String>,
  pub watermark_opacity: Option<f32>,
  pub limiter_ceiling: Option<f32>,
  pub overlay_opacity: Option<f32>,
}

impl Effects {
  pub fn merge(&mut self, other: &Effects) {
    self.lyrics_clean |= other.lyrics_clean;
    if other.lyrics_fog.is_some() {
      self.lyrics_fog = other.lyrics_fog;
    }
    if other.lyrics_font_scale.is_some() {
      self.lyrics_font_scale = other.lyrics_font_scale;
    }
    if other.watermark_text.is_some() {
      self.watermark_text = other.watermark_text.clone();
    }
    if other.watermark_opacity.is_some() {
      self.watermark_opacity = other.watermark_opacity;
    }
    if other.limiter_ceiling.is_some() {
      self.limiter_ceiling = other.limiter_ceiling;
    }
    if other.overlay_opacity.is_some() {
      self.overlay_opacity = other.overlay_opacity;
    }
  }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AddonManifest {
  pub id: String,
  pub name: String,
  #[serde(default = "default_version")]
  pub version: String,
  #[serde(rename = "type")]
  pub kind: AddonKind,
  #[serde(default)]
  pub description: String,
  #[serde(default)]
  pub author: String,
  #[serde(default)]
  pub homepage: String,
  #[serde(default)]
  pub entry: String,
  #[serde(default)]
  pub tags: Vec<String>,
  #[serde(default)]
  pub hears: String,
  #[serde(default)]
  pub effects: Effects,
}

fn default_version() -> String {
  "1.0.0".into()
}

impl AddonManifest {
  pub fn validate(&self) -> Result<(), String> {
    if !valid_id(&self.id) {
      return Err(
        "identifiant invalide (3 à 64 caractères : minuscules, chiffres, points, tirets)".into(),
      );
    }
    if self.name.trim().is_empty() || self.name.chars().count() > 80 {
      return Err("nom manquant ou trop long (80 caractères maximum)".into());
    }
    if self.description.chars().count() > 500 {
      return Err("description trop longue (500 caractères maximum)".into());
    }
    if self.version.trim().is_empty() {
      return Err("version manquante".into());
    }
    if !self.entry.is_empty() && !valid_file_name(&self.entry) {
      return Err("fichier d'entrée invalide".into());
    }
    if self.kind == AddonKind::Theme && self.entry.is_empty() {
      return Err("un thème doit déclarer un fichier d'entrée (theme.json)".into());
    }
    Ok(())
  }
}

pub fn valid_id(id: &str) -> bool {
  (3..=64).contains(&id.len())
    && id
      .chars()
      .next()
      .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    && id
      .chars()
      .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    && !id.contains("..")
}

fn valid_file_name(name: &str) -> bool {
  !name.is_empty()
    && name.len() <= 64
    && !name.contains(['/', '\\', ':'])
    && !name.contains("..")
    && !name.starts_with('.')
    && name
      .chars()
      .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

#[derive(Clone, Debug)]
pub struct InstalledAddon {
  pub manifest: AddonManifest,
  pub dir: Option<PathBuf>,
  pub enabled: bool,
  pub effects: Effects,
  pub theme: Option<ThemeDef>,
}

impl InstalledAddon {
  pub fn is_plugin(&self) -> bool {
    self.manifest.kind == AddonKind::Plugin
  }
}

#[derive(Clone, Copy)]
pub struct BundledAddon {
  pub manifest_json: &'static str,
  pub files: &'static [(&'static str, &'static str)],
}

impl BundledAddon {
  pub fn manifest(&self) -> AddonManifest {
    serde_json::from_str(self.manifest_json).expect("bundled addon manifest")
  }
}

macro_rules! bundled {
  ($id:literal, $name:literal) => {
    BundledAddon {
      manifest_json: include_str!(concat!("../../../addons/bundled/", $id, "/addon.json")),
      files: &[(
        $name,
        include_str!(concat!("../../../addons/bundled/", $id, "/", $name)),
      )],
    }
  };
}

pub const BUNDLED: &[(&str, BundledAddon)] = &[
  ("liner.aurora", bundled!("liner.aurora", "theme.json")),
  ("liner.ember", bundled!("liner.ember", "theme.json")),
  ("liner.forest", bundled!("liner.forest", "theme.json")),
  ("liner.paper", bundled!("liner.paper", "theme.json")),
  ("liner.rose", bundled!("liner.rose", "theme.json")),
  ("liner.terminal", bundled!("liner.terminal", "theme.json")),
  (
    "liner.lyrics-clean",
    bundled!("liner.lyrics-clean", "effects.json"),
  ),
  (
    "liner.audio-comfort",
    bundled!("liner.audio-comfort", "effects.json"),
  ),
  (
    "liner.signature",
    bundled!("liner.signature", "effects.json"),
  ),
  (
    "liner.overlay-zen",
    bundled!("liner.overlay-zen", "effects.json"),
  ),
];

pub fn bundled_catalog() -> Vec<BundledAddon> {
  BUNDLED.iter().map(|(_, addon)| *addon).collect()
}

#[derive(Default)]
pub struct AddonRegistry {
  installed: Vec<InstalledAddon>,
}

impl AddonRegistry {
  pub fn load(paths: &super::Paths, prefs: &Prefs) -> Self {
    let mut installed = Vec::new();
    if let Ok(entries) = fs::read_dir(&paths.addons) {
      for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
          continue;
        }
        let manifest_path = dir.join("addon.json");
        let Ok(bytes) = fs::read(&manifest_path) else {
          continue;
        };
        let manifest: AddonManifest = match serde_json::from_slice(&bytes) {
          Ok(manifest) => manifest,
          Err(error) => {
            eprintln!(
              "Liner : add-on ignoré ({}) : {error}",
              manifest_path.display()
            );
            continue;
          }
        };
        if manifest.validate().is_err() {
          continue;
        }
        let enabled = !prefs.disabled_addons.contains(&manifest.id);
        match load_payload(&manifest, &dir, enabled) {
          Ok(addon) => installed.push(addon),
          Err(error) => eprintln!("Liner : add-on « {} » ignoré : {error}", manifest.name),
        }
      }
    }
    installed.sort_by(|a, b| {
      a.manifest
        .name
        .to_lowercase()
        .cmp(&b.manifest.name.to_lowercase())
    });
    Self { installed }
  }

  pub fn installed(&self) -> &[InstalledAddon] {
    &self.installed
  }

  pub fn get(&self, id: &str) -> Option<&InstalledAddon> {
    self.installed.iter().find(|a| a.manifest.id == id)
  }

  pub fn is_installed(&self, id: &str) -> bool {
    self.installed.iter().any(|a| a.manifest.id == id)
  }

  pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
    if let Some(addon) = self.installed.iter_mut().find(|a| a.manifest.id == id) {
      addon.enabled = enabled;
      true
    } else {
      false
    }
  }

  pub fn effects(&self) -> Effects {
    let mut merged = Effects::default();
    for addon in &self.installed {
      if addon.enabled && addon.manifest.kind == AddonKind::Plugin {
        merged.merge(&addon.effects);
      }
    }
    merged
  }

  pub fn theme_defs(&self) -> Vec<ThemeDef> {
    let mut seen: Vec<String> = super::themes::builtin_themes()
      .into_iter()
      .map(|t| t.id)
      .collect();
    let mut out = Vec::new();
    for addon in &self.installed {
      if !addon.enabled || addon.manifest.kind != AddonKind::Theme {
        continue;
      }
      if let Some(theme) = &addon.theme
        && !seen.contains(&theme.id)
      {
        seen.push(theme.id.clone());
        out.push(theme.clone());
      }
    }
    out
  }

  /// Installe un add-on du catalogue groupé (aucun réseau requis).
  pub fn install_bundled(&mut self, id: &str, paths: &super::Paths) -> Result<String, String> {
    let Some((_, bundled)) = BUNDLED.iter().find(|(key, _)| *key == id) else {
      return Err("add-on introuvable dans le catalogue".into());
    };
    let manifest = bundled.manifest();
    manifest.validate()?;
    let dir = paths.addons.join(&manifest.id);
    fs::create_dir_all(&dir).map_err(|e| format!("dossier : {e}"))?;
    fs::write(
      dir.join("addon.json"),
      serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("écriture : {e}"))?;
    for (name, content) in bundled.files {
      fs::write(dir.join(name), content).map_err(|e| format!("écriture : {e}"))?;
    }
    let addon = load_payload(&manifest, &dir, true)?;
    self.installed.retain(|a| a.manifest.id != manifest.id);
    self.installed.push(addon);
    self.sort();
    Ok(manifest.name)
  }

  /// Installe un add-on depuis des fichiers (JSON autonome ou contenu d'un ZIP).
  pub fn install_files(
    &mut self,
    files: &[(String, Vec<u8>)],
    paths: &super::Paths,
  ) -> Result<String, String> {
    let total: usize = files.iter().map(|(_, data)| data.len()).sum();
    if total as u64 > MAX_ADDON_BYTES {
      return Err("add-on trop volumineux (8 Mo maximum)".into());
    }
    let manifest_entry = files
      .iter()
      .find(|(name, _)| {
        name.eq_ignore_ascii_case("addon.json") || name.eq_ignore_ascii_case("manifest.json")
      })
      .ok_or("addon.json introuvable dans le fichier importé")?;
    let manifest: AddonManifest = serde_json::from_slice(&manifest_entry.1)
      .map_err(|e| format!("manifeste illisible : {e}"))?;
    manifest.validate()?;
    if manifest.id.starts_with("liner.")
      && BUNDLED.iter().any(|(id, _)| *id == manifest.id)
      && manifest.author != "Liner"
    {
      return Err("cet identifiant est réservé aux add-ons officiels Liner".into());
    }
    let payload = if manifest.entry.is_empty() {
      None
    } else {
      let file = files
        .iter()
        .find(|(name, _)| name == &manifest.entry)
        .ok_or_else(|| format!("fichier d'entrée « {} » manquant", manifest.entry))?;
      Some(file)
    };
    let dir = paths.addons.join(&manifest.id);
    fs::create_dir_all(&dir).map_err(|e| format!("dossier : {e}"))?;
    fs::write(
      dir.join("addon.json"),
      serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("écriture : {e}"))?;
    if let Some((name, data)) = payload {
      fs::write(dir.join(name), data).map_err(|e| format!("écriture : {e}"))?;
    }
    let addon = load_payload(&manifest, &dir, true)?;
    self.installed.retain(|a| a.manifest.id != manifest.id);
    self.installed.push(addon);
    self.sort();
    Ok(manifest.name)
  }

  /// Installe depuis un fichier `.zip` ou `.json` choisi par l'utilisateur.
  pub fn install_from_path(&mut self, path: &Path, paths: &super::Paths) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("fichier introuvable : {e}"))?;
    if meta.len() > MAX_ADDON_BYTES {
      return Err("add-on trop volumineux (8 Mo maximum)".into());
    }
    let ext = path
      .extension()
      .and_then(|e| e.to_str())
      .unwrap_or("")
      .to_ascii_lowercase();
    if ext == "zip" {
      let file = File::open(path).map_err(|e| e.to_string())?;
      let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("ZIP illisible : {e}"))?;
      let mut files: Vec<(String, Vec<u8>)> = Vec::new();
      let mut budget = 0usize;
      for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        if entry.is_dir() {
          continue;
        }
        let Some(enclosed) = entry.enclosed_name() else {
          return Err("le ZIP contient un chemin dangereux".into());
        };
        let Some(name) = enclosed.file_name().and_then(|n| n.to_str()) else {
          continue;
        };
        if name.starts_with('.') || files.len() > 32 {
          continue;
        }
        let mut data = Vec::new();
        entry
          .by_ref()
          .take((MAX_ADDON_BYTES as usize + 1) as u64)
          .read_to_end(&mut data)
          .map_err(|e| e.to_string())?;
        budget += data.len();
        if budget as u64 > MAX_ADDON_BYTES {
          return Err("contenu du ZIP trop volumineux".into());
        }
        files.push((name.to_string(), data));
      }
      return self.install_files(&files, paths);
    }
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let value: Value =
      serde_json::from_slice(&data).map_err(|e| format!("JSON illisible : {e}"))?;
    let entry = value
      .get("entry")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .to_string();
    let mut files = vec![("addon.json".to_string(), data)];
    // Si le manifeste est autonome (thème/plugin inclus dans le JSON), on le normalise.
    if !entry.is_empty() {
      if let Some(sibling) = path.parent().map(|p| p.join(&entry))
        && sibling.is_file()
        && let Ok(payload) = fs::read(&sibling)
      {
        files.push((entry.clone(), payload));
      } else if value.get("theme").is_some() || value.get("effects").is_some() {
        files.push((
          entry.clone(),
          serde_json::to_vec(&value).map_err(|e| e.to_string())?,
        ));
      }
    }
    self.install_files(&files, paths)
  }

  /// Désinstalle un add-on du dossier utilisateur. Refuse de toucher hors de `addons/`.
  pub fn uninstall(&mut self, id: &str, paths: &super::Paths) -> Result<(), String> {
    if !valid_id(id) {
      return Err("identifiant invalide".into());
    }
    let Some(index) = self.installed.iter().position(|a| a.manifest.id == id) else {
      return Err("add-on non installé".into());
    };
    let dir = self.installed[index].dir.clone();
    if let Some(dir) = dir {
      let expected = paths.addons.join(id);
      if dir == expected && expected.is_dir() {
        fs::remove_dir_all(&expected).map_err(|e| format!("suppression : {e}"))?;
      }
    }
    self.installed.retain(|a| a.manifest.id != id);
    Ok(())
  }

  fn sort(&mut self) {
    self.installed.sort_by(|a, b| {
      a.manifest
        .name
        .to_lowercase()
        .cmp(&b.manifest.name.to_lowercase())
    });
  }
}

fn load_payload(
  manifest: &AddonManifest,
  dir: &Path,
  enabled: bool,
) -> Result<InstalledAddon, String> {
  let mut effects = manifest.effects.clone();
  let mut theme = None;
  match manifest.kind {
    AddonKind::Theme => {
      let path = dir.join(if manifest.entry.is_empty() {
        "theme.json"
      } else {
        &manifest.entry
      });
      let data = fs::read(&path).map_err(|e| format!("{} : {e}", path.display()))?;
      let value: Value = serde_json::from_slice(&data).map_err(|e| format!("JSON : {e}"))?;
      theme = Some(theme_from_value(manifest, &value)?);
    }
    AddonKind::Plugin => {
      if !manifest.entry.is_empty() {
        let path = dir.join(&manifest.entry);
        if path.is_file() {
          let data = fs::read(&path).map_err(|e| format!("{} : {e}", path.display()))?;
          let value: Value = serde_json::from_slice(&data).map_err(|e| format!("JSON : {e}"))?;
          let inner = value.get("effects").cloned().unwrap_or(value);
          if let Ok(file_effects) = serde_json::from_value::<Effects>(inner) {
            effects.merge(&file_effects);
          }
        }
      }
    }
  }
  Ok(InstalledAddon {
    manifest: manifest.clone(),
    dir: Some(dir.to_path_buf()),
    enabled,
    effects,
    theme,
  })
}

fn theme_from_value(manifest: &AddonManifest, value: &Value) -> Result<ThemeDef, String> {
  // Format natif : { dark: {...}, light: {...} } ou { tokens: { "--accent": "#..." } }.
  let tokens: BTreeMap<String, String> = value
    .get("tokens")
    .and_then(|t| serde_json::from_value(t.clone()).ok())
    .unwrap_or_default();
  let token = |key: &str| tokens.get(key).map(|s| s.as_str());
  let dark_accent = token("--accent").and_then(parse_hex);
  let light_accent = token("--accent-light").and_then(parse_hex);
  let Some(dark_accent) = dark_accent else {
    return Err("token --accent manquant ou invalide".into());
  };
  let light_accent = light_accent.unwrap_or(dark_accent);
  Ok(ThemeDef {
    id: manifest.id.clone(),
    name: manifest.name.clone(),
    description: manifest.description.clone(),
    author: if manifest.author.is_empty() {
      "Add-on".into()
    } else {
      manifest.author.clone()
    },
    dark_accent,
    light_accent,
    dark_canvas: token("--bg").and_then(parse_hex),
    dark_surface: token("--bg-elev").and_then(parse_hex),
    light_canvas: token("--bg-light").and_then(parse_hex),
    light_surface: token("--surface-light").and_then(parse_hex),
    builtin: false,
    source: format!("addon:{}", manifest.id),
    glass: false,
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn bundled_manifests_are_valid_and_unique() {
    let catalog = bundled_catalog();
    assert!(catalog.len() >= 8);
    let mut ids = Vec::new();
    for addon in catalog {
      let manifest = addon.manifest();
      manifest.validate().unwrap();
      assert!(!manifest.name.is_empty());
      assert!(!ids.contains(&manifest.id));
      ids.push(manifest.id);
    }
  }

  #[test]
  fn rejects_path_like_identifiers_and_entries() {
    assert!(valid_id("liner.aurora"));
    assert!(!valid_id("../evil"));
    assert!(!valid_id("A"));
    assert!(!valid_id("has space"));
    let mut catalog = bundled_catalog();
    let mut manifest = catalog.remove(0).manifest();
    manifest.entry = "../secret.json".into();
    assert!(manifest.validate().is_err());
  }

  #[test]
  fn install_bundled_copies_files_and_loads_effects() {
    let temp = tempfile::tempdir().unwrap();
    let paths = test_paths(temp.path());
    let prefs = Prefs::default();
    let mut registry = AddonRegistry::load(&paths, &prefs);
    assert!(registry.installed().is_empty());
    registry
      .install_bundled("liner.lyrics-clean", &paths)
      .unwrap();
    registry.install_bundled("liner.aurora", &paths).unwrap();
    assert!(
      paths
        .addons
        .join("liner.lyrics-clean")
        .join("addon.json")
        .is_file()
    );
    let effects = registry.effects();
    assert!(effects.lyrics_clean);
    assert_eq!(effects.lyrics_fog, Some(false));
    let themes = registry.theme_defs();
    assert_eq!(themes.len(), 1);
    assert_eq!(themes[0].dark_accent, 0x6d8bff);
    // rechargement depuis le disque
    let reloaded = AddonRegistry::load(&paths, &prefs);
    assert_eq!(reloaded.installed().len(), 2);
    // désactivation
    let mut registry = reloaded;
    registry.set_enabled("liner.lyrics-clean", false);
    assert!(!registry.effects().lyrics_clean);
    // désinstallation
    registry.uninstall("liner.aurora", &paths).unwrap();
    assert!(!paths.addons.join("liner.aurora").exists());
  }

  fn test_paths(root: &Path) -> super::super::Paths {
    super::super::Paths {
      root: root.to_path_buf(),
      cache: root.join("cache"),
      addons: root.join("addons"),
      lyrics: root.join("lyrics"),
      downloads: root.join("downloads"),
      covers: root.join("covers"),
      prefs: root.join("liner.json"),
      library: root.join("library.json"),
      playlists: root.join("playlists.json"),
      spotify_tokens: root.join("spotify-tokens.json"),
      spotify_cache: root.join("spotify"),
    }
  }
}
