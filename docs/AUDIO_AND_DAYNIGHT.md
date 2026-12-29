# Аудио и цикл суток — RustWorld

Документация задела под музыкальное сопровождение и 24-минутный цикл суток.
Статус: **архитектурный задел** (код и тесты есть, аудиофайлы пока не подключены).

## 24-минутный цикл суток

### Математика

| Параметр | Значение |
|---|---|
| Реальное время полных суток | **24 минуты** (1440 секунд) |
| Игровых часов в сутках | 24 |
| Масштаб времени | **1 реальная секунда = 1 игровая минута** |
| Speed (игровых часов на реальную секунду) | `1/60 ≈ 0.01667` (`HOURS_PER_SECOND_24MIN`) |

Текущий speed по умолчанию (`HOURS_PER_SECOND_DEFAULT = 0.05`) даёт день за 8 минут.
Для 24-минутного цикла использовать `HOURS_PER_SECOND_24MIN`.

### 4 фазы суток

Фазы фиксированные по 6 игровых часов (по решению пользователя 2026-12-29):

| Фаза | Часы | Реальное время (при 24-min cycle) | Suno трек |
|---|---|---|---|
| `Night` | 0:00 – 6:00 | 0:00 – 6:00 (6 мин) | `night.ogg` |
| `Morning` | 6:00 – 12:00 | 6:00 – 12:00 (6 мин) | `morning.ogg` |
| `Day` | 12:00 – 18:00 | 12:00 – 18:00 (6 мин) | `day.ogg` |
| `Evening` | 18:00 – 24:00 | 18:00 – 24:00 (6 мин) | `evening.ogg` |

**Примечание:** фазы не идеально совпадают с реальным закатом (`SUNSET_HOUR=21`),
но дают равные 6-часовые интервалы для кроссфейда музыки.

### Код

- `TimeOfDayPhase` enum — в `src/env/lighting.rs`
- `DayCycle::phase()` — текущая фаза
- `TimeOfDayPhase::from_hour(hour)` — определение фазы по часу
- `TimeOfDayPhase::music_asset_path()` — путь к будущему треку
- `HOURS_PER_SECOND_24MIN` — в `src/config.rs`

## Музыка Suno — план

### Концепция

4 уникальных трека, сгенерированных через [Suno AI](https://suno.ai),
по одному на каждую фазу суток. Плавный кроссфейд при смене фазы.

| Фаза | Ожидаемое настроение | Примерный промпт для Suno |
|---|---|---|
| `morning` | Спокойное пробуждение, птицы, мягкие аккорды | "gentle acoustic morning, birds chirping, soft piano, peaceful" |
| `day` | Живой городской фон, лёгкий ритм | "upbeat city ambience, light percussion, daytime" |
| `evening` | Тёплый закат, меланхолия | "warm sunset, mellow guitar, contemplative evening" |
| `night` | Тихая ночь, атмосферный эмбиент | "dark ambient night, soft pads, quiet city at night" |

### План интеграции (future work)

1. **Генерация треков**: создать 4 трека через Suno AI (2-4 минуты каждый, loopable).
2. **Конвертация**: преобразовать в `.ogg` (Vorbis) для компактности.
3. **Размещение**: `assets/audio/suno/{morning,day,evening,night}.ogg`.
4. **Код подключения**:
   - Добавить `bevy_audio` feature (проверить, есть ли в `DefaultPlugins`).
   - Создать `MusicConfig` resource с handle'ами 4 треков.
   - Система: при смене `TimeOfDayPhase` — кроссфейд между треками
     (плавное затухание старого + нарастание нового, ~2-3 секунды).
   - **Fallback**: если файлы не exist — тишина (не падать, не логировать ошибку каждй кадр).
5. **Настройки**: громкость музыки, возможность отключить (M key?).

### Пути к будущим ассетам

```
assets/audio/suno/
├── morning.ogg
├── day.ogg
├── evening.ogg
└── night.ogg
```

Эти пути уже захардкожены в `TimeOfDayPhase::music_asset_path()`.

## Тесты

Тесты для `TimeOfDayPhase` в `src/env/lighting.rs`:
- `time_of_day_phase_boundaries` — граничные значения часов
- `time_of_day_phase_handles_wraparound` — часы вне [0, 24)
- `time_of_day_phase_no_nan_inf` — NaN/Inf не падают
- `day_cycle_phase_method` — метод `DayCycle::phase()`
- `music_asset_paths_are_defined` — пути к трекам
- `hours_per_second_24min_is_correct` — математика 24-min cycle
