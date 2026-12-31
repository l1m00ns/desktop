mod speed;
mod surface;
mod timeline;
mod track;
pub(crate) mod transport;
mod volume;

use std::rc::Rc;

use gpui::{
  App, FontWeight, IntoElement, RenderOnce, Role, Window, div, prelude::*, px, rgb, rgba,
};

use crate::shared::ui::PageContext;

pub(crate) use speed::SpeedSettings;
pub(crate) use track::TrackDisplay;
pub(crate) use transport::{Command, Extras, Transport};

pub(super) const HEIGHT: f32 = 66.;

#[derive(Clone, Copy)]
pub(crate) enum Action {
  Transport(Command),
  Seek(u64),
  Gain(f32),
  Speed(SpeedSettings),
  Like,
  AcknowledgeEarWarning,
  Queue(super::queue::Command),
}

pub(crate) type Dispatch = Rc<dyn Fn(Action, &mut App)>;

/// the player owns transport state
#[derive(Clone)]
pub(crate) struct Snapshot {
  pub(crate) track: TrackDisplay,
  pub(crate) transport: Transport,
  pub(crate) extras: Extras,
  pub(crate) position_ms: u64,
  pub(crate) duration_ms: u64,
  pub(crate) gain: f32,
  pub(crate) speed: SpeedSettings,
  pub(crate) liked: bool,
  pub(crate) can_seek: bool,
  pub(crate) can_adjust_gain: bool,
  pub(crate) can_like: bool,
  pub(crate) ear_warning_due: bool,
  pub(crate) dispatch: Option<Dispatch>,
}

/// Construit le snapshot du mini-lecteur depuis l'état réel du moteur audio.
pub(crate) fn snapshot_from(
  playback: &crate::features::liner::player::PlaybackSnapshot,
  prefs: &crate::features::liner::Prefs,
  owner: gpui::WeakEntity<super::AppFrame>,
) -> Option<Snapshot> {
  use crate::features::liner::{self, player::Repeat as PlayerRepeat};

  let track = playback.track.as_ref()?;
  let artwork = track.cover.as_ref().and_then(|cover| {
    let path = std::path::Path::new(cover);
    path
      .is_file()
      .then(|| gpui::ImageSource::from(path.to_path_buf()))
  });
  let liked = {
    let library = liner::read(&liner::runtime().library);
    library.is_liked(&track.id)
  };
  let track_id = track.id.clone();
  let action_owner = owner.clone();
  let dispatch: Dispatch = Rc::new(move |action: Action, cx: &mut App| {
    let runtime = liner::runtime();
    match action {
      Action::Transport(command) => match command {
        Command::Shuffle => runtime.player.toggle_shuffle(),
        Command::Previous => runtime.player.previous(),
        Command::TogglePlayPause => runtime.player.toggle_pause(),
        Command::Next => runtime.player.next(),
        Command::Repeat => runtime.player.cycle_repeat(),
        Command::Equalizer => {
          runtime.update_prefs(|prefs| prefs.limiter = !prefs.limiter);
          runtime.apply_audio_prefs();
        }
        Command::SpeedPitch | Command::Queue => {}
        Command::OpenPlayer => {
          let _ = action_owner.update(cx, |frame, cx| frame.toggle_now_playing(cx));
        }
      },
      Action::Seek(ms) => runtime.player.seek(ms),
      Action::Gain(gain) => {
        let gain = gain.clamp(0., volume::MAX_GAIN);
        runtime.player.set_gain(gain);
        runtime.set_live_volume(gain);
      }
      Action::AcknowledgeEarWarning => {
        runtime.update_prefs(|prefs| prefs.ear_warning_seen = true);
        runtime.save_prefs();
      }
      Action::Speed(settings) => {
        let rate = settings.rate.clamp(0.5, 2.0);
        runtime.player.set_speed(rate);
        runtime.update_prefs(|prefs| prefs.playback_speed = rate);
      }
      Action::Like => {
        let mut library = liner::write(&runtime.library);
        library.toggle_like(&track_id);
        library.save(&runtime.paths);
      }
      Action::Queue(command) => match command {
        super::queue::Command::Play(index) => runtime.player.play_index(index),
        super::queue::Command::Move(from, to) => runtime.player.queue_move(from, to),
        super::queue::Command::Remove(index) => runtime.player.queue_remove(index),
        super::queue::Command::Clear => runtime.player.queue_clear(),
        super::queue::Command::Undo => {}
      },
    }
    let _ = action_owner.update(cx, |frame, cx| frame.sync_player(cx));
  });
  let queue_len = playback.queue.len();
  let repeat = match playback.repeat {
    PlayerRepeat::Off => transport::RepeatMode::Off,
    PlayerRepeat::All => transport::RepeatMode::All,
    PlayerRepeat::One => transport::RepeatMode::One,
  };
  Some(Snapshot {
    track: TrackDisplay {
      title: track.title.clone().into(),
      artists: if track.artist.trim().is_empty() {
        "Artiste inconnu".into()
      } else {
        track.artist.clone().into()
      },
      artwork,
      artist_artwork: None,
      explicit: false,
      local: track.local,
    },
    transport: Transport {
      playing: playback.playing,
      loading: playback.loading,
      shuffle: playback.shuffle,
      repeat,
      can_play: true,
      can_skip_previous: queue_len > 1 || playback.position_ms > 4_000,
      can_skip_next: queue_len > 1,
      can_shuffle: true,
      can_repeat: true,
    },
    extras: Extras {
      equalizer_active: prefs.limiter,
      speed_active: (playback.speed - 1.).abs() > 0.005,
      equalizer_override: false,
      speed_override: false,
      can_equalize: true,
      can_change_speed: true,
      can_open_queue: true,
      can_open_player: true,
    },
    position_ms: playback.position_ms,
    duration_ms: playback.duration_ms,
    gain: playback.gain,
    speed: SpeedSettings {
      rate: playback.speed.clamp(0.5, 2.),
      ..SpeedSettings::default()
    },
    liked,
    can_seek: true,
    can_adjust_gain: true,
    can_like: true,
    ear_warning_due: playback.gain > 1.0001 && !prefs.ear_warning_seen,
    dispatch: Some(dispatch),
  })
}

