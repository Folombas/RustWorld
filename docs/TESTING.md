# RustWorld — тестирование и проверки

Как запускать, что покрыто, какие бюджеты и что остаётся вне покрытия.
Актуально на 2026-12-25.

## Быстрый старт

```bash
./scripts/check.sh          # fmt + clippy (-D warnings) + все тесты
./scripts/check.sh --release # то же + cargo check --release
```

Отдельно:

```bash
cargo test                  # unit + интеграционные тесты ассетов
cargo test --test assets    # только контракты ассетов
cargo run -- --bench --exit-after 14   # замер FPS (нужен GPU и X11)
```

> Запуск игры и бенчмарков на этой машине требует `env -u LD_LIBRARY_PATH`
> (см. README, «Чёрный экран»).

## Структура тестов

### Unit-тесты (в модулях `src/`)

| Категория | Тесты | Что ловят |
|---|---|---|
| Детерминизм плана | `plan_is_deterministic_for_same_seed` | любой недетерминизм генератора города (регрессия = падение теста) |
| Контент зон | `plan_contains_all_zones` | исчезновение усадьбы/башен/ТЦ/фонтанов/статуй/панельных домов/мусора/грунтовых дорог |
| Perf guard | `plan_generation_stays_within_time_budget` | патологическая деградация генерации плана (> 1 с = регрессия) |
| Математика дня/ночи | `sun_elevation_is_finite_and_bounded_all_day`, `day_factors_stay_in_unit_range`, `sun_arc_*`, `smoothstep_*` | NaN/Inf, выход за [0,1] факторов света, сломанная дуга солнца |
| Симуляция воды | `simulation_is_deterministic_and_finite` | недетерминизм/NaN в CPU-симуляции воды |
| Парсеры | `springs_parser_*`, `plateau_mask_*`, `plateaus_are_built_up_*` | битые строки родников, маска плато |
| CLI | `screenshot_flag_fails_fast_with_deprecation`, `time_flag_freezes_clock_*`, `camera_flags_parse_vec3`, `no_flags_means_interactive_menu`, `help_returns_help_outcome` | регрессии `--screenshot` (должен падать с code 2, а не виснуть), парсинг флагов |
| Headless ECS | `headless_clock_advances_and_stays_in_range`, `headless_paused_clock_does_not_move`, `headless_clock_wraps_at_midnight` | реальный `advance_clock` в MinimalPlugins App: 600 обновлений без паник, инварианты часа |
| Контракты шейдеров | `tests/shaders.rs` (3 теста) | шейдеры exist/non-empty, entry points, uniform-контракт `sky_tint`, отсутствие ссылок на удалённый sky.wgsl |

### Интеграционные тесты ассетов (`tests/assets.rs`)

- Все обязательные файлы существуют и непустые: `height.bin`, `water.bin`,
  `springs.txt`, `trees.glb`, `cars/*.glb`, шейдеры `terrain.wesl`/`water.wesl`,
  фототекстуры (diff/nor_gl/arm для 6 семейств), шрифты.
- Бинарные гриды: magic `DLHM`/`DLWD`, сторона 257, ячейка 4 м, точный размер данных.

## Бюджеты производительности (регрессионные гарды)

| Показатель | Бюджет | Тест |
|---|---|---|
| Генерация `CityPlan` | < 1 с (факт ~40–90 мс) | `plan_generation_stays_within_time_budget` |
| FPS на GTX 1060 (debug) | измеряется вручную, цель 60 | `cargo run -- --bench --exit-after 14` |

## Скрипты

- `scripts/check.sh` — fmt + clippy `-D warnings` + все тесты
- `scripts/bench.sh [debug|release]` — бенчмарк: фиксированные ракурсы, warm-up,
  median / 1% low / max / avg (shared-машина шумная, сравнивайте медианы)
- `scripts/screenshot.sh <out.png> <cam> <look> [time] [fov]` — скриншот через
  X11 `xwd`+`ffmpeg` (замена депрекейченного `--screenshot`)

## Что НЕ покрыто тестами (и почему)

- **GPU readback / реальный рендер**: скриншоты через Bevy API зависали в wgpu 30
  (депрекейчены); визуальная проверка — `scripts/screenshot.sh` (xwd+ffmpeg).
  Автоматического GPU-теста нет: readback в этом стеке ненадёжен.
- **Real FPS на железе**: shared-машина шумная (±20 %); используйте `scripts/bench.sh`
  с медиана/1% low, отдельно debug и release.
- **Headless-прогон ПОЛНОГО App** (со всеми плагинами): требует render-device;
  покрывается headless-тестами ключевых систем (`advance_clock`) и ручным запуском.
  Полный headless App с рендером невозможен без GPU — документированное ограничение.
- **Физика/коллизии**: отсутствуют в проекте (см. SPECIFICATION §6) — тестировать нечего.
- **Teardown segfault при выходе**: pre-existing проблема Bevy/wgpu/NVIDIA driver,
  воспроизводится на базовом коммите; безопасного устранения в коде приложения нет —
  задокументировано как внешняя проблема стека.

## Добавление новых тестов

- Чистая логика → unit-тест в модуле (`#[cfg(test)] mod tests`).
- Файлы/ассеты → `tests/assets.rs`.
- Не используйте `SystemTime::now()` и несидированный RNG в тестируемом коде:
  генераторы детерминированы через `DEFAULT_SEED`.
