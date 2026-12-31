//! Guide de bienvenue Liner : langue, thème, goûts musicaux, résumé.

use gpui::{
  Context, Div, Entity, FontWeight, IntoElement, Render, Role, SharedString, Window, div,
  prelude::*, px, rgba, svg,
};

use crate::features::{
  i18n::{self, GENRES, Language, t},
  liner::{self, ThemeDef},
};

const STEPS: usize = 4;

pub(super) struct Onboarding {
  step: usize,
  genres: Vec<String>,
  was_done: bool,
}

impl Onboarding {
  pub(super) fn new(_cx: &mut Context<Self>) -> Self {
    let prefs = liner::runtime().prefs();
    Self {
      step: 0,
      genres: prefs.favorite_genres.clone(),
      was_done: prefs.onboarding_done,
    }
  }

  /// Re-synchronise l'ouverture avec les préférences (relance depuis les réglages).
  pub(super) fn sync(&mut self, cx: &mut Context<Self>) {
    let prefs = liner::runtime().prefs();
    if prefs.onboarding_done != self.was_done {
      self.was_done = prefs.onboarding_done;
      if !prefs.onboarding_done {
        self.step = 0;
        self.genres = prefs.favorite_genres.clone();
      }
      cx.notify();
    }
  }

  fn finish(&mut self, cx: &mut Context<Self>) {
    let genres = self.genres.clone();
    liner::runtime().update_prefs(|p| {
      p.onboarding_done = true;
      p.favorite_genres = genres;
    });
    cx.refresh_windows();
    cx.notify();
  }

  fn next(&mut self, cx: &mut Context<Self>) {
    if self.step + 1 >= STEPS {
      self.finish(cx);
    } else {
      self.step += 1;
      cx.notify();
    }
  }

  fn back(&mut self, cx: &mut Context<Self>) {
    if self.step > 0 {
      self.step -= 1;
      cx.notify();
    }
  }

  fn pick_language(&mut self, language: Language, cx: &mut Context<Self>) {
    liner::runtime().update_prefs(|p| p.language = language.code().to_string());
    cx.refresh_windows();
    cx.notify();
  }

  fn pick_theme(&mut self, id: String, cx: &mut Context<Self>) {
    liner::runtime().update_prefs(|p| p.theme_id = id);
    cx.refresh_windows();
    cx.notify();
  }

  fn toggle_genre(&mut self, id: &str, cx: &mut Context<Self>) {
    if let Some(index) = self.genres.iter().position(|g| g == id) {
      self.genres.remove(index);
    } else {
      self.genres.push(id.to_string());
    }
    let genres = self.genres.clone();
    liner::runtime().update_prefs(|p| p.favorite_genres = genres);
    cx.notify();
  }
}

struct Look {
  panel: gpui::Rgba,
  surface: gpui::Rgba,
  foreground: gpui::Rgba,
  muted: gpui::Rgba,
  accent: gpui::Rgba,
  accent_ink: gpui::Rgba,
  line: gpui::Rgba,
  hover: gpui::Rgba,
  dark: bool,
}

impl Look {
  fn from_appearance(appearance: gpui::WindowAppearance) -> Self {
    let palette = liner::runtime().palette(appearance);
    Self {
      panel: palette.panel,
      surface: palette.surface,
      foreground: palette.foreground,
      muted: palette.muted,
      accent: palette.accent,
      accent_ink: palette.accent_ink,
      line: palette.line,
      hover: palette.hover,
      dark: palette.dark,
    }
  }
}

fn step_key(step: usize) -> &'static str {
  match step {
    0 => "onboard.step_language",
    1 => "onboard.step_theme",
    2 => "onboard.step_tastes",
    _ => "onboard.step_ready",
  }
}

fn title_key(step: usize) -> &'static str {
  match step {
    0 => "onboard.language_title",
    1 => "onboard.theme_title",
    2 => "onboard.tastes_title",
    _ => "onboard.ready_title",
  }
}

fn desc_key(step: usize) -> &'static str {
  match step {
    0 => "onboard.language_desc",
    1 => "onboard.theme_desc",
    2 => "onboard.tastes_desc",
    _ => "onboard.ready_desc",
  }
}