#[derive(IntoElement)]
pub(super) struct MiniPlayer {
  pub snapshot: Snapshot,
  pub queue: gpui::WeakEntity<super::AppFrame>,
  pub queue_open: bool,
  pub page: PageContext,
}

impl RenderOnce for MiniPlayer {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let mut model = self.snapshot;
    if model.dispatch.is_none() {
      model.transport = Transport {
        playing: model.transport.playing,
        loading: model.transport.loading,
        shuffle: model.transport.shuffle,
        repeat: model.transport.repeat,
        ..Transport::default()
      };
      model.extras = Extras {
        equalizer_active: model.extras.equalizer_active,
        speed_active: model.extras.speed_active,
        equalizer_override: model.extras.equalizer_override,
        speed_override: model.extras.speed_override,
        ..Extras::default()
      };
    }
    let button = model.can_like.then(|| {
      let like = callback(&model.dispatch, model.can_like, |()| Action::Like);
      track::like_button(
        model.liked,
        self.page,
        like.map(|action| Rc::new(move |cx: &mut App| action((), cx)) as _),
      )
    });
    let open = model
      .dispatch
      .clone()
      .filter(|_| model.extras.can_open_player)
      .map(|dispatch| {
        let open: track::OpenPlayer =
          Rc::new(move |_, cx| dispatch(Action::Transport(Command::OpenPlayer), cx));
        open
      });
    let leading = if open.is_some() {
      track::render_with_open(&model.track, self.page.appearance, open, button)
    } else {
      track::render_track(&model.track, self.page.appearance, button)
    };
    let center = transport::row(
      model.transport,
      self.page,
      transport_callback(model.dispatch.clone()),
      window,
      cx,
    );
    let time = timeline::render(
      model.position_ms,
      model.duration_ms,
      self.page,
      callback(&model.dispatch, model.can_seek, Action::Seek),
      window,
      cx,
    );
    let volume = volume::render(
      model.gain,
      self.page,
      callback(&model.dispatch, model.can_adjust_gain, Action::Gain),
      window,
      cx,
    );
    let popup = speed::Popup::new(
      model.speed,
      self.page,
      callback(
        &model.dispatch,
        model.extras.can_change_speed,
        Action::Speed,
      ),
      window,
      cx,
    );
    model.extras.speed_active |= popup.open();
    model.extras.speed_override |= model.speed.saved;
    let transport_dispatch = model.dispatch.clone();
    let trailing = transport::trailing(
      model.extras,
      self.page,
      volume.into_any_element(),
      self.queue_open,
      popup,
      move |command, _, cx| {
        if command == Command::Queue {
          super::queue::toggle(&self.queue, cx);
        } else if let Some(dispatch) = &transport_dispatch {
          dispatch(Action::Transport(command), cx);
        }
      },
    );
    let bar = surface::surface(
      self.page,
      leading.into_any_element(),
      center.into_any_element(),
      time.into_any_element(),
      trailing.into_any_element(),
    );
    let warning = (model.gain > 1.0001 && model.ear_warning_due).then(|| {
      let percent = volume::percent(model.gain).round();
      let dark = self.page.dark();
      let dismiss = model.dispatch.clone().map(|dispatch| {
        Rc::new(move |cx: &mut App| dispatch(Action::AcknowledgeEarWarning, cx))
          as Rc<dyn Fn(&mut App)>
      });
      let title_color = if dark { rgb(0xfde68a) } else { rgb(0x7c2d12) };
      let body_color = if dark {
        rgba(0xfde68acc)
      } else {
        rgb(0x6b3a10)
      };
      let badge_bg = if dark {
        rgba(0xfbbf2426)
      } else {
        rgba(0xb453091a)
      };
      let border = if dark {
        rgba(0xfbbf2499)
      } else {
        rgba(0xb4530966)
      };
      let background = if dark { rgb(0x241a08) } else { rgb(0xfff8e7) };
      let action_bg = if dark { rgb(0xfbbf24) } else { rgb(0xb45309) };
      let action_fg = if dark { rgb(0x1c1404) } else { rgb(0xffffff) };
      div()
        .id("ear-warning")
        .occlude()
        .absolute()
        .bottom(px(HEIGHT + 10.))
        .right(px(16.))
        .w(px(372.))
        .rounded(px(14.))
        .border_1()
        .border_color(border)
        .bg(background)
        .shadow_lg()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
          div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(title_color)
            .child("⚠ Attention à vos oreilles")
            .child(
              div()
                .ml_auto()
                .px(px(7.))
                .h(px(20.))
                .rounded(px(6.))
                .bg(badge_bg)
                .flex()
                .items_center()
                .text_size(px(12.))
                .child(format!("{percent:.0} %")),
            ),
        )
        .child(
          div()
            .text_size(px(12.5))
            .line_height(px(18.))
            .text_color(body_color)
            .child(
              "Le volume dépasse 100 %. Au-delà, le son peut abîmer l'audition : \
               le limiteur Liner arrondit les crêtes, mais baissez le niveau si vous \
               montez plus haut. Le seuil maximum est de 150 %.",
            ),
        )
        .child(
          div()
            .flex()
            .justify_end()
            .when_some(dismiss, |row, dismiss| {
              row.child(
                div()
                  .id("ear-warning-ok")
                  .role(Role::Button)
                  .tab_index(0)
                  .cursor_pointer()
                  .h(px(30.))
                  .px(px(14.))
                  .rounded(px(8.))
                  .flex()
                  .items_center()
                  .text_size(px(12.5))
                  .font_weight(FontWeight::MEDIUM)
                  .bg(action_bg)
                  .text_color(action_fg)
                  .hover(|style| style.opacity(0.9))
                  .on_click(move |_, _, cx| dismiss(cx))
                  .child("J'ai compris, continuer"),
              )
            }),
        )
    });
    div()
      .relative()
      .child(bar)
      .when_some(warning, |root, warning| root.child(warning))
  }
}

