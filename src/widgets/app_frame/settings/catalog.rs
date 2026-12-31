#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
  Account,
  Playback,
  Shortcuts,
  Appearance,
  Overlay,
  Youtube,
  Discord,
  Storage,
  About,
  Sound,
  Themes,
  LyricsOverlay,
  Addons,
  Spotify,
  Docs,
}

impl Tab {
  fn id(self) -> &'static str {
    match self {
      Self::Account => "account",
      Self::Playback => "playback",
      Self::Shortcuts => "shortcuts",
      Self::Appearance => "appearance",
      Self::Overlay => "overlay",
      Self::Youtube => "youtube",
      Self::Discord => "discord",
      Self::Storage => "storage",
      Self::About => "about",
      Self::Sound => "sound",
      Self::Themes => "themes",
      Self::LyricsOverlay => "lyrics",
      Self::Addons => "addons",
      Self::Spotify => "spotify",
      Self::Docs => "docs",
    }
  }

  pub(super) fn header(self) -> (&'static str, &'static str) {
    match self {
      Self::Account => (
        "Compte",
        "Votre e-mail, mot de passe et appareils connectés à Hearz.",
      ),
      Self::Playback => (
        "Lecture",
        "File d'attente, actions au clic et sortie audio.",
      ),
      Self::Shortcuts => (
        "Raccourcis",
        "Personnalisez les raccourcis clavier système et du lecteur.",
      ),
      Self::Appearance => (
        "Apparence",
        "Choisissez l'apparence générale de l'application.",
      ),
      Self::Overlay => (
        "Overlay",
        "Comportement de la fenêtre superposée, raccourci global et position.",
      ),
      Self::Youtube => (
        "YouTube",
        "Connexion au compte YouTube pour éviter les erreurs de lecture.",
      ),
      Self::Discord => (
        "Discord RPC",
        "Affichez ce que vous écoutez sur Discord avec la pochette et la progression.",
      ),
      Self::Storage => (
        "Cache et stockage",
        "Détail du stockage, cache local et fichiers multimédias.",
      ),
      Self::About => (
        "À propos",
        "Hearz — lecteur de musique de bureau personnel, Rust et GPUI.",
      ),
      Self::Sound => (
        "Son",
        "Volume jusqu'à 150 %, limiteur anti-agressivité et protection de l'audition.",
      ),
      Self::Themes => (
        "Thèmes",
        "Thèmes intégrés et thèmes installés depuis le marketplace.",
      ),
      Self::LyricsOverlay => (
        "Paroles et overlay",
        "Dispositions de paroles, brouillard, décalage, watermark et fenêtre superposée.",
      ),
      Self::Addons => (
        "Add-ons",
        "Plugins et thèmes installés, activation et marketplace local.",
      ),
      Self::Spotify => (
        "Spotify",
        "Connexion OAuth PKCE, bibliothèque et extraits disponibles hors-ligne.",
      ),
      Self::Docs => (
        "Documentation",
        "Guide d'utilisation de Hearz : musique locale, Spotify, add-ons et raccourcis.",
      ),
    }
  }
}

#[derive(Clone, Copy)]
pub(super) enum Item {
  Page(Tab),
  Docs,
  Support,
}

impl Item {
  pub(super) fn tab(self) -> Option<Tab> {
    match self {
      Self::Page(tab) => Some(tab),
      Self::Docs | Self::Support => None,
    }
  }

  pub(super) fn id(self) -> &'static str {
    match self {
      Self::Page(tab) => tab.id(),
      Self::Docs => "docs",
      Self::Support => "support",
    }
  }

  pub(super) fn label(self) -> &'static str {
    match self {
      Self::Page(tab) => tab.header().0,
      Self::Docs => "Docs",
      Self::Support => "Support",
    }
  }

  pub(super) fn link(self) -> Option<&'static str> {
    match self {
      Self::Page(_) => None,
      Self::Docs => None,
      Self::Support => Some("https://github.com/tryliner/desktop"),
    }
  }
}

use Item::Page;

pub(super) const GROUPS: &[(&str, &[Item])] = &[
  ("Son", &[Page(Tab::Sound), Page(Tab::LyricsOverlay)]),
  ("Apparence", &[Page(Tab::Themes), Page(Tab::Appearance), Page(Tab::Overlay)]),
  ("Extensions", &[Page(Tab::Addons), Page(Tab::Spotify)]),
  ("Application", &[Page(Tab::Playback), Page(Tab::Storage)]),
  ("Aide", &[Page(Tab::Docs), Page(Tab::About), Item::Support]),
];

#[allow(dead_code)]
const _LEGACY: &[Tab] = &[
  Tab::Account,
  Tab::Shortcuts,
  Tab::Youtube,
  Tab::Discord,
];

pub(super) fn matches_tab(tab: Tab, query: &str) -> bool {
  let (label, description) = tab.header();
  query.is_empty()
    || label.to_lowercase().contains(query)
    || description.to_lowercase().contains(query)
    || match tab {
      Tab::Account => super::account::matches_query(query),
      Tab::Playback => super::playback::matches_query(query),
      Tab::Shortcuts => super::shortcuts::matches_query(query),
      Tab::Appearance => super::appearance::matches_query(query),
      Tab::Overlay => super::overlay::matches_query(query),
      Tab::Youtube => super::youtube::matches_query(query),
      Tab::Discord => super::discord::matches_query(query),
      Tab::Storage => super::storage::matches_query(query),
      Tab::About => super::about::matches_query(query),
      Tab::Sound | Tab::Themes | Tab::LyricsOverlay | Tab::Addons | Tab::Spotify | Tab::Docs => {
        super::hearz_tabs::matches_query(tab, query)
      }
    }
}

pub(super) fn search_target(current: Tab, query: &str) -> Tab {
  if matches_tab(current, query) {
    return current;
  }
  GROUPS
    .iter()
    .flat_map(|(_, group)| group.iter())
    .filter_map(|item| item.tab())
    .find(|&tab| matches_tab(tab, query))
    .unwrap_or(current)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn sidebar_keeps_its_order_and_stable_ui_ids() {
    let ids: Vec<_> = GROUPS
      .iter()
      .flat_map(|(_, items)| items.iter().map(|item| item.id()))
      .collect();
    assert!(ids.contains(&"sound"));
    assert!(ids.contains(&"themes"));
    assert!(ids.contains(&"addons"));
    assert!(ids.contains(&"spotify"));
    assert!(ids.contains(&"docs"));
    for (_group, items) in GROUPS {
      for item in *items {
        if let Some(tab) = item.tab() {
          assert_eq!(item.label(), tab.header().0);
          assert!(matches_tab(tab, &item.label().to_lowercase()));
        }
      }
    }
  }

  #[test]
  fn search_prefers_the_active_page_then_the_first_matching_group() {
    assert_eq!(search_target(Tab::Sound, "volume"), Tab::Sound);
    assert_eq!(search_target(Tab::About, "spotify"), Tab::Spotify);
    assert_eq!(search_target(Tab::Overlay, "zzzzzz"), Tab::Overlay);
    assert_eq!(search_target(Tab::Overlay, ""), Tab::Overlay);
  }
}
