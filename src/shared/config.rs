use std::env;

pub const PRODUCT_NAME: &str = "Liner";
pub const APP_ID: &str = "com.hkamori.liner";
pub const DEEP_LINK_SCHEME: &str = "liner";

pub struct Config {
  pub channel: String,
}

impl Config {
  pub fn from_env() -> Self {
    Self::from_lookup(|key| env::var(key).ok())
  }

  fn from_lookup(mut get: impl FnMut(&str) -> Option<String>) -> Self {
    let channel = get("LINER_CHANNEL")
      .map(|value| value.trim().to_lowercase())
      .filter(|value| !value.is_empty())
      .unwrap_or_else(|| "production".into());
    Self { channel }
  }

  pub fn product_name(&self) -> &'static str {
    if self.channel == "staging" {
      "Liner Staging"
    } else {
      PRODUCT_NAME
    }
  }

  pub fn app_id(&self) -> &'static str {
    if self.channel == "staging" {
      "com.hkamori.liner.staging"
    } else {
      APP_ID
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn production_defaults_match_liner() {
    let config = Config::from_lookup(|_| None);
    assert_eq!(config.channel, "production");
    assert_eq!(config.product_name(), "Liner");
    assert_eq!(config.app_id(), "com.hkamori.liner");
    assert_eq!(DEEP_LINK_SCHEME, "liner");
  }

  #[test]
  fn staging_uses_its_own_identity() {
    let config = Config::from_lookup(|key| match key {
      "LINER_CHANNEL" => Some("staging".into()),
      _ => None,
    });
    assert_eq!(config.product_name(), "Liner Staging");
    assert_eq!(config.app_id(), "com.hkamori.liner.staging");
  }
}
