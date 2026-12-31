//! Moteur audio Liner : décodage local et distant (téléchargé puis mis en cache),
//! fondu d'entrée, gain jusqu'à 150 %, limiteur de crête et lecture sans clic.

use std::{
  fs::{self, File},
  io::BufReader,
  path::{Path, PathBuf},
  sync::{
    Arc, Mutex, RwLock,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    mpsc::{self, Receiver, RecvTimeoutError, Sender},
  },
  thread,
  time::Duration,
};

use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source, source::SeekError};
use serde::{Deserialize, Serialize};

use super::library::Track;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum AudioSource {
  File(PathBuf),
  /// URL distante et nom de fichier dans le cache local.
  Remote {
    url: String,
    cache_name: String,
  },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Playable {
  pub id: String,
  pub title: String,
  pub artist: String,
  pub album: String,
  pub duration_ms: u64,
  pub cover: Option<String>,
  pub source: AudioSource,
  pub local: bool,
  pub likeable: bool,
}

impl Playable {
  pub fn from_track(track: &Track, cache_dir: &Path) -> Self {
    let file = PathBuf::from(&track.path);
    let source = if track.remote && !file.is_file() {
      match &track.url {
        Some(url) if !url.is_empty() => AudioSource::Remote {
          url: url.clone(),
          cache_name: format!(
            "{}.{}",
            super::library::hash_id(&track.id),
            url
              .split('?')
              .next()
              .and_then(|u| u.rsplit('.').next())
              .filter(|ext| ext.len() <= 4)
              .unwrap_or("mp3")
          ),
        },
        _ => AudioSource::File(file),
      }
    } else {
      AudioSource::File(file)
    };
    let _ = cache_dir;
    Self {
      id: track.id.clone(),
      title: track.title.clone(),
      artist: track.artist.clone(),
      album: track.album.clone(),
      duration_ms: track.duration_ms,
      cover: track.cover.clone(),
      source,
      local: track.source == "local",
      likeable: true,
    }
  }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
  #[default]
  Off,
  All,
  One,
}

impl Repeat {
  fn from_u8(value: u8) -> Self {
    match value {
      1 => Self::All,
      2 => Self::One,
      _ => Self::Off,
    }
  }
  fn to_u8(self) -> u8 {
    match self {
      Self::Off => 0,
      Self::All => 1,
      Self::One => 2,
    }
  }
  pub fn cycle(self) -> Self {
    match self {
      Self::Off => Self::All,
      Self::All => Self::One,
      Self::One => Self::Off,
    }
  }
}

#[derive(Clone, Debug)]
pub struct PlaybackSnapshot {
  pub track: Option<Playable>,
  pub queue: Vec<Playable>,
  pub index: usize,
  pub position_ms: u64,
  pub duration_ms: u64,
  pub playing: bool,
  pub loading: bool,
  pub gain: f32,
  pub speed: f32,
  pub shuffle: bool,
  pub repeat: Repeat,
  pub limiter: bool,
  pub limiter_ceiling: f32,
  /// Réduction de gain instantanée du limiteur (1.0 = aucune action).
  pub limiter_reduction: f32,
  pub error: Option<String>,
}

impl Default for PlaybackSnapshot {
  fn default() -> Self {
    Self {
      track: None,
      queue: Vec::new(),
      index: 0,
      position_ms: 0,
      duration_ms: 0,
      playing: false,
      loading: false,
      gain: 0.7,
      speed: 1.,
      shuffle: false,
      repeat: Repeat::Off,
      limiter: true,
      limiter_ceiling: 0.92,
      limiter_reduction: 1.,
      error: None,
    }
  }
}

#[derive(Clone)]
enum Cmd {
  PlayQueue { tracks: Vec<Playable>, start: usize },
  Enqueue(Vec<Playable>),
  TogglePause,
  Pause,
  Resume,
  Next,
  Previous,
  Seek(u64),
  SetGain(f32),
  SetSpeed(f32),
  SetLimiter(bool, f32),
  CycleRepeat,
  ToggleShuffle,
  PlayIndex(usize),
  QueueMove(usize, usize),
  QueueRemove(usize),
  QueueClear,
  Stop,
}

struct Shared {
  position_ms: AtomicU64,
  duration_ms: AtomicU64,
  playing: AtomicBool,
  loading: AtomicBool,
  gain: AtomicU32,
  speed: AtomicU32,
  limiter: AtomicBool,
  ceiling: AtomicU32,
  reduction: AtomicU32,
  repeat: AtomicU32,
  shuffle: AtomicBool,
  track: RwLock<Option<Playable>>,
  queue: RwLock<Vec<Playable>>,
  index: AtomicU64,
  error: Mutex<Option<String>>,
}

fn f32_bits(value: f32) -> u32 {
  value.to_bits()
}

fn bits_f32(bits: u32) -> f32 {
  f32::from_bits(bits)
}

pub struct Player {
  tx: Option<Sender<Cmd>>,
  shared: Arc<Shared>,
}

impl Player {
  pub fn detached() -> Self {
    Self {
      tx: None,
      shared: Arc::new(Shared {
        position_ms: AtomicU64::new(0),
        duration_ms: AtomicU64::new(0),
        playing: AtomicBool::new(false),
        loading: AtomicBool::new(false),
        gain: AtomicU32::new(f32_bits(0.7)),
        speed: AtomicU32::new(f32_bits(1.)),
        limiter: AtomicBool::new(true),
        ceiling: AtomicU32::new(f32_bits(0.92)),
        reduction: AtomicU32::new(f32_bits(1.)),
        repeat: AtomicU32::new(0),
        shuffle: AtomicBool::new(false),
        track: RwLock::new(None),
        queue: RwLock::new(Vec::new()),
        index: AtomicU64::new(0),
        error: Mutex::new(None),
      }),
    }
  }

  pub fn new(cache_dir: PathBuf, gain: f32, speed: f32, limiter: bool, ceiling: f32) -> Self {
    let shared = Arc::new(Shared {
      position_ms: AtomicU64::new(0),
      duration_ms: AtomicU64::new(0),
      playing: AtomicBool::new(false),
      loading: AtomicBool::new(false),
      gain: AtomicU32::new(f32_bits(gain.clamp(0., 1.5))),
      speed: AtomicU32::new(f32_bits(speed.clamp(0.5, 2.))),
      limiter: AtomicBool::new(limiter),
      ceiling: AtomicU32::new(f32_bits(ceiling.clamp(0.5, 1.))),
      reduction: AtomicU32::new(f32_bits(1.)),
      repeat: AtomicU32::new(0),
      shuffle: AtomicBool::new(false),
      track: RwLock::new(None),
      queue: RwLock::new(Vec::new()),
      index: AtomicU64::new(0),
      error: Mutex::new(None),
    });
    let (tx, rx) = mpsc::channel();
    let thread_shared = Arc::clone(&shared);
    let paths = AudioPaths {
      cache: cache_dir.join("streams"),
    };
    let spawned = thread::Builder::new()
      .name("liner-audio".into())
      .spawn(move || {
        audio_thread(thread_shared, rx, paths);
      });
    if spawned.is_err() {
      *shared.error.lock().unwrap() = Some("Impossible de démarrer le moteur audio".into());
    }
    Self {
      tx: Some(tx),
      shared,
    }
  }

  pub fn configure(&self, gain: f32, speed: f32, limiter: bool, ceiling: f32) {
    let _ = self.seek_cmd(Cmd::SetGain(gain.clamp(0., 1.5)));
    let _ = self.seek_cmd(Cmd::SetSpeed(speed.clamp(0.5, 2.)));
    let _ = self.seek_cmd(Cmd::SetLimiter(limiter, ceiling.clamp(0.5, 1.)));
  }

  fn seek_cmd(&self, cmd: Cmd) -> bool {
    if let Some(tx) = &self.tx {
      tx.send(cmd).is_ok()
    } else {
      false
    }
  }

  pub fn play_queue(&self, tracks: Vec<Playable>, start: usize) {
    if tracks.is_empty() {
      return;
    }
    let start = start.min(tracks.len() - 1);
    let _ = self.seek_cmd(Cmd::PlayQueue { tracks, start });
  }

  pub fn play_track(&self, track: Playable) {
    self.play_queue(vec![track], 0);
  }

  pub fn enqueue(&self, tracks: Vec<Playable>) {
    let _ = self.seek_cmd(Cmd::Enqueue(tracks));
  }

  pub fn toggle_pause(&self) {
    let _ = self.seek_cmd(Cmd::TogglePause);
  }

  pub fn pause(&self) {
    let _ = self.seek_cmd(Cmd::Pause);
  }

  pub fn resume(&self) {
    let _ = self.seek_cmd(Cmd::Resume);
  }

  pub fn next(&self) {
    let _ = self.seek_cmd(Cmd::Next);
  }

  pub fn previous(&self) {
    let _ = self.seek_cmd(Cmd::Previous);
  }

  pub fn seek(&self, ms: u64) {
    let _ = self.seek_cmd(Cmd::Seek(ms));
  }

  pub fn set_gain(&self, gain: f32) {
    let gain = gain.clamp(0., 1.5);
    self.shared.gain.store(f32_bits(gain), Ordering::Relaxed);
    let _ = self.seek_cmd(Cmd::SetGain(gain));
  }

  pub fn set_speed(&self, speed: f32) {
    let speed = speed.clamp(0.5, 2.);
    self.shared.speed.store(f32_bits(speed), Ordering::Relaxed);
    let _ = self.seek_cmd(Cmd::SetSpeed(speed));
  }

  pub fn set_limiter(&self, enabled: bool, ceiling: f32) {
    let ceiling = ceiling.clamp(0.5, 1.);
    self.shared.limiter.store(enabled, Ordering::Relaxed);
    self
      .shared
      .ceiling
      .store(f32_bits(ceiling), Ordering::Relaxed);
    let _ = self.seek_cmd(Cmd::SetLimiter(enabled, ceiling));
  }

  pub fn cycle_repeat(&self) {
    let _ = self.seek_cmd(Cmd::CycleRepeat);
  }

  pub fn toggle_shuffle(&self) {
    let _ = self.seek_cmd(Cmd::ToggleShuffle);
  }

  pub fn play_index(&self, index: usize) {
    let _ = self.seek_cmd(Cmd::PlayIndex(index));
  }

  pub fn queue_move(&self, from: usize, to: usize) {
    let _ = self.seek_cmd(Cmd::QueueMove(from, to));
  }

  pub fn queue_remove(&self, index: usize) {
    let _ = self.seek_cmd(Cmd::QueueRemove(index));
  }

  pub fn queue_clear(&self) {
    let _ = self.seek_cmd(Cmd::QueueClear);
  }

  pub fn stop(&self) {
    let _ = self.seek_cmd(Cmd::Stop);
  }

  pub fn has_track(&self) -> bool {
    self
      .shared
      .track
      .read()
      .map(|t| t.is_some())
      .unwrap_or(false)
  }

  pub fn snapshot(&self) -> PlaybackSnapshot {
    let track = self.shared.track.read().ok().and_then(|t| t.clone());
    let queue = self
      .shared
      .queue
      .read()
      .map(|q| q.clone())
      .unwrap_or_default();
    PlaybackSnapshot {
      track,
      queue,
      index: self.shared.index.load(Ordering::Relaxed) as usize,
      position_ms: self.shared.position_ms.load(Ordering::Relaxed),
      duration_ms: self.shared.duration_ms.load(Ordering::Relaxed),
      playing: self.shared.playing.load(Ordering::Relaxed),
      loading: self.shared.loading.load(Ordering::Relaxed),
      gain: bits_f32(self.shared.gain.load(Ordering::Relaxed)),
      speed: bits_f32(self.shared.speed.load(Ordering::Relaxed)),
      shuffle: self.shared.shuffle.load(Ordering::Relaxed),
      repeat: Repeat::from_u8(self.shared.repeat.load(Ordering::Relaxed) as u8),
      limiter: self.shared.limiter.load(Ordering::Relaxed),
      limiter_ceiling: bits_f32(self.shared.ceiling.load(Ordering::Relaxed)),
      limiter_reduction: bits_f32(self.shared.reduction.load(Ordering::Relaxed)),
      error: self.shared.error.lock().ok().and_then(|e| e.clone()),
    }
  }
}

/// Chemins utiles au thread audio.
#[derive(Clone)]
pub struct AudioPaths {
  pub cache: PathBuf,
}

struct Playback {
  sink: Sink,
  index: usize,
  duration_ms: u64,
}

fn audio_thread(shared: Arc<Shared>, rx: Receiver<Cmd>, paths: AudioPaths) {
  let _ = fs::create_dir_all(&paths.cache);
  let stream: Result<(OutputStream, OutputStreamHandle), String> =
    rodio::OutputStream::try_default().map_err(|e| e.to_string());
  let (stream, handle) = match stream {
    Ok(pair) => pair,
    Err(error) => {
      *shared.error.lock().unwrap() = Some(format!("Sortie audio indisponible : {error}"));
      while let Ok(cmd) = rx.recv() {
        if matches!(cmd, Cmd::PlayQueue { .. }) {
          *shared.error.lock().unwrap() = Some(format!("Sortie audio indisponible : {error}"));
        }
      }
      return;
    }
  };
  let mut current: Option<Playback> = None;
  let mut history: Vec<usize> = Vec::new();
  loop {
    let first = match rx.recv_timeout(Duration::from_millis(60)) {
      Ok(cmd) => Some(cmd),
      Err(RecvTimeoutError::Timeout) => None,
      Err(RecvTimeoutError::Disconnected) => break,
    };
    let mut commands = Vec::new();
    if let Some(cmd) = first {
      commands.push(cmd);
      while let Ok(cmd) = rx.try_recv() {
        commands.push(cmd);
        if commands.len() >= 32 {
          break;
        }
      }
    }
    for cmd in commands {
      match cmd {
        Cmd::PlayQueue { tracks, start } => {
          *shared.queue.write().unwrap() = tracks;
          history.clear();
          load_index(&shared, &handle, &paths, &mut current, start, true);
        }
        Cmd::Enqueue(tracks) => {
          shared.queue.write().unwrap().extend(tracks);
        }
        Cmd::TogglePause => {
          if let Some(playback) = &current {
            if shared.playing.load(Ordering::Relaxed) {
              playback.sink.pause();
              shared.playing.store(false, Ordering::Relaxed);
            } else {
              playback.sink.play();
              shared.playing.store(true, Ordering::Relaxed);
            }
          } else {
            let start = shared.index.load(Ordering::Relaxed) as usize;
            if !shared.queue.read().unwrap().is_empty() {
              load_index(&shared, &handle, &paths, &mut current, start, true);
            }
          }
        }
        Cmd::Pause => {
          if let Some(playback) = &current {
            playback.sink.pause();
          }
          shared.playing.store(false, Ordering::Relaxed);
        }
        Cmd::Resume => {
          if let Some(playback) = &current {
            playback.sink.play();
            shared.playing.store(true, Ordering::Relaxed);
          }
        }
        Cmd::Next => {
          let queue_len = shared.queue.read().unwrap().len();
          if queue_len == 0 {
            continue;
          }
          let index = current.as_ref().map(|p| p.index).unwrap_or(0);
          if shared.shuffle.load(Ordering::Relaxed) {
            history.push(index);
          }
          let next = next_index(&shared, index, queue_len, true);
          load_index(&shared, &handle, &paths, &mut current, next, true);
        }
        Cmd::Previous => {
          let queue_len = shared.queue.read().unwrap().len();
          if queue_len == 0 {
            continue;
          }
          let position = shared.position_ms.load(Ordering::Relaxed);
          if position > 3_000
            && let Some(playback) = &current
          {
            let _ = playback.sink.try_seek(Duration::from_millis(0));
            shared.position_ms.store(0, Ordering::Relaxed);
            continue;
          }
          let index = current.as_ref().map(|p| p.index).unwrap_or(0);
          let previous = if shared.shuffle.load(Ordering::Relaxed) {
            history.pop().unwrap_or((index + queue_len - 1) % queue_len)
          } else {
            (index + queue_len - 1) % queue_len
          };
          load_index(
            &shared,
            &handle,
            &paths,
            &mut current,
            previous.min(queue_len - 1),
            true,
          );
        }
        Cmd::Seek(ms) => {
          if let Some(playback) = &current {
            let target = ms.min(playback.duration_ms.max(ms));
            if playback
              .sink
              .try_seek(Duration::from_millis(target))
              .is_ok()
            {
              shared.position_ms.store(target, Ordering::Relaxed);
            }
          }
        }
        Cmd::SetGain(gain) => {
          shared
            .gain
            .store(f32_bits(gain.clamp(0., 1.5)), Ordering::Relaxed);
        }
        Cmd::SetSpeed(speed) => {
          let speed = speed.clamp(0.5, 2.);
          shared.speed.store(f32_bits(speed), Ordering::Relaxed);
          if let Some(playback) = &current {
            playback.sink.set_speed(speed);
          }
        }
        Cmd::SetLimiter(enabled, ceiling) => {
          shared.limiter.store(enabled, Ordering::Relaxed);
          shared
            .ceiling
            .store(f32_bits(ceiling.clamp(0.5, 1.)), Ordering::Relaxed);
        }
        Cmd::CycleRepeat => {
          let next = Repeat::from_u8(shared.repeat.load(Ordering::Relaxed) as u8).cycle();
          shared.repeat.store(next.to_u8() as u32, Ordering::Relaxed);
        }
        Cmd::ToggleShuffle => {
          let next = !shared.shuffle.load(Ordering::Relaxed);
          shared.shuffle.store(next, Ordering::Relaxed);
        }
        Cmd::PlayIndex(index) => {
          load_index(&shared, &handle, &paths, &mut current, index, true);
        }
        Cmd::QueueMove(from, to) => {
          let current_id = current
            .as_ref()
            .and_then(|p| playback_track_id(&shared, p.index));
          let mut queue = shared.queue.write().unwrap();
          if from < queue.len() && to < queue.len() && from != to {
            let track = queue.remove(from);
            queue.insert(to, track);
            if let (Some(playback), Some(id)) = (current.as_mut(), current_id)
              && let Some(pos) = queue.iter().position(|t| t.id == id)
            {
              playback.index = pos;
              shared.index.store(pos as u64, Ordering::Relaxed);
            }
          }
        }
        Cmd::QueueRemove(index) => {
          let len = shared.queue.read().unwrap().len();
          if index < len {
            let was_current = current.as_ref().is_some_and(|p| p.index == index);
            shared.queue.write().unwrap().remove(index);
            if was_current {
              let new_len = len - 1;
              if new_len == 0 {
                if let Some(playback) = current.take() {
                  playback.sink.stop();
                }
                shared.playing.store(false, Ordering::Relaxed);
                shared.position_ms.store(0, Ordering::Relaxed);
                shared.duration_ms.store(0, Ordering::Relaxed);
                *shared.track.write().unwrap() = None;
              } else {
                load_index(
                  &shared,
                  &handle,
                  &paths,
                  &mut current,
                  index.min(new_len - 1),
                  true,
                );
              }
            } else if let Some(playback) = current.as_mut()
              && playback.index > index
            {
              playback.index -= 1;
              shared.index.store(playback.index as u64, Ordering::Relaxed);
            }
          }
        }
        Cmd::QueueClear => {
          if let Some(playback) = current.take() {
            playback.sink.stop();
          }
          shared.queue.write().unwrap().clear();
          *shared.track.write().unwrap() = None;
          shared.playing.store(false, Ordering::Relaxed);
          shared.position_ms.store(0, Ordering::Relaxed);
          shared.duration_ms.store(0, Ordering::Relaxed);
          shared.loading.store(false, Ordering::Relaxed);
        }
        Cmd::Stop => {
          if let Some(playback) = &current {
            playback.sink.stop();
          }
          current = None;
          shared.playing.store(false, Ordering::Relaxed);
          shared.position_ms.store(0, Ordering::Relaxed);
          shared.loading.store(false, Ordering::Relaxed);
        }
      }
    }
    // avance automatique en fin de morceau
    if let Some(playback) = &current {
      if shared.playing.load(Ordering::Relaxed) && playback.sink.empty() {
        let queue_len = shared.queue.read().unwrap().len();
        let repeat = Repeat::from_u8(shared.repeat.load(Ordering::Relaxed) as u8);
        if repeat == Repeat::One {
          let index = playback.index;
          load_index(&shared, &handle, &paths, &mut current, index, true);
        } else if queue_len > 0 {
          let after = playback.index + 1;
          if after < queue_len {
            let next = next_index(&shared, playback.index, queue_len, false);
            load_index(&shared, &handle, &paths, &mut current, next, true);
          } else if repeat == Repeat::All {
            let next = next_index(&shared, playback.index, queue_len, false);
            load_index(&shared, &handle, &paths, &mut current, next, true);
          } else {
            shared.playing.store(false, Ordering::Relaxed);
            shared
              .position_ms
              .store(playback.duration_ms, Ordering::Relaxed);
          }
        }
      } else if shared.playing.load(Ordering::Relaxed) {
        let pos = playback.sink.get_pos().as_millis() as u64;
        shared
          .position_ms
          .store(pos.min(playback.duration_ms.max(pos)), Ordering::Relaxed);
      }
    }
  }
  if let Some(playback) = current {
    playback.sink.stop();
  }
  drop(stream);
}

fn playback_track_id(shared: &Shared, index: usize) -> Option<String> {
  shared
    .queue
    .read()
    .ok()
    .and_then(|q| q.get(index).map(|t| t.id.clone()))
}

fn next_index(shared: &Shared, index: usize, len: usize, manual: bool) -> usize {
  if shared.shuffle.load(Ordering::Relaxed) && len > 1 {
    // évite de retomber immédiatement sur le même morceau
    let seed = std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .map(|d| d.subsec_nanos() as usize)
      .unwrap_or(0);
    let mut next = (seed.wrapping_mul(2654435761).wrapping_add(index + 1)) % len;
    if next == index {
      next = (index + 1) % len;
    }
    return next;
  }
  if index + 1 < len {
    index + 1
  } else if manual {
    0
  } else {
    0
  }
}

fn load_index(
  shared: &Arc<Shared>,
  handle: &OutputStreamHandle,
  paths: &AudioPaths,
  current: &mut Option<Playback>,
  index: usize,
  autoplay: bool,
) {
  let Some(track) = shared.queue.read().unwrap().get(index).cloned() else {
    return;
  };
  if let Some(previous) = current.take() {
    previous.sink.stop();
  }
  shared.loading.store(true, Ordering::Relaxed);
  *shared.error.lock().unwrap() = None;
  shared.index.store(index as u64, Ordering::Relaxed);
  *shared.track.write().unwrap() = Some(track.clone());
  shared
    .duration_ms
    .store(track.duration_ms, Ordering::Relaxed);
  shared.position_ms.store(0, Ordering::Relaxed);

  let file = match &track.source {
    AudioSource::File(path) => Some(path.clone()),
    AudioSource::Remote { url, cache_name } => {
      let target = paths.cache.join(cache_name);
      if target.is_file() {
        Some(target)
      } else {
        match download_to_cache(url, &target) {
          Ok(()) => Some(target),
          Err(error) => {
            *shared.error.lock().unwrap() = Some(format!("Téléchargement impossible : {error}"));
            None
          }
        }
      }
    }
  };
  let Some(file) = file else {
    shared.loading.store(false, Ordering::Relaxed);
    shared.playing.store(false, Ordering::Relaxed);
    return;
  };
  let decoder = match File::open(&file)
    .map_err(|e| e.to_string())
    .and_then(|f| Decoder::new(BufReader::new(f)).map_err(|e| e.to_string()))
  {
    Ok(decoder) => decoder.convert_samples::<f32>(),
    Err(error) => {
      *shared.error.lock().unwrap() = Some(format!("Lecture impossible : {error}"));
      shared.loading.store(false, Ordering::Relaxed);
      shared.playing.store(false, Ordering::Relaxed);
      return;
    }
  };
  let duration_ms = track.duration_ms.max(
    decoder
      .total_duration()
      .map(|d| d.as_millis() as u64)
      .unwrap_or(0),
  );
  shared.duration_ms.store(duration_ms, Ordering::Relaxed);
  let safe = SafeSource::new(decoder, Arc::clone(shared));
  let sink = match Sink::try_new(handle) {
    Ok(sink) => sink,
    Err(error) => {
      *shared.error.lock().unwrap() = Some(format!("Sortie audio indisponible : {error}"));
      shared.loading.store(false, Ordering::Relaxed);
      shared.playing.store(false, Ordering::Relaxed);
      return;
    }
  };
  sink.set_speed(bits_f32(shared.speed.load(Ordering::Relaxed)).clamp(0.5, 2.));
  sink.append(safe);
  if autoplay {
    sink.play();
    shared.playing.store(true, Ordering::Relaxed);
  } else {
    sink.pause();
    shared.playing.store(false, Ordering::Relaxed);
  }
  shared.loading.store(false, Ordering::Relaxed);
  *current = Some(Playback {
    sink,
    index,
    duration_ms,
  });
}

fn download_to_cache(url: &str, target: &Path) -> Result<(), String> {
  let client = reqwest::blocking::Client::builder()
    .user_agent(format!("Liner/{} (desktop)", super::VERSION))
    .connect_timeout(Duration::from_secs(6))
    .timeout(Duration::from_secs(30))
    .build()
    .map_err(|e| e.to_string())?;
  let response = client.get(url).send().map_err(|e| e.to_string())?;
  if !response.status().is_success() {
    return Err(format!("HTTP {}", response.status().as_u16()));
  }
  let bytes = response.bytes().map_err(|e| e.to_string())?;
  if bytes.is_empty() || bytes.len() > 40 * 1024 * 1024 {
    return Err("réponse vide ou trop volumineuse".into());
  }
  if let Some(parent) = target.parent() {
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
  }
  let temp = target.with_extension("part");
  fs::write(&temp, &bytes).map_err(|e| e.to_string())?;
  fs::rename(&temp, target).map_err(|e| e.to_string())?;
  Ok(())
}

/// Source enveloppée : fondu d'entrée, gain lissé et limiteur de crête.
struct SafeSource<S> {
  inner: S,
  shared: Arc<Shared>,
  smooth_gain: f32,
  envelope: f32,
  fade_pos: u32,
  fade_len: u32,
}

impl<S: Source<Item = f32>> SafeSource<S> {
  fn new(inner: S, shared: Arc<Shared>) -> Self {
    let rate = inner.sample_rate().max(8_000) as f32;
    let channels = inner.channels().max(1) as f32;
    let fade_len = (rate * channels * 0.035) as u32; // 35 ms
    let smooth_gain = bits_f32(shared.gain.load(Ordering::Relaxed));
    Self {
      inner,
      shared,
      smooth_gain,
      envelope: 0.,
      fade_pos: 0,
      fade_len,
    }
  }
}

impl<S: Source<Item = f32>> Iterator for SafeSource<S> {
  type Item = f32;

  fn next(&mut self) -> Option<f32> {
    let sample = self.inner.next()?;
    let target = bits_f32(self.shared.gain.load(Ordering::Relaxed)).clamp(0., 1.5);
    // rampe douce du gain : ~25 ms, évite les sauts de volume
    self.smooth_gain += (target - self.smooth_gain) * 0.0015;
    if (target - self.smooth_gain).abs() < 0.0005 {
      self.smooth_gain = target;
    }
    let fade = if self.fade_pos < self.fade_len {
      self.fade_pos += 1;
      self.fade_pos as f32 / self.fade_len.max(1) as f32
    } else {
      1.
    };
    let out = sample * self.smooth_gain * fade;
    if self.shared.limiter.load(Ordering::Relaxed) {
      let ceiling = bits_f32(self.shared.ceiling.load(Ordering::Relaxed)).clamp(0.5, 1.);
      let peak = out.abs();
      // suivi d'enveloppe : attaque instantanée, relâchement ~120 ms
      self.envelope = if peak > self.envelope {
        peak
      } else {
        self.envelope * 0.9992 + peak * 0.0008
      };
      let reduction = if self.envelope > ceiling {
        ceiling / self.envelope
      } else {
        1.
      };
      // pente douce autour du plafond pour éviter la distorsion du talon
      let soft = if peak > ceiling * 0.94 && peak > 0. {
        (peak / ceiling).tanh() * ceiling / peak
      } else {
        1.
      };
      let total = (reduction * soft).min(1.);
      self
        .shared
        .reduction
        .store(f32_bits(reduction), Ordering::Relaxed);
      Some((out * total).clamp(-1., 1.))
    } else {
      self.shared.reduction.store(f32_bits(1.), Ordering::Relaxed);
      Some(out.clamp(-1., 1.))
    }
  }
}

impl<S: Source<Item = f32>> Source for SafeSource<S> {
  fn current_frame_len(&self) -> Option<usize> {
    self.inner.current_frame_len()
  }
  fn channels(&self) -> u16 {
    self.inner.channels()
  }
  fn sample_rate(&self) -> u32 {
    self.inner.sample_rate()
  }
  fn total_duration(&self) -> Option<Duration> {
    self.inner.total_duration()
  }
  fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
    let result = self.inner.try_seek(pos);
    if result.is_ok() {
      self.envelope = 0.;
    }
    result
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn shared_with(gain: f32, limiter: bool, ceiling: f32) -> Arc<Shared> {
    Arc::new(Shared {
      position_ms: AtomicU64::new(0),
      duration_ms: AtomicU64::new(0),
      playing: AtomicBool::new(true),
      loading: AtomicBool::new(false),
      gain: AtomicU32::new(f32_bits(gain)),
      speed: AtomicU32::new(f32_bits(1.)),
      limiter: AtomicBool::new(limiter),
      ceiling: AtomicU32::new(f32_bits(ceiling)),
      reduction: AtomicU32::new(f32_bits(1.)),
      repeat: AtomicU32::new(0),
      shuffle: AtomicBool::new(false),
      track: RwLock::new(None),
      queue: RwLock::new(Vec::new()),
      index: AtomicU64::new(0),
      error: Mutex::new(None),
    })
  }

  struct Constant {
    value: f32,
    remaining: usize,
  }

  impl Iterator for Constant {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
      if self.remaining == 0 {
        None
      } else {
        self.remaining -= 1;
        Some(self.value)
      }
    }
  }

  impl Source for Constant {
    fn current_frame_len(&self) -> Option<usize> {
      None
    }
    fn channels(&self) -> u16 {
      1
    }
    fn sample_rate(&self) -> u32 {
      44_100
    }
    fn total_duration(&self) -> Option<Duration> {
      None
    }
  }

  #[test]
  fn limiter_keeps_peaks_under_the_ceiling() {
    let shared = shared_with(1.5, true, 0.9);
    // source constante à 0.9, amplifiée par 1.5 => 1.35 sans limiteur
    let source = Constant {
      value: 0.9,
      remaining: 8_000,
    };
    let mut safe = SafeSource::new(source, shared.clone());
    let mut peak: f32 = 0.;
    for _ in 0..8_000 {
      peak = peak.max(safe.next().unwrap().abs());
    }
    assert!(peak <= 0.91, "crête {peak}");
  }

  #[test]
  fn without_limiter_gain_can_exceed_unity() {
    let shared = shared_with(1.5, false, 0.9);
    let source = Constant {
      value: 0.5,
      remaining: 8_000,
    };
    let mut safe = SafeSource::new(source, shared);
    let mut peak: f32 = 0.;
    for _ in 0..8_000 {
      peak = peak.max(safe.next().unwrap().abs());
    }
    assert!(peak > 0.72, "crête {peak}");
    assert!(peak <= 0.76);
  }

  #[test]
  fn repeat_cycles_through_modes() {
    assert_eq!(Repeat::Off.cycle(), Repeat::All);
    assert_eq!(Repeat::All.cycle(), Repeat::One);
    assert_eq!(Repeat::One.cycle(), Repeat::Off);
  }
}