impl Render for Onboarding {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let prefs = liner::runtime().prefs();
    if prefs.onboarding_done {
      return div().into_any_element();
    }
    let appearance = window.appearance();
    let look = Look::from_appearance(appearance);
    let lang = i18n::current();

    let header = div()
      .flex()
      .items_center()
      .justify_between()
      .child(
        div()
          .flex()
          .items_center()
          .gap(px(10.))
          .child(
            div()
              .size(px(30.))
              .rounded(px(9.))
              .bg(look.surface)
              .border_1()
              .border_color(look.line)
              .flex()
              .items_center()
              .justify_center()
              .child(
                svg()
                  .path("brand/liner-mark.svg")
                  .size(px(16.))
                  .text_color(look.accent),
              ),
          )
          .child(
            div()
              .text_size(px(13.))
              .font_weight(FontWeight::SEMIBOLD)
              .text_color(look.foreground)
              .child(t("onboard.welcome")),
          ),
      )
      .child(
        div()
          .text_size(px(12.))
          .text_color(look.muted)
          .child(format!("{} / {STEPS}", self.step + 1)),
      );

    let progress = div().flex().gap(px(6.)).children((0..STEPS).map(|index| {
      div()
        .h(px(3.))
        .rounded_full()
        .flex_1()
        .bg(if index <= self.step {
          look.accent
        } else {
          look.line
        })
    }));

    let handle = cx.entity();
    let body: Div = match self.step {
      0 => self.language_step(&look, lang, &handle),
      1 => self.theme_step(&look, &prefs.theme_id, &handle),
      2 => self.tastes_step(&look, &handle),
      _ => self.ready_step(&look, &prefs.theme_id, &prefs.language),
    };

    let step_label = div()
      .px(px(10.))
      .py(px(4.))
      .rounded(px(999.))
      .bg(look.surface)
      .border_1()
      .border_color(look.line)
      .text_size(px(11.))
      .font_weight(FontWeight::MEDIUM)
      .text_color(look.muted)
      .child(t(step_key(self.step)));

    let heading = div()
      .flex()
      .flex_col()
      .gap(px(6.))
      .items_start()
      .child(step_label)
      .child(
        div()
          .font_family(crate::shared::ui::DISPLAY_FONT)
          .text_size(px(28.))
          .line_height(px(34.))
          .font_weight(FontWeight::BOLD)
          .text_color(look.foreground)
          .child(t(title_key(self.step))),
      )
      .child(
        div()
          .text_size(px(13.))
          .line_height(px(19.))
          .text_color(look.muted)
          .child(t(desc_key(self.step))),
      );

    let skip = div()
      .id("onboard-skip")
      .role(Role::Button)
      .tab_index(0)
      .cursor_pointer()
      .text_size(px(13.))
      .text_color(look.muted)
      .hover(|style| style.text_color(look.foreground))
      .on_click(cx.listener(|this, _, _, cx| this.finish(cx)))
      .child(t("common.skip"));

    let back = div()
      .id("onboard-back")
      .role(Role::Button)
      .tab_index(0)
      .cursor_pointer()
      .h(px(40.))
      .px(px(18.))
      .rounded(px(11.))
      .flex()
      .items_center()
      .text_size(px(13.))
      .font_weight(FontWeight::MEDIUM)
      .text_color(look.foreground)
      .bg(look.surface)
      .border_1()
      .border_color(look.line)
      .hover(|style| style.bg(look.hover))
      .on_click(cx.listener(|this, _, _, cx| this.back(cx)))
      .child(t("common.back"));

    let primary_label: SharedString = if self.step + 1 >= STEPS {
      t("onboard.start").into()
    } else {
      t("common.next").into()
    };
    let primary = div()
      .id("onboard-next")
      .role(Role::Button)
      .tab_index(0)
      .cursor_pointer()
      .h(px(40.))
      .px(px(22.))
      .rounded(px(11.))
      .flex()
      .items_center()
      .text_size(px(13.))
      .font_weight(FontWeight::SEMIBOLD)
      .bg(look.accent)
      .text_color(look.accent_ink)
      .hover(|style| style.opacity(0.88))
      .on_click(cx.listener(|this, _, _, cx| this.next(cx)))
      .child(primary_label);

    let footer = div()
      .flex()
      .items_center()
      .gap(px(10.))
      .pt(px(4.))
      .when(self.step + 1 < STEPS, |row| row.child(skip))
      .child(div().flex_1())
      .when(self.step > 0, |row| row.child(back))
      .child(primary);

