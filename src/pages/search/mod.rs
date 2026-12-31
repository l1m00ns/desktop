mod view;

use gpui::{App, Context, Entity, Window, prelude::*};
use gpui_base::input::{InputEvent, InputState};

pub use view::SearchPage;

use crate::features::search::History;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
  #[default]
  All,
  Tracks,
  Artists,
  Albums,
  Playlists,
}

impl Filter {
  pub const ALL: [Self; 5] = [
    Self::All,
    Self::Tracks,
    Self::Artists,
    Self::Albums,
    Self::Playlists,
  ];
}

pub struct SearchState {
  pub input: Entity<InputState>,
  pub query: String,
  pub filter: Filter,
  pub history: History,
  pub focused_once: bool,
}

impl SearchState {
  pub fn new(window: &mut Window, cx: &mut Context<Self>, app_id: &str) -> Self {
    let input = cx.new(|cx| {
      InputState::new(window, cx).placeholder(crate::features::i18n::t("search.placeholder"))
    });
    cx.subscribe(&input, |state: &mut Self, input, event, cx| {
      if let InputEvent::Change = event {
        state.query = input.read(cx).value().to_string();
        cx.notify();
      }
      if let InputEvent::PressEnter { .. } = event {
        let value = input.read(cx).value();
        state.history.submit(&value);
        cx.notify();
      }
    })
    .detach();
    Self {
      input,
      query: String::new(),
      filter: Filter::All,
      history: History::load(app_id),
      focused_once: false,
    }
  }

  pub fn select(&mut self, query: &str, window: &mut Window, cx: &mut App) {
    self.query = query.to_owned();
    self.history.submit(query);
    self.input.update(cx, |input, cx| {
      input.set_value(query.to_owned(), window, cx);
    });
  }
}
