mod boot;
mod layout;
pub(crate) mod mini_player;
mod navigation;
mod now_playing;
mod onboarding;
mod overlay_anchor;
mod profile;
pub(crate) mod queue;
mod reveal;
mod search;
mod settings;
mod settings_motion;
mod trace;

use std::rc::Rc;

use gpui::{
  AnyElement, Context, Entity, FocusHandle, Modifiers, Render, Window, WindowAppearance, div,
  prelude::*, px,
};

use crate::{
  features::{
    desktop_window::{WindowControls, WindowSession, resize_handles},
    navigation::{Destination, Navigation, NavigationAction, Overlay},
  },
  shared::{
    motion::{self, Layer, Presence},
    ui::{PageContext, window_colors},
  },
};

type PageRenderer = dyn Fn(&Layer<Destination>, PageContext) -> AnyElement;

pub struct AppFrame {
  page: Box<PageRenderer>,
  mini_player: Option<mini_player::Snapshot>,
  queue: queue::Drawer,
  backdrop: Entity<Backdrop>,
  pages: Presence<Destination>,
  dialog: settings_motion::SettingsMotion,
  controls: WindowControls,
  navigation: Entity<Navigation>,
  trace: Option<Rc<trace::FrameTrace>>,
  settings: Entity<settings::Settings>,
  profile: Entity<profile::Profile>,
  onboarding: Entity<onboarding::Onboarding>,
  profile_focus: FocusHandle,
  overlay: Option<Overlay>,
  search: Entity<search::Search>,
  anchors: overlay_anchor::OverlayAnchors,
  overlay_focus: FocusHandle,
  previous_focus: Option<FocusHandle>,
  player_sig: Option<u64>,
  now_playing_open: bool,
  now_playing: Option<Entity<now_playing::NowPlaying>>,
  boot: Option<boot::Boot>,
}

impl AppFrame {
  pub fn new(
    navigation: Entity<Navigation>,
    page: impl Fn(&Layer<Destination>, PageContext) -> AnyElement + 'static,
    session: WindowSession,
    app_id: &'static str,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) -> Self {
    let session = Rc::new(session);
    session.observe(window);
    let observer = Rc::clone(&session);
    cx.observe_window_bounds(window, move |_, window, cx| {
      observer.observe(window);
      cx.notify();
    })
    .detach();
    cx.observe_window_appearance(window, |_, _, cx| cx.notify())
      .detach();

    let close_session = Rc::clone(&session);
    window.on_window_should_close(cx, move |window, _| {
      close_session.save(window);
      crate::features::liner::runtime().save_prefs();
      true
    });

    cx.observe_in(&navigation, window, |view, _, window, cx| {
      view.sync_overlay(window, cx);
      cx.notify();
    })
    .detach();

    let settings = cx.new(|cx| settings::Settings::new(app_id, navigation.clone(), window, cx));
    cx.subscribe(&settings, |view, _, _: &settings::Changed, cx| {
      view.backdrop.update(cx, |_, cx| cx.notify());
      cx.notify();
    })
    .detach();
    let anchors = overlay_anchor::OverlayAnchors::default();
    let search = cx.new(|cx| {
      search::Search::new(
        app_id,
        navigation.clone(),
        anchors.search.clone(),
        window,
        cx,
      )
    });
    let overlay_focus = cx.focus_handle();
    let profile_focus = cx.focus_handle();
    let profile = cx.new(|cx| {
      profile::Profile::new(
        app_id,
        navigation.clone(),
        profile_focus.clone(),
        window,
        cx,
      )
    });
    cx.observe(&profile, |_, _, cx| cx.notify()).detach();
    let onboarding = cx.new(onboarding::Onboarding::new);
    let owner = cx.weak_entity();
    cx.spawn(async move |frame, cx| {
      let mut last_media: Option<(u64, u64)> = None;
      loop {
        cx.background_executor()
          .timer(std::time::Duration::from_millis(200))
          .await;
        if frame
          .update(cx, |frame, cx| {
            frame.sync_player(cx);
            frame
              .onboarding
              .update(cx, |onboarding, cx| onboarding.sync(cx));
            let media = crate::features::liner::runtime().media_revision();
            if last_media != Some(media) {
              if last_media.is_some() {
                cx.notify();
              }
              last_media = Some(media);
            }
          })
          .is_err()
        {
          break;
        }
      }
    })
    .detach();
    let skip_boot = std::env::var_os("LINER_FRAME_TRACE").is_some()
      || std::env::var_os("LINER_SKIP_BOOT").is_some();
    let boot = (!skip_boot).then(|| boot::Boot::start(cx.reduce_motion()));
    if boot.is_some() {
      cx.spawn(async move |frame, cx| {
        loop {
          cx.background_executor()
            .timer(std::time::Duration::from_millis(16))
            .await;
          let active = frame
            .update(cx, |frame, cx| {
              if frame.boot.as_ref().is_some_and(|boot| boot.done()) {
                frame.boot = None;
                cx.notify();
                return false;
              }
              cx.notify();
              true
            })
            .unwrap_or(false);
          if !active {
            break;
          }
        }
      })
      .detach();
    }
    Self {
      page: Box::new(page),
      mini_player: None,
      queue: queue::Drawer::new(owner.clone()),
      backdrop: cx.new(|_| Backdrop(owner)),
      pages: Presence::new(motion::PAGE),
      dialog: settings_motion::SettingsMotion::new(),
      controls: WindowControls::new(session, window, cx),
      navigation,
      trace: trace::FrameTrace::from_env(),
      settings,
      profile,
      onboarding,
      profile_focus,
      overlay: None,
      search,
      anchors,
      overlay_focus,
      previous_focus: None,
      player_sig: None,
      now_playing_open: false,
      now_playing: None,
      boot,
    }
  }

