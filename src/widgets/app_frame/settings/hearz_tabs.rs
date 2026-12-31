//! Onglets Hearz des réglages : Son, Thèmes, Paroles & Overlay, Add-ons,
//! Spotify et Documentation.

use gpui::{
  Context, Div, FontWeight, Role, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
  rgb, svg,
};

use super::catalog::Tab;

pub(super) fn matches_query(tab: Tab, query: &str) -> bool {
  let keywords: &[&str] = match tab {
    Tab::Sound => &[
      "volume", "limiteur", "oreilles", "gain", "vitesse", "audio", "son",
    ],
    Tab::Themes => &[
      "thème",
      "theme",
      "couleur",
      "palette",
      "obsidienne",
      "aurora",
    ],
    Tab::LyricsOverlay => &[
      "paroles",
      "lyrics",
      "overlay",
      "watermark",
      "brouillard",
      "décalage",
      "disposition",
    ],
    Tab::Addons => &[
      "addon",
      "add-on",
      "plugin",
      "marketplace",
      "extension",
      "thème",
    ],
    Tab::Spotify => &["spotify", "oauth", "streaming", "extraits", "playlist"],
    Tab::Docs => &["documentation", "aide", "guide", "raccourcis", "hors-ligne"],
    _ => &[],
  };
  query.is_empty()
    || keywords
      .iter()
      .any(|k| k.contains(query) || query.contains(k))
}

const KARAOKE_LAYOUTS: [&str; 4] = ["Cinéma", "Épuré", "Karaoké", "Texte"];
const CEILINGS: [&str; 4] = ["75 %", "85 %", "92 %", "100 %"];
const CEILING_VALUES: [f32; 4] = [0.75, 0.85, 0.92, 1.0];
const SPEEDS: [&str; 5] = ["0.75×", "1×", "1.25×", "1.5×", "1.75×"];
const SPEED_VALUES: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 1.75];
const OFFSETS: [&str; 5] = ["-500 ms", "-200 ms", "0", "+200 ms", "+500 ms"];
const OFFSET_VALUES: [f64; 5] = [-500., -200., 0., 200., 500.];
const OPACITIES: [&str; 4] = ["40 %", "60 %", "80 %", "100 %"];
const OPACITY_VALUES: [f32; 4] = [0.4, 0.6, 0.8, 1.0];

impl super::Settings {
  fn hearz_card(&self) -> Div {
    div()
      .flex()
      .flex_col()
      .py(px(4.))
      .bg(self.colors.fill)
      .rounded(px(12.))
  }

