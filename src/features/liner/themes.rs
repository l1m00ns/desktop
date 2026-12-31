//! Thèmes Liner : palettes natives (clair/sombre) et thèmes fournis par les add-ons.

use gpui::{Rgba, WindowAppearance, rgb, rgba};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThemeDef {
  pub id: String,
  pub name: String,
  pub description: String,
  pub author: String,
  /// Accent principal (variante sombre).
  pub dark_accent: u32,
  /// Accent principal (variante claire).
  pub light_accent: u32,
  #[serde(default)]
  pub dark_canvas: Option<u32>,
  #[serde(default)]
  pub dark_surface: Option<u32>,
  #[serde(default)]
  pub light_canvas: Option<u32>,
  #[serde(default)]
  pub light_surface: Option<u32>,
  #[serde(default)]
  pub builtin: bool,
  /// `builtin`, `addon:<id>` ou `file`.
  #[serde(default)]
  pub source: String,
  /// Expérimental : panneaux translucides et reflets glacés.
  #[serde(default)]
  pub glass: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemePalette {
  pub dark: bool,
  pub canvas: Rgba,
  pub surface: Rgba,
  pub panel: Rgba,
  pub foreground: Rgba,
  pub muted: Rgba,
  pub accent: Rgba,
  pub accent_ink: Rgba,
  pub accent_soft: Rgba,
  pub selection: Rgba,
  pub hover: Rgba,
  pub line: Rgba,
  pub danger: Rgba,
  pub warning: Rgba,
  pub glass: bool,
}

pub fn hex_color(hex: u32) -> Rgba {
  Rgba {
    r: ((hex >> 16) & 0xff) as f32 / 255.,
    g: ((hex >> 8) & 0xff) as f32 / 255.,
    b: (hex & 0xff) as f32 / 255.,
    a: 1.,
  }
}

pub fn parse_hex(text: &str) -> Option<u32> {
  let raw = text.trim().trim_start_matches('#');
  if raw.len() == 6 {
    u32::from_str_radix(raw, 16).ok()
  } else if raw.len() == 3 {
    let mut out = String::with_capacity(6);
    for c in raw.chars() {
      out.push(c);
      out.push(c);
    }
    u32::from_str_radix(&out, 16).ok()
  } else {
    None
  }
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
  let ch = |shift: u32| {
    let x = ((a >> shift) & 0xff) as f32;
    let y = ((b >> shift) & 0xff) as f32;
    (x + (y - x) * t).round().clamp(0., 255.) as u32
  };
  (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

fn luminance(hex: u32) -> f32 {
  let r = ((hex >> 16) & 0xff) as f32 / 255.;
  let g = ((hex >> 8) & 0xff) as f32 / 255.;
  let b = (hex & 0xff) as f32 / 255.;
  0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Encre lisible sur un aplat d'accent.
fn ink_on(hex: u32) -> Rgba {
  if luminance(hex) > 0.62 {
    hex_color(0x111114)
  } else {
    hex_color(0xffffff)
  }
}

impl ThemeDef {
  pub fn accent(&self, dark: bool) -> u32 {
    if dark {
      self.dark_accent
    } else {
      self.light_accent
    }
  }

  pub fn palette(&self, dark: bool) -> ThemePalette {
    let accent = self.accent(dark);
    if self.glass {
      return glass_palette(dark, accent);
    }
    if dark {
      let canvas = self
        .dark_canvas
        .unwrap_or_else(|| mix(0x060608, accent, 0.035));
      let surface = self
        .dark_surface
        .unwrap_or_else(|| mix(0x141417, accent, 0.045));
      let panel = mix(surface, accent, 0.10);
      ThemePalette {
        dark,
        canvas: hex_color(canvas),
        surface: hex_color(surface),
        panel: hex_color(panel),
        foreground: hex_color(0xf5f5f7),
        muted: Rgba {
          a: 0.48,
          ..hex_color(0xffffff)
        },
        accent: hex_color(accent),
        accent_ink: ink_on(accent),
        accent_soft: Rgba {
          a: 0.18,
          ..hex_color(accent)
        },
        selection: Rgba {
          a: 0.24,
          ..hex_color(accent)
        },
        hover: rgba(0xffffff12),
        line: rgba(0xffffff1c),
        danger: hex_color(0xff453a),
        warning: hex_color(0xffb020),
        glass: false,
      }
    } else {
      let canvas = self
        .light_canvas
        .unwrap_or_else(|| mix(0xe9e7e2, accent, 0.07));
      let surface = self
        .light_surface
        .unwrap_or_else(|| mix(0xfbfbf9, accent, 0.025));
      let panel = mix(surface, accent, 0.06);
      let accent_deep = mix(accent, 0x000000, 0.22);
      ThemePalette {
        dark,
        canvas: hex_color(canvas),
        surface: hex_color(surface),
        panel: hex_color(panel),
        foreground: hex_color(0x18181b),
        muted: Rgba {
          a: 0.52,
          ..hex_color(0x000000)
        },
        accent: hex_color(accent_deep),
        accent_ink: ink_on(accent_deep),
        accent_soft: Rgba {
          a: 0.14,
          ..hex_color(accent)
        },
        selection: Rgba {
          a: 0.18,
          ..hex_color(accent)
        },
        hover: rgba(0x0000000f),
        line: rgba(0x0000001a),
        danger: hex_color(0xd92d20),
        warning: hex_color(0xb54708),
        glass: false,
      }
    }
  }
}

fn glass_palette(dark: bool, accent: u32) -> ThemePalette {
  if dark {
    ThemePalette {
      dark,
      canvas: hex_color(0x04070d),
      surface: rgba(0x9bd8ff14),
      panel: rgba(0x8fd0ff1a),
      foreground: hex_color(0xf2f8ff),
      muted: rgba(0xd6ecff99),
      accent: hex_color(accent),
      accent_ink: ink_on(accent),
      accent_soft: rgba(0x7dd3fc33),
      selection: rgba(0x7dd3fc3d),
      hover: rgba(0x9bd8ff1f),
      line: rgba(0xcfeaff33),
      danger: hex_color(0xff5d73),
      warning: hex_color(0xffc857),
      glass: true,
    }
  } else {
    let deep = mix(accent, 0x0b3a55, 0.35);
    ThemePalette {
      dark,
      canvas: hex_color(0xdcebf5),
      surface: rgba(0xffffffa6),
      panel: rgba(0xffffffbf),
      foreground: hex_color(0x0b1c2b),
      muted: rgba(0x0b1c2b99),
      accent: hex_color(deep),
      accent_ink: ink_on(deep),
      accent_soft: rgba(0x38bdf833),
      selection: rgba(0x38bdf840),
      hover: rgba(0xffffffcc),
      line: rgba(0x0b1c2b22),
      danger: hex_color(0xd92d20),
      warning: hex_color(0xb54708),
      glass: true,
    }
  }
}

pub fn builtin_themes() -> Vec<ThemeDef> {
  let theme =
    |id: &str, name: &str, description: &str, dark_accent: u32, light_accent: u32| ThemeDef {
      id: id.into(),
      name: name.into(),
      description: description.into(),
      author: "Liner".into(),
      dark_accent,
      light_accent,
      dark_canvas: None,
      dark_surface: None,
      light_canvas: None,
      light_surface: None,
      builtin: true,
      source: "builtin".into(),
      glass: false,
    };
  let mut glass = theme(
    "liquid-glass",
    "Liquid Glass",
    "Thème expérimental : panneaux translucides, reflets glacés et accents cyan.",
    0x7dd3fc,
    0x0ea5e9,
  );
  glass.glass = true;
  vec![
    theme(
      "obsidienne",
      "Obsidienne",
      "Noir profond et corail Liner. Le thème par défaut.",
      0xff6a3d,
      0xc2410c,
    ),
    theme(
      "aurore",
      "Aurore boréale",
      "Violet électrique et vert menthe sur nuit polaire.",
      0x6d8bff,
      0x4f46e5,
    ),
    theme(
      "ambre",
      "Ambre",
      "Brun chaud, laiton et lumière de lampe.",
      0xf2a03d,
      0xb45309,
    ),
    theme(
      "roseau",
      "Roseau",
      "Prune nocturne et rose poudré.",
      0xf472b6,
      0xbe185d,
    ),
    theme(
      "foret",
      "Forêt",
      "Vert sapin et menthe sauvage.",
      0x34d399,
      0x047857,
    ),
    theme(
      "ocean",
      "Océan",
      "Bleu abyssal et turquoise.",
      0x38bdf8,
      0x0369a1,
    ),
    theme(
      "papier",
      "Papier de riz",
      "Encre sépia sur papier chaud, pensé pour les yeux fatigués.",
      0xd9834f,
      0xb4552d,
    ),
    theme(
      "givre",
      "Givre",
      "Blanc bleuté et cobalt.",
      0x93c5fd,
      0x1d4ed8,
    ),
    theme(
      "monochrome",
      "Monochrome",
      "Noir, blanc, rien d'autre.",
      0xffffff,
      0x111111,
    ),
    glass,
  ]
}

pub fn default_palette(appearance: WindowAppearance) -> ThemePalette {
  let dark = matches!(
    appearance,
    WindowAppearance::Dark | WindowAppearance::VibrantDark
  );
  if dark {
    ThemePalette {
      dark,
      canvas: rgb(0x000000),
      surface: rgb(0x141414),
      panel: rgb(0x1a1a1a),
      foreground: rgb(0xffffff),
      muted: rgba(0xffffff73),
      accent: rgb(0xffffff),
      accent_ink: rgb(0x0a0a0a),
      accent_soft: rgba(0xffffff1a),
      selection: rgba(0xffffff1a),
      hover: rgba(0xffffff10),
      line: rgba(0xffffff24),
      danger: rgb(0xff453a),
      warning: rgb(0xffb020),
      glass: false,
    }
  } else {
    ThemePalette {
      dark,
      canvas: rgb(0xe4e4e7),
      surface: rgb(0xffffff),
      panel: rgb(0xf5f5f7),
      foreground: rgb(0x18181b),
      muted: rgba(0x00000073),
      accent: rgb(0x111111),
      accent_ink: rgb(0xffffff),
      accent_soft: rgba(0x0000001a),
      selection: rgba(0x0000001a),
      hover: rgba(0x0000000f),
      line: rgba(0x00000024),
      danger: rgb(0xff3b30),
      warning: rgb(0xb54708),
      glass: false,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn builtin_themes_have_unique_ids_and_readable_accents() {
    let themes = builtin_themes();
    assert!(themes.len() >= 8);
    let mut ids: Vec<_> = themes.iter().map(|t| t.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), themes.len());
    for theme in &themes {
      for dark in [true, false] {
        let palette = theme.palette(dark);
        assert_ne!(palette.accent, palette.foreground);
        assert_eq!(palette.accent_ink.a, 1.);
        assert!(palette.canvas.r.is_finite());
      }
    }
  }

  #[test]
  fn parses_hex_colors() {
    assert_eq!(parse_hex("#ff6a3d"), Some(0xff6a3d));
    assert_eq!(parse_hex("abc"), Some(0xaabbcc));
    assert_eq!(parse_hex("#12345"), None);
  }
}