  /// Re-rend la page Recherche dès que sa requête, son filtre ou son historique changent.
  pub(crate) fn watch_search(
    &mut self,
    search: &Entity<crate::pages::SearchState>,
    cx: &mut Context<Self>,
  ) {
    cx.observe(search, |_, _, cx| cx.notify()).detach();
  }

  pub(crate) fn toggle_now_playing(&mut self, cx: &mut Context<Self>) {
    self.now_playing_open = !self.now_playing_open;
    if self.now_playing_open && self.now_playing.is_none() {
      let view = cx.new(now_playing::NowPlaying::new);
      let owner = cx.weak_entity();
      view.update(cx, |view, _| {
        view.set_close(std::rc::Rc::new(move |cx: &mut gpui::App| {
          let _ = owner.update(cx, |frame: &mut AppFrame, cx| {
            frame.now_playing_open = false;
            frame.backdrop.update(cx, |_, cx| cx.notify());
            cx.notify();
          });
        }));
      });
      let lyrics = view.read(cx).lyrics_entity();
      cx.subscribe(
        &lyrics,
        |_, _, event: &crate::shared::ui::lyrics::Seek, cx| {
          now_playing::seek_from_lyrics(event);
          cx.refresh_windows();
        },
      )
      .detach();
      self.now_playing = Some(view);
    }
    if self.now_playing_open {
      if let Some(view) = &self.now_playing {
        view.update(cx, |view, cx| view.sync(cx));
      }
    }
    self.backdrop.update(cx, |_, cx| cx.notify());
    cx.notify();
  }

  /// Synchronise le mini-lecteur, la file et l'état de lecture avec le moteur audio.
  pub(crate) fn sync_player(&mut self, cx: &mut Context<Self>) {
    let runtime = crate::features::liner::runtime();
    let playback = runtime.player.snapshot();
    let prefs = runtime.prefs();
    if prefs.overlay_enabled {
      crate::features::liner::overlay::ensure(cx);
    }
    let sig = player_signature(&playback, &prefs);
    if self.player_sig == Some(sig) {
      return;
    }
    self.player_sig = Some(sig);
    let owner = cx.weak_entity();
    self.mini_player = mini_player::snapshot_from(&playback, &prefs, owner);
    let tracks: Vec<mini_player::TrackDisplay> = playback.queue.iter().map(queue_track).collect();
    let current = playback
      .track
      .as_ref()
      .and_then(|_| (!tracks.is_empty()).then(|| playback.index.min(tracks.len() - 1)));
    self.queue.sync(tracks, current);
    if self.now_playing_open {
      if let Some(view) = &self.now_playing {
        view.update(cx, |view, cx| view.sync(cx));
      }
    }
    self.backdrop.update(cx, |_, cx| cx.notify());
    cx.notify();
  }