  fn hearz_scroll(
    &self,
    id: &'static str,
    children: impl IntoIterator<Item = Div>,
    cx: &mut Context<Self>,
  ) -> Div {
    div().flex_1().min_h_0().child(
      div()
        .id(id)
        .size_full()
        .map(|list| self.bind_body_scroll(list, cx.entity_id()))
        .px(px(20.))
        .pt(px(2.))
        .pb(px(20.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .children(children),
    )
  }

  fn hearz_note(&self, text: impl Into<String>) -> Div {
    div()
      .text_size(px(12.))
      .line_height(px(17.))
      .text_color(self.colors.secondary)
      .child(text.into())
  }

  fn hearz_row(
    &self,
    title: impl Into<String>,
    description: impl Into<String>,
    control: impl IntoElement,
  ) -> Div {
    let colors = self.colors;
    div()
      .w_full()
      .flex()
      .flex_shrink_0()
      .items_center()
      .gap(px(14.))
      .px(px(16.))
      .py(px(10.))
      .child(
        div()
          .flex_1()
          .min_w_0()
          .flex()
          .flex_col()
          .gap(px(3.))
          .child(
            div()
              .text_size(px(14.))
              .line_height(px(18.))
              .font_weight(FontWeight::MEDIUM)
              .text_color(colors.primary)
              .child(title.into()),
          )
          .child(
            div()
              .max_w(px(420.))
              .text_size(px(12.))
              .line_height(px(17.))
              .text_color(colors.muted)
              .child(description.into()),
          ),
      )
      .child(control)
  }

  fn hearz_button(
    &self,
    id: &'static str,
    label: impl Into<String>,
    primary: bool,
    action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    cx: &mut Context<Self>,
  ) -> gpui::Stateful<Div> {
    let colors = self.colors;
    div()
      .id(id)
      .role(Role::Button)
      .tab_index(0)
      .cursor_pointer()
      .h(px(30.))
      .px(px(12.))
      .rounded(px(8.))
      .flex()
      .items_center()
      .text_size(px(12.))
      .font_weight(FontWeight::MEDIUM)
      .when(primary, |b| {
        b.bg(colors.accent.fill).text_color(colors.accent.ink)
      })
      .when(!primary, |b| b.bg(colors.hover).text_color(colors.primary))
      .hover(|style| style.opacity(0.86))
      .on_click(cx.listener(move |view, _, _, cx| action(view, cx)))
      .child(label.into())
  }

  fn hearz_icon_button(
    &self,
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    primary: bool,
    action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    cx: &mut Context<Self>,
  ) -> gpui::Stateful<Div> {
    let colors = self.colors;
    let fg = if primary {
      colors.accent.ink
    } else {
      colors.primary
    };
    div()
      .id(id)
      .role(Role::Button)
      .tab_index(0)
      .cursor_pointer()
      .h(px(30.))
      .px(px(12.))
      .rounded(px(8.))
      .flex()
      .items_center()
      .gap(px(6.))
      .text_size(px(12.))
      .font_weight(FontWeight::MEDIUM)
      .when(primary, |b| {
        b.bg(colors.accent.fill).text_color(colors.accent.ink)
      })
      .when(!primary, |b| b.bg(colors.hover).text_color(colors.primary))
      .hover(|style| style.opacity(0.86))
      .on_click(cx.listener(move |view, _, _, cx| action(view, cx)))
      .child(svg().path(icon).size(px(14.)).text_color(fg))
      .child(label)
  }

  pub(super) fn sound(&self, query: &str, window: &mut Window, cx: &mut Context<Self>) -> Div {
    let runtime = crate::features::hearz::runtime();
    let prefs = runtime.prefs();
    let percent = {
      let gain = prefs.volume.max(0.);
      if gain <= 1.0 {
        gain.sqrt() * 100.
      } else {
        100. + (gain - 1.) * 100.
      }
    };
    let ceiling_index = CEILING_VALUES
      .iter()
      .position(|v| (v - prefs.limiter_ceiling).abs() < 0.02)
      .unwrap_or(3);
    let speed_index = SPEED_VALUES
      .iter()
      .position(|v| (v - prefs.playback_speed).abs() < 0.01)
      .unwrap_or(1);
    let mut card = self.hearz_card();
    if matches_query(Tab::Sound, query) {
      card = card.child(
        self.setting_row(
          "Limiteur anti-agressivité",
          "Arrondit les crêtes (tanh) et lisse les changements de gain pour un son moins agressif."
            .into(),
          None,
          self.setting_switch(
            "hearz-limiter",
            prefs.limiter,
            true,
            window,
            cx,
            |_view, cx| {
              let runtime = crate::features::hearz::runtime();
              let next = !runtime.prefs().limiter;
              runtime.update_prefs(|p| p.limiter = next);
              runtime.apply_audio_prefs();
              cx.notify();
            },
          ),
          window,
          cx,
        ),
      );
      card = card.child(self.setting_row(
        "Plafond du limiteur",
        format!("Niveau maximal laissé passer par le limiteur. Volume actuel : {percent:.0} %."),
        None,
        self.setting_segments(
          "hearz-ceiling",
          &CEILINGS,
          ceiling_index,
          true,
          window,
          cx,
          |_view, index, cx| {
            let runtime = crate::features::hearz::runtime();
            runtime.update_prefs(|p| p.limiter_ceiling = CEILING_VALUES[index]);
            runtime.apply_audio_prefs();
            cx.notify();
          },
        ),
        window,
        cx,
      ));
      card = card.child(self.setting_row(
        "Vitesse de lecture",
        "Ralenti ou accéléré sans changer la hauteur d'un demi-ton au-delà de 1×.".into(),
        None,
        self.setting_segments(
          "hearz-speed",
          &SPEEDS,
          speed_index,
          true,
          window,
          cx,
          |_view, index, cx| {
            let runtime = crate::features::hearz::runtime();
            runtime.update_prefs(|p| p.playback_speed = SPEED_VALUES[index]);
            runtime.player.set_speed(SPEED_VALUES[index]);
            cx.notify();
          },
        ),
        window,
        cx,
      ));
      card = card.child(self.setting_row(
        "Protection de l'audition",
        "Jusqu'à 150 %. Au-delà de 100 %, un avertissement rappelle les risques ; le limiteur reste actif.".into(),
        None,
        div()
          .flex()
          .items_center()
          .gap(px(8.))
          .child(
            self.hearz_button(
              "hearz-reset-warning",
              "Réafficher l'avertissement",
              false,
              |_view, cx| {
                let runtime = crate::features::hearz::runtime();
                runtime.update_prefs(|p| p.ear_warning_seen = false);
                cx.notify();
              },
              cx,
            ),
          )
          .child(self.hearz_button(
            "hearz-reset-volume",
            "Volume 70 %",
            true,
            |_view, cx| {
              let runtime = crate::features::hearz::runtime();
              runtime.update_prefs(|p| p.volume = 0.7);
              runtime.player.set_gain(0.7);
              cx.notify();
            },
            cx,
          )),
        window,
        cx,
      ));
    }
    self.hearz_scroll(
      "hearz-sound-scroll",
      [
        card,
        self.hearz_note(
          "Le limiteur borne les crêtes sans écraser la dynamique. Un volume élevé reste \
           un volume élevé : baissez dès que ça pique.",
        ),
      ],
      cx,
    )
  }

  pub(super) fn themes(&self, query: &str, _window: &mut Window, cx: &mut Context<Self>) -> Div {
    let runtime = crate::features::hearz::runtime();
    let prefs = runtime.prefs();
    let mut list = div().flex().flex_col().gap(px(8.));
    for theme in runtime.theme_defs() {
      let active = theme.id == prefs.theme_id;
      let id = theme.id.clone();
      let title = theme.name.clone();
      let description = theme.description.clone();
      let source = if theme.source == "bundled" {
        "Intégré".to_string()
      } else {
        format!("Add-on · {}", theme.author)
      };
      let text_primary = self.colors.primary;
      let text_secondary = self.colors.secondary;
      let accent = self.colors.accent;
      list = list.child(
        div()
          .id(gpui::SharedString::from(format!("theme-row-{}", theme.id)))
          .role(Role::Button)
          .tab_index(0)
          .cursor_pointer()
          .flex()
          .items_center()
          .gap(px(12.))
          .px(px(16.))
          .py(px(12.))
          .rounded(px(10.))
          .bg(if active {
            self.colors.fill
          } else {
            rgb(0x00000000)
          })
          .hover(|style| style.bg(self.colors.fill))
          .on_click(cx.listener(move |_view, _, _, cx| {
            crate::features::hearz::runtime().update_prefs(|p| p.theme_id = id.clone());
            cx.refresh_windows();
          }))
          .child(
            div()
              .w(px(58.))
              .h(px(40.))
              .rounded(px(10.))
              .flex_shrink_0()
              .flex()
              .items_end()
              .justify_end()
              .p(px(6.))
              .bg(linear_gradient(
                135.,
                linear_color_stop(
                  crate::features::hearz::rgba(theme.dark_canvas.unwrap_or(0x101014)),
                  0.,
                ),
                linear_color_stop(crate::features::hearz::rgba(theme.dark_accent), 1.),
              ))
              .child(
                div()
                  .w(px(12.))
                  .h(px(12.))
                  .rounded_full()
                  .bg(crate::features::hearz::rgba(theme.light_accent)),
              ),
          )
          .child(
            div()
              .flex_1()
              .min_w_0()
              .flex()
              .flex_col()
              .gap(px(2.))
              .child(
                div()
                  .text_size(px(14.))
                  .font_weight(FontWeight::MEDIUM)
                  .text_color(text_primary)
                  .child(title),
              )
              .child(
                div()
                  .text_size(px(12.))
                  .text_color(text_secondary)
                  .child(format!("{source} — {description}")),
              ),
          )
          .when(active, |row| {
            row.child(
              div()
                .px(px(8.))
                .py(px(3.))
                .rounded(px(6.))
                .bg(accent.fill)
                .text_color(accent.ink)
                .text_size(px(11.))
                .child("Actif"),
            )
          }),
      );
    }
    if query.is_empty() || matches_query(Tab::Themes, query) {
      self.hearz_scroll(
        "hearz-themes-scroll",
        [
          list.into(),
          self
            .hearz_note(
              "Les thèmes installés depuis le marketplace apparaissent ici et dans \
               Apparence › Apparence. Le mode clair/sombre suit le réglage Apparence.",
            )
            .into(),
        ],
        cx,
      )
    } else {
      self.hearz_scroll(
        "hearz-themes-scroll",
        [self.hearz_note("Aucun résultat.")],
        cx,
      )
    }
  }

  pub(super) fn lyrics_overlay(
    &self,
    query: &str,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) -> Div {
    let runtime = crate::features::hearz::runtime();
    let prefs = runtime.prefs();
    let layout_index = crate::features::hearz::LyricsLayout::ALL
      .iter()
      .position(|l| *l == prefs.lyrics_layout)
      .unwrap_or(0);
    let offset_index = OFFSET_VALUES
      .iter()
      .position(|v| (v - prefs.lyrics_offset_ms).abs() < 1.)
      .unwrap_or(2);
    let opacity_index = OPACITY_VALUES
      .iter()
      .position(|v| (v - prefs.overlay_opacity).abs() < 0.05)
      .unwrap_or(1);
    let mut card = self.hearz_card();
    if matches_query(Tab::LyricsOverlay, query) {
      card = card.child(
        self.setting_row(
          "Disposition des paroles",
          "Quatre rendus pour la vue « En cours de lecture » : cinéma, épuré, karaoké ou texte."
            .into(),
          None,
          self.setting_segments(
            "hearz-lyrics-layout",
            &KARAOKE_LAYOUTS,
            layout_index,
            true,
            window,
            cx,
            |_view, index, cx| {
              let runtime = crate::features::hearz::runtime();
              let layout = crate::features::hearz::LyricsLayout::ALL[index];
              runtime.update_prefs(|p| p.lyrics_layout = layout);
              cx.refresh_windows();
            },
          ),
          window,
          cx,
        ),
      );
      card = card.child(self.setting_row(
        "Brouillard lumineux",
        "Halo autour de la ligne active en mode Cinéma.".into(),
        None,
        self.setting_switch(
          "hearz-lyrics-fog",
          prefs.lyrics_fog,
          true,
          window,
          cx,
          |_view, cx| {
            let runtime = crate::features::hearz::runtime();
            let next = !runtime.prefs().lyrics_fog;
            runtime.update_prefs(|p| p.lyrics_fog = next);
            cx.refresh_windows();
          },
        ),
        window,
        cx,
      ));
      card = card.child(self.setting_row(
        "Décalage des paroles",
        format!(
          "Avance ou retarde la synchronisation (actuel : {:.0} ms).",
          prefs.lyrics_offset_ms
        ),
        None,
        self.setting_segments(
          "hearz-lyrics-offset",
          &OFFSETS,
          offset_index,
          true,
          window,
          cx,
          |_view, index, cx| {
            let runtime = crate::features::hearz::runtime();
            runtime.update_prefs(|p| p.lyrics_offset_ms = OFFSET_VALUES[index]);
            cx.refresh_windows();
          },
        ),
        window,
        cx,
      ));
      card = card.child(self.setting_row(
        "Watermark Hearz",
        format!(
          "Texte « {} » affiché discrètement dans le lecteur et l'overlay.",
          prefs.watermark_text
        ),
        None,
        self.setting_switch(
          "hearz-watermark-main",
          prefs.show_watermark_main,
          true,
          window,
          cx,
          |_view, cx| {
            let runtime = crate::features::hearz::runtime();
            let next = !runtime.prefs().show_watermark_main;
            runtime.update_prefs(|p| p.show_watermark_main = next);
            cx.refresh_windows();
          },
        ),
        window,
        cx,
      ));
      card = card.child(self.setting_row(
        "Overlay de bureau",
        "Fenêtre superposée transparente au-dessus des autres applications (bientôt synchronisée avec le mode overlay).".into(),
        None,
        self.setting_switch(
          "hearz-overlay-enabled",
          prefs.overlay_enabled,
          true,
          window,
          cx,
          |_view, cx| {
            let runtime = crate::features::hearz::runtime();
            let next = !runtime.prefs().overlay_enabled;
            runtime.update_prefs(|p| p.overlay_enabled = next);
            cx.refresh_windows();
          },
        ),
        window,
        cx,
      ));
      card = card.child(self.setting_row(
        "Watermark dans l'overlay",
        "Affiche le watermark Hearz dans la fenêtre superposée.".into(),
        None,
        self.setting_switch(
          "hearz-overlay-watermark",
          prefs.overlay_watermark,
          true,
          window,
          cx,
          |_view, cx| {
            let runtime = crate::features::hearz::runtime();
            let next = !runtime.prefs().overlay_watermark;
            runtime.update_prefs(|p| p.overlay_watermark = next);
            cx.refresh_windows();
          },
        ),
        window,
        cx,
      ));
      card = card.child(self.setting_row(
        "Opacité de l'overlay",
        "Transparence du panneau superposé.".into(),
        None,
        self.setting_segments(
          "hearz-overlay-opacity",
          &OPACITIES,
          opacity_index,
          true,
          window,
          cx,
          |_view, index, cx| {
            let runtime = crate::features::hearz::runtime();
            runtime.update_prefs(|p| p.overlay_opacity = OPACITY_VALUES[index]);
            cx.refresh_windows();
          },
        ),
        window,
        cx,
      ));
    }
    self.hearz_scroll(
      "hearz-lyrics-scroll",
      [
        card.into(),
        self
          .hearz_note(
            "Les paroles locales (.lrc, tags ou fichier .lrc voisin) priment ; sinon Hearz \
             interroge LRCLIB et met le résultat en cache pour le hors-ligne.",
          )
          .into(),
      ],
      cx,
    )
  }

  pub(super) fn addons(&self, query: &str, window: &mut Window, cx: &mut Context<Self>) -> Div {
    use crate::features::hearz::addons::AddonKind;
    let runtime = crate::features::hearz::runtime();
    let filter_state = window
      .use_keyed_state("hearz-market-filter", cx, |_, _| {
        std::rc::Rc::new(std::cell::Cell::new(0u8))
      })
      .read(cx)
      .clone();
    let filter = filter_state.get();
    let colors = self.colors;
    let (installed, bundled) = {
      let registry = crate::features::hearz::read(&runtime.addons);
      let installed = registry
        .installed()
        .iter()
        .map(|addon| {
          (
            addon.manifest.id.clone(),
            addon.manifest.name.clone(),
            addon.manifest.description.clone(),
            addon.manifest.kind,
            addon.enabled,
          )
        })
        .collect::<Vec<_>>();
      let bundled = crate::features::hearz::addons::bundled_catalog()
        .into_iter()
        .map(|addon| {
          let manifest = addon.manifest();
          (
            manifest.id.clone(),
            manifest.name.clone(),
            manifest.description.clone(),
            manifest.kind,
            registry.is_installed(&manifest.id),
          )
        })
        .collect::<Vec<_>>();
      (installed, bundled)
    };

    let mut toolbar = div().flex().items_center().gap(px(8.));
    for (index, label) in ["Tous", "Thèmes", "Plugins"].into_iter().enumerate() {
      let state = filter_state.clone();
      let active = filter == index as u8;
      let chip_id = ["market-filter-0", "market-filter-1", "market-filter-2"][index];
      toolbar = toolbar.child(
        div()
          .id(chip_id)
          .role(Role::Button)
          .tab_index(0)
          .cursor_pointer()
          .h(px(28.))
          .px(px(12.))
          .rounded_full()
          .flex()
          .items_center()
          .text_size(px(12.))
          .font_weight(FontWeight::MEDIUM)
          .when(active, |chip| {
            chip.bg(colors.accent.fill).text_color(colors.accent.ink)
          })
          .when(!active, |chip| {
            chip.bg(colors.hover).text_color(colors.primary)
          })
          .hover(|style| style.opacity(0.86))
          .on_click(cx.listener(move |_view, _, _, cx| {
            state.set(index as u8);
            cx.notify();
          }))
          .child(label),
      );
    }
    toolbar = toolbar.child(div().flex_1()).child(self.hearz_icon_button(
      "market-open-folder",
      "Ouvrir le dossier Add-ons",
      "settings/folder.svg",
      false,
      |_view, cx| {
        let runtime = crate::features::hearz::runtime();
        let dir = runtime.paths.addons.clone();
        let _ = std::fs::create_dir_all(&dir);
        #[cfg(target_os = "windows")]
        {
          let _ = std::process::Command::new("explorer").arg(&dir).spawn();
        }
        #[cfg(not(target_os = "windows"))]
        {
          let _ = &dir;
        }
        cx.notify();
      },
      cx,
    ));

    let badge = |text: &'static str, accent: bool| -> Div {
      div()
        .px(px(7.))
        .py(px(2.))
        .rounded(px(5.))
        .text_size(px(10.))
        .font_weight(FontWeight::MEDIUM)
        .when(accent, |b| {
          b.bg(colors.accent.fill).text_color(colors.accent.ink)
        })
        .when(!accent, |b| b.bg(colors.hover).text_color(colors.secondary))
        .child(text)
    };

    let installed_empty = installed.is_empty();
    let mut installed_card = self.hearz_card();
    for (index, (id, name, description, kind, enabled)) in installed.into_iter().enumerate() {
      if !matches_query(Tab::Addons, query) {
        break;
      }
      let toggle_id: &'static str = [
        "addon-toggle-0",
        "addon-toggle-1",
        "addon-toggle-2",
        "addon-toggle-3",
        "addon-toggle-4",
        "addon-toggle-5",
        "addon-toggle-6",
        "addon-toggle-7",
        "addon-toggle-8",
        "addon-toggle-9",
      ]
      .get(index)
      .copied()
      .unwrap_or("addon-toggle-x");
      let id_for_toggle = id.clone();
      let toggle = self.hearz_button(
        toggle_id,
        if enabled { "Activé" } else { "Désactivé" },
        enabled,
        move |_view, cx| {
          let runtime = crate::features::hearz::runtime();
          let enabled = {
            let registry = crate::features::hearz::read(&runtime.addons);
            registry
              .get(&id_for_toggle)
              .is_some_and(|addon| addon.enabled)
          };
          runtime.enable_addon(&id_for_toggle, !enabled);
          cx.refresh_windows();
        },
        cx,
      );
      let glyph = if kind == AddonKind::Theme {
        "◐"
      } else {
        "✦"
      };
      let tile_bg = if kind == AddonKind::Theme {
        colors.accent.fill
      } else {
        colors.hover
      };
      let tile_fg = if kind == AddonKind::Theme {
        colors.accent.ink
      } else {
        colors.primary
      };
      installed_card = installed_card.child(
        div()
          .w_full()
          .flex()
          .flex_shrink_0()
          .items_center()
          .gap(px(14.))
          .px(px(16.))
          .py(px(12.))
          .child(
            div()
              .w(px(40.))
              .h(px(40.))
              .flex_shrink_0()
              .rounded(px(11.))
              .flex()
              .items_center()
              .justify_center()
              .bg(tile_bg)
              .text_color(tile_fg)
              .text_size(px(17.))
              .child(glyph),
          )
          .child(
            div()
              .flex_1()
              .min_w_0()
              .flex()
              .flex_col()
              .gap(px(3.))
              .child(
                div()
                  .flex()
                  .items_center()
                  .gap(px(8.))
                  .child(
                    div()
                      .text_size(px(14.))
                      .font_weight(FontWeight::MEDIUM)
                      .text_color(colors.primary)
                      .child(name),
                  )
                  .child(badge(kind.label(), false))
                  .child(badge(if enabled { "ACTIF" } else { "INACTIF" }, enabled)),
              )
              .child(
                div()
                  .text_size(px(12.))
                  .line_height(px(17.))
                  .text_color(colors.muted)
                  .child(description),
              ),
          )
          .child(toggle),
      );
    }
    if installed_empty && matches_query(Tab::Addons, query) {
      installed_card = installed_card.child(
        div()
          .px(px(16.))
          .py(px(14.))
          .text_size(px(12.))
          .text_color(colors.secondary)
          .child("Aucun add-on installé. Installez un thème ou un plugin depuis le marketplace."),
      );
    }

    let needle = query.trim().to_lowercase();
    let mut cards: Vec<Div> = Vec::new();
    for (index, (id, name, description, kind, is_installed)) in bundled.into_iter().enumerate() {
      if !matches_query(Tab::Addons, query) {
        break;
      }
      if (filter == 1 && kind != AddonKind::Theme) || (filter == 2 && kind != AddonKind::Plugin) {
        continue;
      }
      if !needle.is_empty()
        && !name.to_lowercase().contains(&needle)
        && !description.to_lowercase().contains(&needle)
      {
        continue;
      }
      let tile_bg = if kind == AddonKind::Theme {
        colors.accent.fill
      } else {
        colors.hover
      };
      let tile_fg = if kind == AddonKind::Theme {
        colors.accent.ink
      } else {
        colors.primary
      };
      let glyph = if kind == AddonKind::Theme {
        "◐"
      } else {
        "✦"
      };
      let action: gpui::AnyElement = if is_installed {
        let id_for_remove = id.clone();
        let button_id = [
          "uninstall-bundled-0",
          "uninstall-bundled-1",
          "uninstall-bundled-2",
          "uninstall-bundled-3",
          "uninstall-bundled-4",
          "uninstall-bundled-5",
          "uninstall-bundled-6",
          "uninstall-bundled-7",
          "uninstall-bundled-8",
          "uninstall-bundled-9",
        ]
        .get(index)
        .copied()
        .unwrap_or("uninstall-bundled-x");
        self
          .hearz_icon_button(
            button_id,
            "Désinstaller",
            "queue/trash.svg",
            false,
            move |_view, cx| {
              let runtime = crate::features::hearz::runtime();
              let removed = {
                let mut registry = crate::features::hearz::write(&runtime.addons);
                registry.uninstall(&id_for_remove, &runtime.paths)
              };
              if removed.is_ok() && runtime.prefs().theme_id == id_for_remove {
                runtime.update_prefs(|p| p.theme_id = "obsidienne".to_string());
              }
              cx.refresh_windows();
            },
            cx,
          )
          .into_any_element()
      } else {
        let id_for_install = id.clone();
        let button_id = [
          "install-bundled-0",
          "install-bundled-1",
          "install-bundled-2",
          "install-bundled-3",
          "install-bundled-4",
          "install-bundled-5",
          "install-bundled-6",
          "install-bundled-7",
          "install-bundled-8",
          "install-bundled-9",
        ]
        .get(index)
        .copied()
        .unwrap_or("install-bundled-x");
        self
          .hearz_icon_button(
            button_id,
            "Installer",
            "settings/install.svg",
            true,
            move |_view, cx| {
              let runtime = crate::features::hearz::runtime();
              let result = {
                let mut registry = crate::features::hearz::write(&runtime.addons);
                registry.install_bundled(&id_for_install, &runtime.paths)
              };
              if result.is_ok() {
                runtime.enable_addon(&id_for_install, true);
              }
              cx.refresh_windows();
            },
            cx,
          )
          .into_any_element()
      };
      cards.push(
        div()
          .w_full()
          .flex()
          .flex_shrink_0()
          .items_center()
          .gap(px(14.))
          .px(px(16.))
          .py(px(12.))
          .rounded(px(14.))
          .bg(colors.fill)
          .child(
            div()
              .w(px(40.))
              .h(px(40.))
              .flex_shrink_0()
              .rounded(px(11.))
              .flex()
              .items_center()
              .justify_center()
              .bg(tile_bg)
              .text_color(tile_fg)
              .text_size(px(17.))
              .child(glyph),
          )
          .child(
            div()
              .flex_1()
              .min_w_0()
              .flex()
              .flex_col()
              .gap(px(3.))
              .child(
                div()
                  .flex()
                  .items_center()
                  .gap(px(8.))
                  .child(
                    div()
                      .text_size(px(14.))
                      .font_weight(FontWeight::MEDIUM)
                      .text_color(colors.primary)
                      .child(name),
                  )
                  .child(badge(kind.label(), false))
                  .when(is_installed, |row| row.child(badge("INSTALLÉ", true))),
              )
              .child(
                div()
                  .text_size(px(12.))
                  .line_height(px(17.))
                  .text_color(colors.muted)
                  .child(description),
              ),
          )
          .child(action),
      );
    }

    let mut body: Vec<Div> = Vec::new();
    if matches_query(Tab::Addons, query) {
      body.push(
        div()
          .flex()
          .flex_col()
          .gap(px(4.))
          .child(
            div()
              .px(px(4.))
              .text_size(px(11.))
              .font_weight(FontWeight::SEMIBOLD)
              .text_color(colors.secondary)
              .child("INSTALLÉS"),
          )
          .child(installed_card),
      );
      body.push(toolbar);
      if cards.is_empty() {
        body.push(self.hearz_note("Aucun add-on pour ce filtre."));
      } else {
        body.extend(cards);
      }
    } else {
      body.push(self.hearz_note("Aucun résultat."));
    }
    body.push(self.hearz_note(
      "Marketplace : catalogue intégré de thèmes et plugins, installation en un clic et \
         désinstallation directe. Déposez aussi un dossier, un .zip ou un addon.json dans le \
         dossier Add-ons puis rouvrez l'onglet. Les plugins ajustent le limiteur, le fondu et \
         le watermark ; les thèmes ajoutent des palettes complètes.",
    ));
    self.hearz_scroll("hearz-addons-scroll", body, cx)
  }

