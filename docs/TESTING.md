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

## Что НЕ покрыто тестами (и почему)

- **GPU readback / реальный рендер**: скриншоты через Bevy API зависали в wgpu 30
  (депрекейчены); визуальная проверка — вручную через `xwd`+`ffmpeg` (README «Скриншоты»).
- **Real FPS на железе**:shared-машина шумная (±20 %); замеры — вручную, см. отчёты сессий.
- **Headless ECS-прогон полного App**: требует render-плагинов; покрывается ручным
  запуском. Unit-тесты покрывают чистую логику (план, симуляции, математика, CLI).
- **Физика/коллизии**: отсутствуют в проекте (см. SPECIFICATION §6) — тестировать нечего.

## Добавление новых тестов

- Чистая логика → unit-тест в модуле (`#[cfg(test)] mod tests`).
- Файлы/ассеты → `tests/assets.rs`.
- Не используйте `SystemTime::now()` и несидированный RNG в тестируемом коде:
  генераторы детерминированы через `DEFAULT_SEED`.