  fn appearance(&self, window: &Window, cx: &gpui::App) -> WindowAppearance {
    if self.trace.is_some() {
      WindowAppearance::Dark
    } else {
      self.settings.read(cx).theme.resolve(window.appearance())
    }
  }

  fn sync_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let current = self.navigation.read(cx).overlay();
    if current == self.overlay {
      return;
    }
    if self.overlay.is_none() {
      self.previous_focus = window.focused(cx);
    }
    let appearance = self.appearance(window, cx);
    self.search.update(cx, |search, cx| {
      search.set_open(false, appearance, window, cx);
    });
    if self.overlay == Some(Overlay::Settings) {
      self
        .settings
        .update(cx, |settings, cx| settings.cancel_switch(cx));
    }
    if current == Some(Overlay::Profile) {
      self
        .profile
        .update(cx, |profile, cx| profile.open(appearance, cx));
    } else if self.overlay == Some(Overlay::Profile) {
      self.profile.update(cx, |profile, cx| {
        profile.close();
        cx.notify();
      });
    }
    let returning = self.overlay == Some(Overlay::Profile) && current == Some(Overlay::Settings);
    if current == Some(Overlay::Settings) && !returning {
      self
        .settings
        .update(cx, |settings, cx| settings.open(window, cx));
    }
    match current {
      Some(Overlay::Settings) if returning => {
        let focus = self.settings.read(cx).profile_entry_focus.clone();
        focus.focus(window, cx);
      }
      Some(Overlay::Settings) => self.overlay_focus.focus(window, cx),
      Some(Overlay::Profile) => self.profile_focus.focus(window, cx),
      None => {
        if let Some(focus) = self.previous_focus.take() {
          focus.focus(window, cx);
        } else {
          window.blur(cx);
        }
      }
    }
    self.backdrop.update(cx, |_, cx| cx.notify());
    self.overlay = current;
  }
}

fn queue_track(playable: &crate::features::liner::Playable) -> mini_player::TrackDisplay {
  let artwork = playable.cover.as_ref().and_then(|cover| {
    let path = std::path::Path::new(cover);
    path
      .is_file()
      .then(|| gpui::ImageSource::from(path.to_path_buf()))
  });
  mini_player::TrackDisplay {
    title: playable.title.clone().into(),
    artists: if playable.artist.trim().is_empty() {
      "Artiste inconnu".into()
    } else {
      playable.artist.clone().into()
    },
    artwork,
    artist_artwork: None,
    explicit: false,
    local: playable.local,
  }
}

fn player_signature(
  playback: &crate::features::liner::player::PlaybackSnapshot,
  prefs: &crate::features::liner::Prefs,
) -> u64 {
  use std::hash::{Hash, Hasher};
  let mut hash = std::collections::hash_map::DefaultHasher::new();
  playback
    .track
    .as_ref()
    .map(|t| (&t.id, &t.title, &t.artist, &t.cover))
    .hash(&mut hash);
  playback.position_ms.hash(&mut hash);
  playback.duration_ms.hash(&mut hash);
  playback.playing.hash(&mut hash);
  playback.loading.hash(&mut hash);
  playback.gain.to_bits().hash(&mut hash);
  playback.speed.to_bits().hash(&mut hash);
  playback.shuffle.hash(&mut hash);
  (playback.repeat as u8).hash(&mut hash);
  playback.queue.len().hash(&mut hash);
  playback.index.hash(&mut hash);
  for track in &playback.queue {
    track.id.hash(&mut hash);
  }
  prefs.limiter.hash(&mut hash);
  prefs.ear_warning_seen.hash(&mut hash);
  prefs.overlay_enabled.hash(&mut hash);
  prefs.show_watermark_main.hash(&mut hash);
  prefs.watermark_text.hash(&mut hash);
  (prefs.lyrics_layout as u8).hash(&mut hash);
  hash.finish()
}

// skip the background cache during page and theme transitions
struct Backdrop(gpui::WeakEntity<AppFrame>);
impl Render for Backdrop {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let Some(owner) = self.0.upgrade() else {
      return div();
    };
    let frame = owner.read(cx);
    let colors = window_colors(frame.appearance(window, cx));
    frame.layout(window, cx, &colors, None)
  }
}

