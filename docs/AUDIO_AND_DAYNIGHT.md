# Аудио и цикл суток — RustWorld

Документация музыкальной системы и 24-минутного цикла суток.
Статус: **реализовано** (код кроссфейда есть, аудиофайлы пока не подключены — fallback: тишина).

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

## Музыкальная система (реализована)

### Компоненты

- **`MusicConfig`** (resource) — `enabled`, `crossfade_secs` (2.0), `volume` (0.5)
- **`MusicPlayer`** (resource) — текущая фаза, текущий/следующий трек, прогресс кроссфейда
- **Плагин `AudioPlugin`** — в `src/audio.rs`, зарегистрирован в `main.rs`
- **Система `update_music`** — отслеживает смену `TimeOfDayPhase` и управляет кроссфейдом

### Как работает кроссфейд

1. При смене фазы (например, `Day` → `Evening`):
   - Спавнится новый `AudioPlayer` с треком новой фазы, громкость 0
   - Старый трек продолжает играть
2. В течение `crossfade_secs` (2 секунды):
   - Громкость нового трека: `lerp(0 → volume)`
   - Громкость старого трека: `lerp(volume → 0)`
3. По завершении:
   - Старый трек `despawn`
   - Новый трек становится текущим

### Graceful fallback

Если аудиофайлы отсутствуют (`assets/audio/suno/*.ogg` не exist):
- `warn!` выводится **один раз**
- Музыка молчит (тишина)
- Игра не падает, старт не блокируется
- При добавлении файлов позже — музыка автоматически заработает

### Пути к трекам

```
assets/audio/suno/
├── morning.ogg   ← placeholder (процедурный, CC0)
├── day.ogg       ← placeholder (процедурный, CC0)
├── evening.ogg   ← placeholder (процедурный, CC0)
└── night.ogg     ← placeholder (процедурный, CC0)
```

Текущие файлы — процедурные placeholder-лупа (20 сек, CC0), сгенерированные
локально. MusicPlayer уже загружает и проигрывает их с кроссфейдом 2 сек.

### Как заменить placeholder на реальные Suno-треки

1. **Сгенерируйте 4 трека через [Suno AI](https://suno.ai)**:
   - `morning`: "gentle acoustic morning, birds chirping, soft piano, peaceful"
   - `day`: "upbeat city ambience, light percussion, daytime"
   - `evening`: "warm sunset, mellow guitar, contemplative evening"
   - `night`: "dark ambient night, soft pads, quiet city at night"
2. **Конвертируйте в OGG** (Vorbis, ~20-30 сек loopable):
   ```bash
   ffmpeg -i suno_track.wav -c:a libvorbis -q:a 4 assets/audio/suno/morning.ogg
   ```
3. **Замените файлы** в `assets/audio/suno/` (те же имена: `morning.ogg`,
   `day.ogg`, `evening.ogg`, `night.ogg`).
4. **Перезапустите игру** — MusicPlayer автоматически подхватит новые треки
   с кроссфейдом 2 сек при смене `TimeOfDayPhase`.
5. **Обновите CREDITS.md** — укажите источник и лицензию новых треков.

Требования к трекам:
- Формат: OGG Vorbis (или WAV/MP3 — Bevy поддерживает все)
- Длительность: 20-60 сек (loopable, с fade in/out для бесшовного зацикливания)
- Громкость: нормализована к -14 LUFS ( MusicConfig.volume = 0.5 по умолчанию)

## План генерации Suno-треков (future work)

1. **Генерация**: 4 трека через [Suno AI](https://suno.ai) (2-4 минуты, loopable)
2. **Конвертация**: `.ogg` (Vorbis)
3. **Размещение**: `assets/audio/suno/{morning,day,evening,night}.ogg`
4. **Проверка**: перезапустить игру — музыка заработает автоматически

Примерные промпты для Suno:

| Фаза | Промпт |
|---|---|
| `morning` | "gentle acoustic morning, birds chirping, soft piano, peaceful" |
| `day` | "upbeat city ambience, light percussion, daytime" |
| `evening` | "warm sunset, mellow guitar, contemplative evening" |
| `night` | "dark ambient night, soft pads, quiet city at night" |