type Callback<T> = Rc<dyn Fn(T, &mut App)>;

fn callback<T: 'static>(
  dispatch: &Option<Dispatch>,
  enabled: bool,
  action: fn(T) -> Action,
) -> Option<Callback<T>> {
  dispatch.clone().filter(|_| enabled).map(|dispatch| {
    let call: Callback<T> = Rc::new(move |value, cx| dispatch(action(value), cx));
    call
  })
}

fn transport_callback(dispatch: Option<Dispatch>) -> impl Fn(Command, &mut Window, &mut App) {
  move |command, _window, cx| {
    if let Some(dispatch) = &dispatch {
      dispatch(Action::Transport(command), cx);
    }
  }
}

#[cfg(test)]
pub(super) fn fixture(
  artwork: std::sync::Arc<gpui::RenderImage>,
  playing: bool,
  loading: bool,
  dispatch: impl Fn(Action, &mut App) + 'static,
) -> Snapshot {
  Snapshot {
    track: TrackDisplay {
      title: "Test Signal".into(),
      artists: "Liner Fixtures".into(),
      artwork: Some(artwork.into()),
      artist_artwork: None,
      explicit: false,
      local: true,
    },
    transport: Transport {
      playing,
      loading,
      can_play: true,
      can_skip_previous: true,
      can_skip_next: true,
      can_shuffle: true,
      can_repeat: true,
      ..Transport::default()
    },
    extras: Extras {
      can_equalize: true,
      can_change_speed: true,
      can_open_queue: true,
      can_open_player: true,
      ..Extras::default()
    },
    position_ms: 40_000,
    duration_ms: 180_000,
    gain: 0.6,
    speed: SpeedSettings::default(),
    liked: false,
    can_seek: true,
    can_adjust_gain: true,
    can_like: false,
    ear_warning_due: false,
    dispatch: Some(Rc::new(dispatch)),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn fixture_snapshot_is_local_and_tracks_capabilities_separately() {
    let image = std::sync::Arc::new(gpui::RenderImage::new([image::Frame::new(
      image::RgbaImage::new(1, 1),
    )]));
    let state = fixture(image, false, false, |_, _| {});
    assert!(state.track.local);
    assert!(!state.transport.playing);
    assert_eq!((state.position_ms, state.duration_ms), (40_000, 180_000));
    assert!(callback(&state.dispatch, state.can_seek, Action::Seek).is_some());
    assert!(callback(&None, true, Action::Seek).is_none());
    assert!(callback(&state.dispatch, false, Action::Seek).is_none());
  }
}