impl AppFrame {
  fn layout(
    &self,
    window: &Window,
    cx: &gpui::App,
    colors: &crate::shared::ui::WindowColors,
    disk: Option<reveal::Disk>,
  ) -> gpui::Div {
    let appearance = self.appearance(window, cx);
    let settings = self.settings.read(cx);
    let show_cached = settings.show_cached();
    let page_ctx = PageContext {
      show_cached,
      appearance,
      accent: settings.accent_tones(appearance),
    };
    let pages = div()
      .absolute()
      .inset_0()
      .children(self.pages.layers().iter().map(|layer| {
        let motion = layer.frame();
        div()
          .absolute()
          .left_0()
          .top(px(motion.y))
          .size_full()
          .opacity(motion.opacity)
          .when(!layer.exiting, |page| page.occlude())
          .child((self.page)(layer, page_ctx))
      }));
    let queue = self
      .queue
      .panel(page_ctx, self.mini_player.as_ref())
      .map(|(progress, drawer)| {
        let owner = self.queue.owner.clone();
        let drawer = drawer.when(self.queue.open && self.overlay.is_none(), |drawer| {
          drawer.on_mouse_down_out(move |event, window, cx| {
            let _ = owner.update(cx, |view, cx| {
              if view.queue.open
                && view.overlay.is_none()
                && layout::on_page(
                  event.position,
                  window.viewport_size(),
                  view.mini_player.is_some(),
                )
              {
                view.queue.open = false;
                view.queue.menu = None;
                view.backdrop.update(cx, |_, cx| cx.notify());
                cx.notify();
              }
            });
          })
        });
        (progress, drawer)
      });
    layout::FrameLayout {
      accent: settings.accent(),
      appearance,
      pages,
      queue,
      mini_player: self
        .mini_player
        .clone()
        .map(|snapshot| mini_player::MiniPlayer {
          snapshot,
          queue: self.queue.owner.clone(),
          queue_open: self.queue.open,
          page: page_ctx,
        }),
      show_cached,
      anchors: &self.anchors,
      controls: &self.controls,
      navigation: &self.navigation,
      profile: &self.profile,
      colors,
      disk,
      trace: self.trace.as_ref(),
    }
    .render(window, cx)
    .relative()
    .when(self.now_playing_open, |root| {
      root.when_some(self.now_playing.clone(), |root, view| {
        root.child(gpui::div().absolute().inset_0().occlude().child(view))
      })
    })
  }
}

impl Render for AppFrame {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
    let appearance = self.appearance(window, cx);
    let profile_anchor = self.anchors.profile.get();
    self
      .profile
      .update(cx, |view, _| view.set_anchor(profile_anchor));
    if self.profile.read(cx).needs_appearance(appearance) {
      self
        .profile
        .update(cx, |view, cx| view.sync_appearance(appearance, cx));
    }
    let colors = window_colors(appearance);
    let glass = crate::features::liner::runtime().palette(appearance).glass;
    let disk = self
      .settings
      .read(cx)
      .reveal
      .clone()
      .sample(appearance, window, cx);
    let state = self.navigation.read(cx);
    let destination = state.destination();
    let overlay = state.overlay();
    let settings_open = overlay == Some(Overlay::Settings);
    let frame_handle = cx.weak_entity();
    let now = cx.background_executor().now();
    let immediate = self.trace.is_some() || cx.reduce_motion();
    self.queue.sample(true, window, cx);
    let page_moving = self.pages.update(Some(destination), now, immediate);
    let dialog = self.dialog.sample(settings_open, window, cx);
    if page_moving {
      window.request_animation_frame();
    }
    let blur = dialog.map_or(0., |motion| motion.frame().blur);
    if self.settings.read(cx).opening_blur != blur {
      self.settings.update(cx, |settings, cx| {
        settings.opening_blur = blur;
        cx.notify();
      });
    }
    let custom_titlebar = self.controls.uses_custom_titlebar(window);
    let layout = if settings_open
      && dialog.is_some()
      && !page_moving
      && disk.is_none()
      && self.trace.is_none()
    {
      self
        .backdrop
        .clone()
        .cached(gpui::StyleRefinement::default().size_full())
        .into_any_element()
    } else {
      self.layout(window, cx, &colors, disk).into_any_element()
    };
    let nav = self.navigation.clone();
    let shortcuts = nav.clone();
    let queue = cx.weak_entity();
    let queue_open = self.queue.open;
    let boot_overlay = self.boot.as_ref().map(|boot| boot.render(appearance, cx));

