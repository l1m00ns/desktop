use gpui::{Context, Div, Window, div, prelude::*, px};

use super::Settings;

// leave the system output device alone in the preview
pub(super) struct PlaybackState {
  autoplay: bool,
  double_click: usize,
  context: usize,
  output: usize,
  pause: bool,
}

impl Default for PlaybackState {
  fn default() -> Self {
    Self {
      autoplay: true,
      double_click: 0,
      context: 0,
      output: 0,
      pause: true,
    }
  }
}

const ACTIONS: &[&str] = &["Lire immédiatement", "Lire ensuite", "Ajouter à la file"];
const CONTEXTS: &[&str] = &["Reprendre la dernière file", "Démarrer à vide"];
const OUTPUTS: &[&str] = &["Sortie système", "Enceintes", "Casque"];

#[derive(Clone, Copy)]
enum Control {
  Autoplay,
  DoubleClick,
  Context,
  Output,
  Pause,
}

const ROWS: &[(Control, &str, &str)] = &[
  (
    Control::Autoplay,
    "Lecture auto de morceaux similaires",
    "Ajoute automatiquement des morceaux similaires à la fin de la file.",
  ),
  (
    Control::DoubleClick,
    "Double-clic sur un morceau",
    "Action effectuée lors d'un double-clic sur un morceau.",
  ),
  (
    Control::Context,
    "Contexte de lecture par défaut",
    "Restaure la dernière file au démarrage ou démarre à vide.",
  ),
  (
    Control::Output,
    "Périphérique de sortie audio",
    "Choisissez où Hearz diffuse le son.",
  ),
  (
    Control::Pause,
    "Pause au changement de périphérique",
    "Met la lecture en pause quand le périphérique de sortie change.",
  ),
];

fn rows(query: &str) -> impl Iterator<Item = (Control, &'static str, &'static str)> + '_ {
  ROWS.iter().copied().filter(move |(_, title, description)| {
    title.to_lowercase().contains(query) || description.to_lowercase().contains(query)
  })
}

pub(super) fn matches_query(query: &str) -> bool {
  rows(query).next().is_some()
}

impl Settings {
  pub(super) fn playback(&self, query: &str, window: &mut Window, cx: &mut Context<Self>) -> Div {
    let state = &self.playback_state;
    let mut visible = rows(query).peekable();
    let empty = visible.peek().is_none();
    let mut card = div()
      .flex()
      .flex_col()
      .py(px(4.))
      .bg(self.colors.fill)
      .rounded(px(12.));

    for (control, title, description) in visible {
      let element = match control {
        Control::Autoplay => self
          .setting_switch(title, state.autoplay, true, window, cx, move |view, cx| {
            view.playback_state.autoplay = !view.playback_state.autoplay;
            cx.notify();
          })
          .into_any_element(),
        Control::DoubleClick => self
          .setting_segments(
            title,
            ACTIONS,
            state.double_click,
            true,
            window,
            cx,
            |view, index, cx| {
              view.playback_state.double_click = index;
              cx.notify();
            },
          )
          .into_any_element(),
        Control::Context => self
          .setting_segments(
            title,
            CONTEXTS,
            state.context,
            true,
            window,
            cx,
            |view, index, cx| {
              view.playback_state.context = index;
              cx.notify();
            },
          )
          .into_any_element(),
        Control::Output => self
          .menu_select(
            title,
            OUTPUTS,
            state.output,
            180.,
            true,
            window,
            cx,
            |view, index, cx| {
              view.playback_state.output = index;
              cx.notify();
            },
          )
          .into_any_element(),
        Control::Pause => self
          .setting_switch(title, state.pause, true, window, cx, move |view, cx| {
            view.playback_state.pause = !view.playback_state.pause;
            cx.notify();
          })
          .into_any_element(),
      };
      card = card.child(self.setting_row(title, description.into(), None, element, window, cx));
    }

    div().flex_1().min_h_0().child(
      div()
        .id("playback-scroll")
        .size_full()
        .map(|list| self.bind_body_scroll(list, cx.entity_id()))
        .px(px(20.))
        .pt(px(2.))
        .pb(px(20.))
        .when(!empty, |list| list.child(card))
        .when(empty, |list| {
          list.child(
            div()
              .text_color(self.colors.muted)
              .child("Aucun résultat"),
          )
        }),
    )
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn playback_preview_matches_player_defaults() {
    let state = PlaybackState::default();
    assert!(state.autoplay && state.pause);
    assert_eq!(ACTIONS[state.double_click], "Lire immédiatement");
    assert_eq!(CONTEXTS[state.context], "Reprendre la dernière file");
    assert_eq!(OUTPUTS[state.output], "Sortie système");
  }

  #[test]
  fn playback_filter_matches_titles_and_descriptions() {
    assert_eq!(rows("").count(), 5);
    assert_eq!(rows("périphérique").count(), 2);
    assert_eq!(
      rows("démarrage").next().unwrap().1,
      "Contexte de lecture par défaut"
    );
    assert!(!matches_query("downloads"));
  }
}
