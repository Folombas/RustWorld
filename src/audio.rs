//! Музыкальная система: Suno-треки с кроссфейдом по `TimeOfDayPhase`.
//!
//! План (см. `docs/AUDIO_AND_DAYNIGHT.md`):
//! - 4 трека: `assets/audio/suno/{morning,day,evening,night}.ogg`
//! - При смене фазы суток — плавный кроссфейд (lerp громкости, ~2 секунды).
//! - **Graceful fallback**: если аудиофайлы отсутствуют — тишина + один `warn!`.
//!   Игра не падает, старт не блокируется.
//!
//! Реализация использует два `AudioPlayer`/`AudioSink`:
//! текущий трек затухает, следующий нарастает. По завершении кроссфейда
//! старый трек despawn'ится.

use bevy::audio::{AudioPlayer, AudioSink, PlaybackSettings, Volume};
use bevy::prelude::*;

use crate::env::lighting::{DayCycle, TimeOfDayPhase};

/// Конфиг музыки.
#[derive(Resource, Debug, Clone)]
pub struct MusicConfig {
    /// Включена ли музыка вообще.
    pub enabled: bool,
    /// Длительность кроссфейда в секундах.
    pub crossfade_secs: f32,
    /// Базовая громкость (0.0–1.0).
    pub volume: f32,
}

impl Default for MusicConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            crossfade_secs: 2.0, // по решению пользователя
            volume: 0.5,
        }
    }
}

/// Состояние музыкального проигрывателя.
#[derive(Resource, Debug, Default)]
pub struct MusicPlayer {
    /// Текущая фаза (для отслеживания смены).
    pub current_phase: Option<TimeOfDayPhase>,
    /// Entity текущего трека (None если тишина/файла нет).
    pub current_track: Option<Entity>,
    /// Entity следующего трека во время кроссфейда.
    pub next_track: Option<Entity>,
    /// Прогресс кроссфейда [0.0, 1.0]. 1.0 = кроссфейд завершён.
    pub crossfade_progress: f32,
    /// Флаг: показан ли warning об отсутствии файлов (чтобы не спамить).
    pub warned_missing: bool,
}

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MusicConfig>()
            .init_resource::<MusicPlayer>()
            .add_systems(Update, update_music);
    }
}

/// Путь к треку для фазы (relative to assets/).
fn track_path(phase: TimeOfDayPhase) -> &'static str {
    phase.music_asset_path()
}

/// Основная система музыки: отслеживает смену фазы и управляет кроссфейдом.
fn update_music(
    time: Res<Time>,
    config: Res<MusicConfig>,
    cycle: Res<DayCycle>,
    asset_server: Res<AssetServer>,
    mut player: ResMut<MusicPlayer>,
    mut commands: Commands,
    mut sink_q: Query<&mut AudioSink>,
) {
    if !config.enabled {
        return;
    }

    let phase = cycle.phase();
    let dt = time.delta_secs();

    // ---detect phase change ---
    if player.current_phase != Some(phase) && player.next_track.is_none() {
        // Фаза изменилась и кроссфейда нет — начинаем новый.
        player.current_phase = Some(phase);

        // Проверяем, загружен ли трек для новой фазы.
        let path = track_path(phase);
        let handle: Handle<AudioSource> = asset_server.load(path);
        let loaded = asset_server.is_loaded_with_dependencies(&handle);

        if !loaded {
            if !player.warned_missing {
                warn!(
                    "audio: track '{}' not found; music disabled (silence fallback)",
                    path
                );
                player.warned_missing = true;
            }
            // Fallback: тишина. Не спавним ничего.
            return;
        }

        // Спавним следующий трек с громкостью 0 (начало кроссфейда).
        let next_entity = commands
            .spawn((
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
            ))
            .id();

        player.next_track = Some(next_entity);
        player.crossfade_progress = 0.0;
    }

    // --- crossfade in progress ---
    if let Some(next_entity) = player.next_track {
        player.crossfade_progress =
            (player.crossfade_progress + dt / config.crossfade_secs.max(0.01)).min(1.0);
        let t = player.crossfade_progress;
        let (vol_current, vol_next) = crossfade_volumes(t, config.volume);

        // Fade in next track: 0 → config.volume
        if let Ok(mut sink) = sink_q.get_mut(next_entity) {
            sink.set_volume(Volume::Linear(vol_next));
            sink.play();
        }

        // Fade out current track: config.volume → 0
        if let Some(current_entity) = player.current_track
            && let Ok(mut sink) = sink_q.get_mut(current_entity)
        {
            sink.set_volume(Volume::Linear(vol_current));
        }

        // Кроссфейд завершён?
        if t >= 1.0 {
            // Despawn старого трека.
            if let Some(current_entity) = player.current_track.take() {
                commands.entity(current_entity).despawn();
            }
            // Следующий становится текущим.
            player.current_track = Some(next_entity);
            player.next_track = None;
            player.crossfade_progress = 1.0;
        }
    }
}

/// Вспомогательная функция для тестов: вычисляет громкость при кроссфейде.
/// `t` — прогресс [0, 1], `base` — базовая громкость.
/// Возвращает (volume_current, volume_next).
pub fn crossfade_volumes(t: f32, base: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    (base * (1.0 - t), base * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_music_config_defaults() {
        let config = MusicConfig::default();
        assert!(config.enabled);
        assert!((config.crossfade_secs - 2.0).abs() < 1e-6);
        assert!((config.volume - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_crossfade_volumes_start() {
        // t=0: current = base, next = 0
        let (cur, next) = crossfade_volumes(0.0, 0.5);
        assert!((cur - 0.5).abs() < 1e-6);
        assert!((next - 0.0).abs() < 1e-6);
    }

    #[test]
    fn test_crossfade_volumes_mid() {
        // t=0.5: current = base/2, next = base/2
        let (cur, next) = crossfade_volumes(0.5, 0.5);
        assert!((cur - 0.25).abs() < 1e-6);
        assert!((next - 0.25).abs() < 1e-6);
    }

    #[test]
    fn test_crossfade_volumes_end() {
        // t=1: current = 0, next = base
        let (cur, next) = crossfade_volumes(1.0, 0.5);
        assert!((cur - 0.0).abs() < 1e-6);
        assert!((next - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_crossfade_volumes_clamped() {
        // t вне [0,1] must clamp
        let (cur, next) = crossfade_volumes(-1.0, 0.5);
        assert!((cur - 0.5).abs() < 1e-6);
        assert!((next - 0.0).abs() < 1e-6);

        let (cur, next) = crossfade_volumes(2.0, 0.5);
        assert!((cur - 0.0).abs() < 1e-6);
        assert!((next - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_music_player_default() {
        let player = MusicPlayer::default();
        assert!(player.current_phase.is_none());
        assert!(player.current_track.is_none());
        assert!(player.next_track.is_none());
        assert!((player.crossfade_progress - 0.0).abs() < 1e-6);
        assert!(!player.warned_missing);
    }

    #[test]
    fn test_track_paths() {
        assert_eq!(track_path(TimeOfDayPhase::Night), "audio/suno/night.ogg");
        assert_eq!(
            track_path(TimeOfDayPhase::Morning),
            "audio/suno/morning.ogg"
        );
        assert_eq!(track_path(TimeOfDayPhase::Day), "audio/suno/day.ogg");
        assert_eq!(
            track_path(TimeOfDayPhase::Evening),
            "audio/suno/evening.ogg"
        );
    }
}
