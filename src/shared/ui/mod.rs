mod assets;
pub mod lyrics;
mod spinner;
mod thumbnail;

pub use assets::Assets;
pub use spinner::spinner;
pub use thumbnail::thumbnail;

use std::borrow::Cow;

use gpui::{App, Rgba, WindowAppearance};

pub const FRAME_INSET: f32 = 6.;
pub const SIDEBAR_WIDTH: f32 = 56.;
pub const WAVE_FONT_FAMILY: &str = "Roboto Flex Wave";
pub const UI_FONT: &str = "Inter";
pub const DISPLAY_FONT: &str = "Inter Display";

pub fn register_fonts(cx: &mut App) {
  let _ = cx.text_system().add_fonts(vec![
    Cow::Borrowed(assets::WAVE_FONT_BYTES),
    Cow::Borrowed(include_bytes!(
      "../../../assets/fonts/RobotoFlex-HomeLead.ttf"
    )),
    Cow::Borrowed(include_bytes!(
      "../../../assets/fonts/RobotoFlex-HomeAccent.ttf"
    )),
    Cow::Borrowed(include_bytes!(
      "../../../assets/fonts/RobotoFlex-MixLabel.ttf"
    )),
    Cow::Borrowed(include_bytes!(
      "../../../assets/fonts/RobotoFlex-MixNumber.ttf"
    )),
    Cow::Borrowed(include_bytes!(
      "../../../assets/fonts/inter/Inter-Regular.ttf"
    )),
    Cow::Borrowed(include_bytes!(
      "../../../assets/fonts/inter/Inter-Medium.ttf"
    )),
    Cow::Borrowed(include_bytes!(
      "../../../assets/fonts/inter/Inter-SemiBold.ttf"
    )),
    Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/Inter-Bold.ttf")),
    Cow::Borrowed(include_bytes!(
      "../../../assets/fonts/inter/InterDisplay-SemiBold.ttf"
    )),
    Cow::Borrowed(include_bytes!(
      "../../../assets/fonts/inter/InterDisplay-Bold.ttf"
    )),
  ]);
  lyrics::register_fonts(cx);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccentTones {
  pub fill: Rgba,
  pub text: Rgba,
  pub ink: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageContext {
  pub show_cached: bool,
  pub appearance: WindowAppearance,
  pub accent: AccentTones,
}

impl PageContext {
  pub fn dark(self) -> bool {
    matches!(
      self.appearance,
      WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
  }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreference {
  #[default]
  System,
  Light,
  Dark,
}

impl ThemePreference {
  pub fn resolve(self, appearance: WindowAppearance) -> WindowAppearance {
    match self {
      Self::System => appearance,
      Self::Light => WindowAppearance::Light,
      Self::Dark => WindowAppearance::Dark,
    }
  }
}

pub struct WindowColors {
  pub canvas: Rgba,
  pub panel: Rgba,
  pub foreground: Rgba,
  pub hover: Rgba,
  pub selected: Rgba,
  pub line: Rgba,
}

pub fn window_colors(appearance: WindowAppearance) -> WindowColors {
  let palette = crate::features::liner::runtime().palette(appearance);
  WindowColors {
    canvas: palette.canvas,
    panel: palette.panel,
    foreground: palette.foreground,
    hover: palette.hover,
    selected: palette.selection,
    line: palette.line,
  }
}