    let card = div()
      .font_family(crate::shared::ui::UI_FONT)
      .w(px(620.))
      .max_w(px(620.))
      .rounded(px(24.))
      .bg(look.panel)
      .border_1()
      .border_color(look.line)
      .p(px(26.))
      .flex()
      .flex_col()
      .gap(px(18.))
      .child(header)
      .child(progress)
      .child(heading)
      .child(body)
      .child(footer);

    let backdrop = if look.dark {
      rgba(0x020306f2)
    } else {
      rgba(0xe4e9f0f2)
    };

    div()
      .id("onboarding")
      .absolute()
      .inset_0()
      .occlude()
      .flex()
      .items_center()
      .justify_center()
      .bg(backdrop)
      .track_focus(&cx.focus_handle())
      .child(card)
      .into_any_element()
  }
}

impl Onboarding {
  fn language_step(&self, look: &Look, lang: Language, handle: &Entity<Self>) -> Div {
    let detected = Language::detect_system();
    let mut grid = div().flex().flex_wrap().gap(px(8.));
    for language in Language::ALL {
      let selected = language == lang;
      let handle = handle.clone();
      let chip = div()
        .id(format!("onboard-lang-{}", language.code()))
        .role(Role::Button)
        .tab_index(0)
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .h(px(40.))
        .px(px(12.))
        .w(px(180.))
        .rounded(px(11.))
        .border_1()
        .border_color(if selected { look.accent } else { look.line })
        .bg(if selected {
          look.surface
        } else {
          rgba(0x00000000)
        })
        .hover(|style| style.bg(look.hover))
        .on_click(move |_, _, cx| {
          handle.update(cx, |this, cx| this.pick_language(language, cx));
        })
        .child(
          div()
            .text_size(px(13.))
            .font_weight(if selected {
              FontWeight::SEMIBOLD
            } else {
              FontWeight::MEDIUM
            })
            .text_color(look.foreground)
            .child(language.native_name()),
        )
        .when(selected, |chip| {
          chip.child(div().size(px(7.)).rounded_full().bg(look.accent))
        });
      grid = grid.child(chip);
    }
    let _ = detected;
    let out = div().flex().flex_col().gap(px(10.)).child(grid).child(
      div()
        .text_size(px(12.))
        .text_color(look.muted)
        .child(format!(
          "{} : {}",
          t("onboard.detected"),
          Language::detect_system().native_name()
        )),
    );
    div().child(
      div()
        .id("onboard-lang-scroll")
        .max_h(px(260.))
        .overflow_y_scroll()
        .child(out),
    )
  }

  fn theme_step(&self, look: &Look, selected_id: &str, handle: &Entity<Self>) -> Div {
    let themes = liner::runtime().theme_defs();
    let mut grid = div().flex().flex_wrap().gap(px(10.));
    for theme in themes {
      let selected = theme.id == selected_id;
      grid = grid.child(theme_card(theme, selected, look, handle));
    }
    div().child(
      div()
        .id("onboard-theme-scroll")
        .flex()
        .flex_col()
        .gap(px(6.))
        .max_h(px(260.))
        .overflow_y_scroll()
        .child(grid),
    )
  }

  fn tastes_step(&self, look: &Look, handle: &Entity<Self>) -> Div {
    let mut grid = div().flex().flex_wrap().gap(px(8.));
    for id in GENRES {
      let selected = self.genres.iter().any(|g| g == id);
      let handle = handle.clone();
      grid = grid.child(
        div()
          .id(format!("onboard-genre-{id}"))
          .role(Role::Button)
          .aria_selected(selected)
          .tab_index(0)
          .cursor_pointer()
          .h(px(38.))
          .px(px(16.))
          .rounded_full()
          .flex()
          .items_center()
          .text_size(px(13.))
          .font_weight(FontWeight::MEDIUM)
          .when(selected, |chip| {
            chip.bg(look.accent).text_color(look.accent_ink)
          })
          .when(!selected, |chip| {
            chip
              .bg(look.surface)
              .text_color(look.foreground)
              .border_1()
              .border_color(look.line)
          })
          .hover(|style| style.opacity(0.86))
          .on_click(move |_, _, cx| {
            handle.update(cx, |this, cx| this.toggle_genre(id, cx));
          })
          .child(i18n::genre_label(id)),
      );
    }
    div().flex().flex_col().gap(px(10.)).child(grid).child(
      div()
        .text_size(px(12.))
        .text_color(look.muted)
        .child(format!(
          "{} {}",
          self.genres.len(),
          t("onboard.genres_selected")
        )),
    )
  }

