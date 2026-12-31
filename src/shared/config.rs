use std::env;

pub const PRODUCT_NAME: &str = "Hearz";
pub const APP_ID: &str = "app.hearz.desktop";
pub const DEEP_LINK_SCHEME: &str = "hearz";

pub struct Config {
  pub channel: String,
}

impl Config {
  pub fn from_env() -> Self {
    Self::from_lookup(|key| env::var(key).ok())
  }

  fn from_lookup(mut get: impl FnMut(&str) -> Option<String>) -> Self {
    let channel = get("HEARZ_CHANNEL")
      .or_else(|| get("LINER_CHANNEL"))
      .map(|value| value.trim().to_lowercase())
      .filter(|value| !value.is_empty())
      .unwrap_or_else(|| "production".into());
    Self { channel }
  }

  pub fn product_name(&self) -> &'static str {
    if self.channel == "staging" {
      "Hearz Staging"
    } else {
      PRODUCT_NAME
    }
  }

  pub fn app_id(&self) -> &'static str {
    if self.channel == "staging" {
      "app.hearz.desktop.staging"
    } else {
      APP_ID
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn production_defaults_match_hearz() {
    let config = Config::from_lookup(|_| None);
    assert_eq!(config.channel, "production");
    assert_eq!(config.product_name(), "Hearz");
    assert_eq!(config.app_id(), "app.hearz.desktop");
    assert_eq!(DEEP_LINK_SCHEME, "hearz");
  }

  #[test]
  fn staging_uses_its_own_identity() {
    let config = Config::from_lookup(|key| match key {
      "HEARZ_CHANNEL" => Some("staging".into()),
      _ => None,
    });
    assert_eq!(config.product_name(), "Hearz Staging");
    assert_eq!(config.app_id(), "app.hearz.desktop.staging");
  }
}