  pub(super) fn spotify(&self, query: &str, _window: &mut Window, cx: &mut Context<Self>) -> Div {
    let runtime = crate::features::hearz::runtime();
    let prefs = runtime.prefs();
    let (connected, busy, message, error, profile, playlists, saved, albums, results) = {
      let state = runtime.spotify.lock().unwrap_or_else(|e| e.into_inner());
      (
        state.connected(),
        state.busy,
        state.message.clone(),
        state.error.clone(),
        state.profile().map(|p| p.display_name.clone()),
        state.cache.playlists.len(),
        state.cache.saved_tracks.len(),
        state.cache.albums.len(),
        state.search_results.clone(),
      )
    };
    let mut card = self.hearz_card();
    if matches_query(Tab::Spotify, query) {
      card = card.child(self.setting_row(
        "Compte Spotify",
        format!(
          "Client ID configuré : {}. Redirection : http://127.0.0.1:{}/callback",
          if prefs.spotify_client_id.trim().is_empty() {
            "via HEARZ_SPOTIFY_CLIENT_ID".to_string()
          } else {
            prefs.spotify_client_id.clone()
          },
          prefs.spotify_redirect_port
        ),
        None,
        if connected {
          self
            .hearz_button(
              "spotify-logout",
              "Se déconnecter",
              false,
              |_view, cx| {
                crate::features::hearz::runtime().spotify_logout();
                cx.refresh_windows();
              },
              cx,
            )
            .into_any_element()
        } else {
          self
            .hearz_button(
              "spotify-login",
              if busy {
                "Connexion…"
              } else {
                "Se connecter avec Spotify"
              },
              true,
              |_view, cx| {
                crate::features::hearz::runtime().spotify_login();
                cx.refresh_windows();
              },
              cx,
            )
            .into_any_element()
        },
        _window,
        cx,
      ));
      card = card.child(self.setting_row(
        "Bibliothèque Spotify",
        match &profile {
          Some(name) => format!(
            "Connecté en tant que {name} — {playlists} playlist(s), {saved} titre(s) aimé(s), {albums} album(s) en cache hors-ligne."
          ),
          None => "Non connecté. Les extraits publics de 30 s et les recherches publiques restent disponibles.".to_string(),
        },
        None,
        self.hearz_button(
          "spotify-sync",
          if busy { "Synchronisation…" } else { "Synchroniser" },
          false,
          |_view, cx| {
            crate::features::hearz::runtime().spotify_sync();
            cx.refresh_windows();
          },
          cx,
        ),
        _window,
        cx,
      ));
      card = card.child(self.setting_row(
        "Recherche publique",
        "Cherche dans le catalogue Spotify public (client credentials si configuré, sinon aperçu direct)."
          .into(),
        None,
        self.hearz_button(
          "spotify-search",
          "Rechercher « Hearz »",
          false,
          |_view, cx| {
            crate::features::hearz::runtime().spotify_search("Hearz".into(), false);
            cx.refresh_windows();
          },
          cx,
        ),
        _window,
        cx,
      ));
    }
    let mut children: Vec<Div> = Vec::new();
    children.push(card);
    if let Some(message) = message {
      children.push(self.hearz_note(message));
    }
    if let Some(error) = error {
      children.push(
        div()
          .text_size(px(12.))
          .text_color(self.colors.danger_text)
          .child(error),
      );
    }
    if !results.is_empty() {
      children.push(
        div()
          .text_size(px(12.))
          .font_weight(FontWeight::SEMIBOLD)
          .text_color(self.colors.secondary)
          .child("RÉSULTATS"),
      );
      let mut results_card = self.hearz_card();
      for (index, track) in results.iter().take(6).enumerate() {
        let track_clone = track.clone();
        let label = format!(
          "{} — {} ({})",
          track.title,
          track.artist,
          track.display_duration()
        );
        let play_id: &'static str = [
          "spotify-play-0",
          "spotify-play-1",
          "spotify-play-2",
          "spotify-play-3",
          "spotify-play-4",
          "spotify-play-5",
        ]
        .get(index)
        .copied()
        .unwrap_or("spotify-play-x");
        let play = self.hearz_button(
          play_id,
          if track.has_preview() {
            "Lire l'extrait"
          } else {
            "Indisponible"
          },
          true,
          move |_view, cx| {
            let runtime = crate::features::hearz::runtime();
            if let Err(error) = runtime.spotify_play(&track_clone) {
              let mut state = runtime.spotify.lock().unwrap_or_else(|e| e.into_inner());
              state.error = Some(error);
            }
            cx.refresh_windows();
          },
          cx,
        );
        results_card = results_card.child(self.hearz_row(label, "", play));
      }
      children.push(results_card);
    }
    children.push(self.hearz_note(
      "Hearz utilise OAuth PKCE avec une boucle locale : aucun secret n'est embarqué. \
         Spotify ne fournit pas de flux audio complet aux applications tierces : les titres \
         Spotify sont lus via leurs extraits de 30 secondes, mis en cache pour le hors-ligne. \
         La musique complète reste votre bibliothèque locale.",
    ));
    self.hearz_scroll("hearz-spotify-scroll", children, cx)
  }

  pub(super) fn docs(&self, query: &str, _window: &mut Window, cx: &mut Context<Self>) -> Div {
    let sections: [(&'static str, &'static str); 8] = [
      (
        "Démarrage",
        "Hearz lit votre musique locale et vos extraits Spotify. Le lecteur du bas affiche \
         le titre, la progression, le volume (jusqu'à 150 %), la vitesse et la file. \
         Espace met en pause, Q ouvre la file, Échap ferme l'overlay ou la vue En cours de lecture.",
      ),
      (
        "Musique locale",
        "Ajoutez vos dossiers dans Réglages › Stockage, puis lancez l'analyse. Les formats \
         FLAC, MP3, OGG, WAV, M4A et Opus sont lus par Symphonia. Les pochettes sont extraites \
         dans le cache et les métadonnées restent hors-ligne.",
      ),
      (
        "Spotify",
        "Créez une application dans le tableau de bord développeur Spotify, ajoutez \
         http://127.0.0.1:8888/callback en redirection, renseignez le Client ID via la variable \
         HEARZ_SPOTIFY_CLIENT_ID ou hears.json, puis connectez-vous depuis Réglages › Spotify. \
         La bibliothèque est mise en cache pour le hors-ligne ; les titres sont lus en extraits \
         de 30 secondes (limite de l'API Spotify).",
      ),
      (
        "Son et oreilles",
        "Le volume va de 0 à 150 %. Au-delà de 100 %, un avertissement explique les risques ; \
         le limiteur anti-agressivité arrondit les crêtes et lisse le gain. Vous pouvez régler \
         son plafond entre 75 % et 100 % et sa vitesse de lecture entre 0.75× et 1.75×.",
      ),
      (
        "Paroles et layouts",
        "Quatre dispositions : Cinéma (grande scène et brouillard), Épuré, Karaoké (ligne \
         épinglée en haut) et Texte. Les fichiers .lrc, les paroles embarquées ou le cache \
         LRCLIB sont utilisés ; un décalage de -500 à +500 ms compense la synchronisation.",
      ),
      (
        "Thèmes et watermark",
        "Les thèmes intégrés et les thèmes d'add-ons s'appliquent à toute l'interface. \
         Le watermark Hearz s'affiche dans le lecteur et l'overlay ; son texte et son opacité \
         sont réglables par les préférences et les plugins.",
      ),
      (
        "Add-ons et marketplace",
        "Les add-ons sont des thèmes (palette JSON) ou des plugins (effets sur le limiteur, \
         le fondu et le watermark). Le marketplace intégré propose six thèmes et quatre \
         plugins ; le dossier Add-ons accepte aussi vos .zip, dossiers et addon.json.",
      ),
      (
        "Données et hors-ligne",
        "Tout est stocké dans %LOCALAPPDATA%\\Hearz : hears.json (préférences), library.json, \
         playlists.json, cache des extraits, pochettes et paroles. Aucun compte Hearz, \
         aucun serveur : l'application fonctionne sans réseau une fois le cache rempli.",
      ),
    ];
    let query_owned = query.to_ascii_lowercase();
    let mut children: Vec<Div> = Vec::new();
    if query_owned.is_empty() {
      children.push(
        div()
          .text_size(px(12.))
          .text_color(self.colors.secondary)
          .child(format!(
            "Hearz {} — Rust et GPUI — licence Liner non commerciale.",
            crate::features::hearz::VERSION
          ))
          .into(),
      );
    }
    for (title, body) in sections {
      let matches = query_owned.is_empty()
        || title.to_ascii_lowercase().contains(&query_owned)
        || body.to_ascii_lowercase().contains(&query_owned)
        || matches_query(Tab::Docs, &query_owned);
      if !matches {
        continue;
      }
      children.push(
        div()
          .flex()
          .flex_col()
          .gap(px(6.))
          .p(px(16.))
          .rounded(px(12.))
          .bg(self.colors.fill)
          .child(
            div()
              .text_size(px(14.))
              .font_weight(FontWeight::SEMIBOLD)
              .text_color(self.colors.primary)
              .child(title),
          )
          .child(
            div()
              .text_size(px(12.5))
              .line_height(px(18.))
              .text_color(self.colors.secondary)
              .child(body),
          )
          .into(),
      );
    }
    if children.is_empty() {
      children.push(self.hearz_note("Aucun résultat."));
    }
    self.hearz_scroll("hearz-docs-scroll", children, cx)
  }
}