  fn ready_step(&self, look: &Look, theme_id: &str, language: &str) -> Div {
    let theme_name = liner::runtime()
      .theme_defs()
      .into_iter()
      .find(|theme| theme.id == theme_id)
      .map(|theme| theme.name)
      .unwrap_or_else(|| "Obsidienne".to_string());
    let lang = Language::from_code(language).unwrap_or_else(Language::detect_system);
    let picked: Vec<&'static str> = GENRES
      .iter()
      .copied()
      .filter(|id| self.genres.iter().any(|g| g == id))
      .map(i18n::genre_label)
      .collect();
    let tastes = if picked.is_empty() {
      "—".to_string()
    } else {
      picked.join(", ")
    };

    let row = |label: &'static str, value: String| {
      div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .px(px(14.))
        .py(px(11.))
        .rounded(px(12.))
        .bg(look.surface)
        .border_1()
        .border_color(look.line)
        .child(div().text_size(px(12.)).text_color(look.muted).child(label))
        .child(
          div()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(look.foreground)
            .child(value),
        )
    };

    div()
      .flex()
      .flex_col()
      .gap(px(8.))
      .child(row(
        t("onboard.summary_language"),
        lang.native_name().to_string(),
      ))
      .child(row(t("onboard.summary_theme"), theme_name))
      .child(row(t("onboard.summary_tastes"), tastes))
  }
}

fn theme_card(
  theme: ThemeDef,
  selected: bool,
  look: &Look,
  handle: &Entity<Onboarding>,
) -> impl IntoElement {
  let dark = theme.palette(true);
  let light = theme.palette(false);
  let _ = look;
  let is_glass = theme.glass;
  let id = theme.id.clone();
  let handle = handle.clone();
  div()
    .id(format!("onboard-theme-{}", theme.id))
    .role(Role::Button)
    .aria_selected(selected)
    .tab_index(0)
    .cursor_pointer()
    .w(px(278.))
    .rounded(px(14.))
    .p(px(12.))
    .flex()
    .flex_col()
    .gap(px(10.))
    .bg(dark.surface)
    .border_1()
    .border_color(if selected { dark.accent } else { light.line })
    .hover(|style| style.opacity(0.9))
    .on_click(move |_, _, cx| {
      let id = id.clone();
      handle.update(cx, |this, cx| this.pick_theme(id, cx));
    })
    .child(
      div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(
          div()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(8.))
            .bg(dark.canvas)
            .child(div().size(px(16.)).rounded(px(5.)).bg(dark.accent))
            .child(
              div()
                .w(px(64.))
                .h(px(6.))
                .rounded_full()
                .bg(dark.foreground),
            )
            .child(div().w(px(24.)).h(px(6.)).rounded_full().bg(dark.muted)),
        )
        .child(
          div()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(8.))
            .bg(light.canvas)
            .child(div().size(px(16.)).rounded(px(5.)).bg(light.accent))
            .child(
              div()
                .w(px(64.))
                .h(px(6.))
                .rounded_full()
                .bg(light.foreground),
            )
            .child(div().w(px(24.)).h(px(6.)).rounded_full().bg(light.muted)),
        ),
    )
    .child(
      div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .child(
          div()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(dark.foreground)
            .child(theme.name),
        )
        .when(is_glass, |row| {
          row.child(
            div()
              .px(px(7.))
              .py(px(2.))
              .rounded(px(999.))
              .bg(dark.accent_soft)
              .text_color(dark.accent)
              .text_size(px(10.))
              .font_weight(FontWeight::SEMIBOLD)
              .child(t("glass.badge")),
          )
        })
        .when(selected, |row| {
          row.child(div().size(px(8.)).rounded_full().bg(dark.accent))
        }),
    )
    .child(
      div()
        .text_size(px(11.))
        .line_height(px(15.))
        .text_color(dark.muted)
        .child(theme.description),
    )
}