    div()
      .relative()
      .size_full()
      .font_family(crate::shared::ui::UI_FONT)
      .bg(colors.canvas)
      .text_color(colors.foreground)
      .when(!window.is_maximized() && !window.is_fullscreen(), |frame| {
        frame.rounded(px(12.)).overflow_hidden()
      })
      .when_some(disk, |frame, d| d.paint(frame, |a| window_colors(a).canvas))
      .when(glass, |frame| {
        frame
          .child(
            div()
              .absolute()
              .top(px(-180.))
              .left(px(-120.))
              .w(px(540.))
              .h(px(540.))
              .rounded_full()
              .bg(gpui::linear_gradient(
                135.,
                gpui::linear_color_stop(gpui::rgba(0x38bdf82e), 0.),
                gpui::linear_color_stop(gpui::rgba(0x38bdf800), 1.),
              )),
          )
          .child(
            div()
              .absolute()
              .bottom(px(-220.))
              .right(px(-140.))
              .w(px(620.))
              .h(px(620.))
              .rounded_full()
              .bg(gpui::linear_gradient(
                315.,
                gpui::linear_color_stop(gpui::rgba(0x818cf830), 0.),
                gpui::linear_color_stop(gpui::rgba(0x818cf800), 1.),
              )),
          )
      })
      .child(layout)
      .when_some(dialog, |frame, motion| {
        frame.child(settings::dialog(
          self.settings.clone(),
          &nav,
          settings_open.then_some(&self.overlay_focus),
          motion,
          self.anchors.settings.get(),
          window,
        ))
      })
      .when(overlay == Some(Overlay::Profile), |frame| {
        let keys = self.profile.clone();
        frame.capture_key_down(move |event, window, cx| {
          if event.keystroke.key == "escape" {
            keys.update(cx, |profile, cx| profile.back_or_dismiss(window, cx));
            window.prevent_default();
            cx.stop_propagation();
          }
        })
      })
      .child(self.profile.clone())
      .child(self.onboarding.clone())
      .when_some(boot_overlay, |frame, boot| frame.child(boot))
      .children(resize_handles(window, custom_titlebar))
      .map(|frame| self.controls.with_shortcuts(frame))
      .on_key_down(move |event, _, cx| {
        if event.keystroke.key == "escape" && event.keystroke.modifiers == Modifiers::default() {
          let mut closed = false;
          let _ = frame_handle.update(cx, |frame: &mut AppFrame, cx| {
            if frame.now_playing_open {
              frame.now_playing_open = false;
              closed = true;
              frame.backdrop.update(cx, |_, cx| cx.notify());
              cx.notify();
            }
          });
          if closed {
            cx.stop_propagation();
            return;
          }
        }
        if overlay.is_none()
          && event.keystroke.modifiers == Modifiers::default()
          && (event.keystroke.key == "q" || (event.keystroke.key == "escape" && queue_open))
        {
          queue::toggle(&queue, cx);
          cx.stop_propagation();
          return;
        }
        if overlay.is_none()
          && event.keystroke.modifiers == Modifiers::default()
          && event.keystroke.key == "space"
        {
          crate::features::liner::runtime().player.toggle_pause();
          cx.stop_propagation();
          return;
        }
        let action = match (event.keystroke.key.as_str(), event.keystroke.modifiers) {
          ("/" | "slash", modifiers) if modifiers == Modifiers::default() && overlay.is_none() => {
            NavigationAction::Open(Destination::Search)
          }
          ("left", modifiers)
            if overlay.is_none()
              && modifiers
                == (Modifiers {
                  alt: true,
                  ..Default::default()
                }) =>
          {
            NavigationAction::Back
          }
          ("right", modifiers)
            if overlay.is_none()
              && modifiers
                == (Modifiers {
                  alt: true,
                  ..Default::default()
                }) =>
          {
            NavigationAction::Forward
          }
          _ => return,
        };
        Navigation::send(&shortcuts, action, cx);
        cx.stop_propagation();
      })
      .into_any_element()
  }
}
