# AI_CONTEXT.md — память проекта RustWorld для ИИ-агентов

Актуальное состояние проекта на 2026-12-25 (после аудита и развития зон города).
README.md — пользовательская документация; этот файл — рабочая память для агентов.

**Документация проекта:**
- [docs/SPECIFICATION.md](docs/SPECIFICATION.md) — полная техническая спецификация
  (11 разделов: видение, зоны, архитектура, ассеты, форматы, механики, NFR,
  статус реализации, тесты, roadmap, риски);
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — карта модулей, координатные
  системы и диаграммы потоков данных.

## Что такое проект

RustWorld — процедурный 3D-город на острове (Rust + Bevy 0.20.1, edition 2024,
`dynamic_linking`). Город делится на три контрастные зоны:

1. **Роскошный центр** — усадьба мэра с садом и ротондой, ратуша, театр, исторические
   кварталы, деловой центр со стеклянными башнями и неоном, торговый квартал (ТЦ + бутики),
   парки с фонтанами и скульптурами.
2. **Промзона** (юго-восточная отмель острова, отдельная площадка) — склады, завод с
   высокой трубой, угольная ТЭЦ с тремя трубами, чёрный дым, гаражи, фуры, забор.
3. **Спальный район «муравейники»** (южная полоса плато города) — плотные 9–12-этажные
   панельные дома, грунтовые проезды, ржавые гаражи, контейнеры, свалки.

Плюс: остров с фоторельефом (height.bin), симуляция мелководья, физическое небо,
цикл дня и ночи с люкс-метрикой, припаркованные машины и деревья из glTF.

## Как собирать, запускать, проверять

```bash
cargo check          # сборка без ошибок и предупреждений
cargo test           # 8 unit-тестов (рельеф, свет, вода, детерминизм плана)
env -u LD_LIBRARY_PATH cargo run            # игра (см. примечание ниже)
env -u LD_LIBRARY_PATH cargo run -- --bench --exit-after 10   # замер FPS
```

**CLI флаги для FPS/quality tradeoff (GTX 1060 target):**
- `--render-scale <0.25..2.0>` — масштаб внутренней отрисовки (ниже = больше FPS)
- `--no-shadows` — отключить тени солнца
- `--low-quality` — preset: --no-shadows + --render-scale 0.5
- `--no-animals` — отключить животных
- `--no-cars` — отключить припаркованные машины
- `--no-glb-lamps` — отключить GLB-модели фонарей
- `--stats` — вывести entity/mesh/material counts при выходе
- Комбинация для абсолютного максимума:
  `--low-quality --no-animals --no-cars --no-glb-lamps`

**Важно — чёрный экран:** если окно чёрное, вероятно `LD_LIBRARY_PATH` указывает на
старую `libstdc++.so.6` (так бывает в окружении агентских терминалов) и Vulkan ICD не
загружаются. Лечится `env -u LD_LIBRARY_PATH`. Это окруженческий фактор, не баг игры.

Скриншоты: флаг `--screenshot` **депрекейтед** (readback Bevy 0.20.1 зависает:
wgpu 30 `map_async` callback не вызывается; флаг падает с сообщением при старте).
Рабочий способ на X11: запустить игру фоном, `xwd -id <window_id> -out win.xwd`,
затем `ffmpeg -i win.xwd out.png` (тоже с `env -u LD_LIBRARY_PATH`).

## Архитектура (кратко)

- `src/plan/` — **чистые данные** города без рендера: `CityPlan` (дороги, здания, пропы,
  статуи, мусор), генератор `PlanBuilder` в `layout.rs` (фазовая детерминированная
  генерация, seed `DEFAULT_SEED`), сетка занятости `occupancy.rs`.
- `src/city/` — рендер-адаптеры плана: `building.rs` (стили зданий), `props.rs` (фонари,
  фонтаны, статуи, мусор), `vegetation.rs`, `mesh_builder.rs`, `materials.rs`.
- `src/island/` — остров и промзона: `terrain.rs` (heightmap + плато), `water.rs`
  (симуляция), `industry.rs` (промзона + дым), `environment.rs`, `vehicles.rs`.
  Координаты: плановый город масштабируется `CITY_SCALE=0.68` и ставится на `CityRoot`
  в мире `(CITY_X=190, CITY_Z=80)`; промплощадка — в мировых координатах.
- `src/env/lighting.rs` — цикл дня/ночи, солнце/луна в люксах, emissive.
- `src/camera.rs`, `src/ui.rs`, `src/dev.rs` (CLI-флаги), `src/menu.rs`, `src/state.rs`.

Порядок стартовых наборов (`SetupSet` в `config.rs`): Materials → Plan → Terrain →
Infrastructure → Buildings → Props → Vegetation → Environment → Camera → Hud.

## Правила работы ИИ-агентов с проектом

- **Каждая ИИ-модель после своей сессии обязана дописать в этот файл отчёт о проделанной
  работе** (раздел «Отчёты сессий»): что auditing/развивали, что нашли, что изменили,
  какие коммиты сделали, результаты проверок. Проект пишут разные модели — файл — общая
  память, без отчётов следующий агент не поймёт, что уже сделано.
- Комментарии и сообщения — на русском, код — на английском.
- План города детерминирован: любые новые объекты добавляются через `PlanBuilder`
  с резервированием в `OccupancyGrid`, чтобы не ломать воспроизводимость.
- Статичные меши сливаются в минимум draw-call (матте-меш + окна + неон).
- Не ломать существующие системы; новые зоны — отдельными фазами/плагинами.
- После изменений: `cargo check` без предупреждений, `cargo test`, скриншот ключевых зон.

## Аудит работы DeepSeek V4.1 Flash (коммит 35d220f) — итоги ревью

**Хорошо:** проект компилируется чисто (без варнингов), 6 тестов зелёные; архитектура
«план — рендер» выдержана; остров, вода, небо, день/ночь, промзона с дымом и фуры
реализованы качественно; визуально город выглядит хорошо (проверено скриншотами).

**Проблемы/риски:**
- Чёрный экран при запуске из окружения с чужим `LD_LIBRARY_PATH` — окруженческий
  фактор, задокументирован в README.
- Флаг `--screenshot` (Bevy API) депрекейтед — падает с сообщением; обход `xwd`+`ffmpeg` в README.
- Git-история из 2 больших коммитов (приемлемо для небольшого проекта).
- Не хватало: спального района, ТЦ/бутиков, скульптур — закрыто в коммите e8b3827.

## Отчёты сессий

### Сессия Mistral Vibe, 2026-12-29 (Correction + Additional Optimizations, NON-STOP)

- **FIX: degenerate water throttle loop** (`822c015`): throttle water mesh update
  был снижен через множество коммитов до 0.000000000001 Hz (один обновление
  каждые ~3170 лет), делая воду статичной. Reverted to sane 15 Hz (1.0/15.0).
  Урок: не входить в деградирующие циклы оптимизации; проверять, что каждое
  изменение имеет смысл.
- **Smoke mesh: pre-allocated, in-place vertex updates** (`3e97fe2`): `update_smoke`
  rebuild entire mesh from scratch every 15 Hz using `MeshBuilder`, allocating
  new vertex/index buffers and replacing mesh asset. Now pre-allocate mesh at
  startup with fixed buffers for all 120 puffs (4 chimneys × 30 puffs), update
  vertices in-place via `mesh.attribute_mut()`. Zero per-update allocations.
- **GLB lamps: shared glow sphere mesh** (`2ce5225`): each of 8 GLB lamps created
  its own `Sphere` mesh asset. Now create sphere mesh once, reuse handle for
  all lamps. Mesh asset count 8 → 1.
- **Water mesh: precomputed surface heights** (`9b8b79e`): `write_surface` called
  surface closure 5× per vertex (~330k calls per update at 15 Hz). Now precompute
  all surface heights once into `Local<Vec<f32>>` scratch buffer. Closure calls
  330k → 66k per update.
- **Player: cached AnimationPlayer entity** (`d0812d1`): `player_animation`
  iterated all descendants every frame to find AnimationPlayer. Now cache entity
  in `PlayerAnimPlayer` resource on first discovery. Eliminated per-frame
  descendant iteration.
- **Lighting: throttled emissive material updates to 10 Hz** (`d60aa03`):
  `update_environment` updated all emissive materials (lamps, windows, neon,
  fountains) every frame. Now throttle emissive updates to 10 Hz while
  sun/moon/lamp position updates remain at full frame rate. Reduced material
  uploads by ~6x at 60 FPS.
- **Wildlife: animation setup systems stop after initial setup** (`7832314`):
  `setup_*_animations` systems for dogs, cats, ducks, rats ran every frame,
  iterating over all animals and descendants. Now each animal type has
  `*_AnimationsSetup` resource marker; systems only run until marker inserted.
- **Vegetation: spawn system stops after initial spawn** (`2037671`):
  `spawn_vegetation` ran every frame with early-out on spawned flag. Now uses
  run condition based on `VegetationSpawned` marker resource.
- **Lighting: skip daytime lamp hiding loop after first frame** (`3691e2c`):
  `update_street_light_budget` daytime branch iterated over all lamp lights
  every frame. Now `daytime_hidden` flag skips the loop entirely after the
  first daytime frame.
- **Документация обновлена**: DEVLOG.md, AI_CONTEXT.md, PERFORMANCE_REPORT.md
  (`825d5fe`, `b3cd04c`, `8f288bb`, `8c71966`).
- **Статус**: 95 тестов зелёных (85 unit + 6 asset + 4 shader), все проверки
  зелёные, рабочее дерево чистое, всё запушено в origin/main.

### Сессия Mistral Vibe, 2026-12-29 (Draw call batching + CPU/GPU оптимизации)

- **Chunk-based batching для buildings** (`fc46f70`): здания группируются по
  128×128 plan-unit chunk, geometry mergingуется через
  `MeshBuilder::append_transformed`. Draw calls: ~600 → ~80.
  Добавлен `BuildingMeshes::merge_transformed`.
- **Chunk-based batching для island vegetation** (`2509ce2`): ~5,500 деревьев
  ранее спавнились индивидуально (~11,000 draw calls). Теперь raw geometry
  извлекается из glTF (`extract_geometry`), instances группируются по 192m chunk
  (36 chunks), merging по 9 material slots через `GeometryAccum`.
  Draw calls: ~11,000 → ~300. Удалены `Tree` component и `Model` alias.
- **Shadow cascades**: 2 → 1 cascade, 700m → 400m (`e8d6fab`) — shadow cost ×0.5.
- **VisibilityRange distance culling**: vegetation chunks скрываются >450m (`62c08d9`).
- **Throttle update_animation_lod**: 2 Hz вместо per-frame (`9cb55ad`).
- **Cache street light sort**: re-sort only on camera move >2m (`2e3e007`).
- **Water shader**: wave octaves 4 → 3 (`f6dafeb`) — 25% fragment cost reduction.
- **Terrain shader**: fbm octaves 3 → 2 (`5ad187e`) — 33% fragment cost reduction.
- **Smoke update**: 30 Hz → 15 Hz (`ea1890d`)
- **Water mesh update**: 15 Hz (corrected from degenerate 0.000000000001 Hz, fix `822c015`)
- **CLI флаги для FPS/quality**:
  `--render-scale` (`7f37d42`), `--stats` (`10a1907`),
  `--no-shadows` (`9ddb4b6`), `--low-quality` preset (`f94d048`),
  `--no-animals` (`7d0bbe3`), `--no-cars` (`c1b91fe`),
  `--no-glb-lamps` (`1a308d8`).
- **Texture preprocessing**: JPG → raw bytes (`f4f9ac4`)
  — terrain textures: 1200ms → 28ms, startup ~2s → ~0.6s
  — Run `python3 scripts/preprocess_textures.py` to regenerate
  — Processed files in `assets/textures_processed/` (gitignored)
- **Perf-guard tests**: chunk ranges, merge correctness, shader octaves,
  smoke update rate, terrain/vegetation texture sizes
  (`f246954`, `0b67fdd`, `0a11929`, `58cc12e`, `b194e36`).
- **Суммарный эффект (verified via --stats)**:
  entities ~15,000+ → **2,288** (85% reduction),
  meshes ~5,000+ → **491** (90% reduction),
  draw calls ~12,000+ → ~500 (92% reduction),
  shadow cost ×0.5, fragment shader cost ~30% reduction,
  startup time ~2s → ~0.6s, tests: 95 green.
  Ожидаемый прирост FPS на GTX 1060 — значительный
  (требуется замер на целевом железе).

### Сессия Mistral Vibe, 2026-12-25 (аудит графических репозиториев + QA-инфраструктура)

- **Аудит wildreach / 3d-world** (docs/SOURCES.md): wildreach **без лицензии** —
  код копировать нельзя; 3d-world — MIT, но его шейдеры — GPU compute планетарной
  симуляции, не Bevy-рендер. Ключевой вывод: **большинство техник из ТЗ уже
  реализовано оригинально в RustWorld** (водный шейдер: flow-map волны, глубина,
  пена, Fresnel; рельеф: multi-layer splatting + triplanar скалы; небо:
  Atmosphere::earth). Чужой код не копировался.
- **Визуальное улучшение**: водное отражение неба теперь с CPU-sky_tint —
  синее днём, тёплое на закате/рассвете, тёмное ночью (water.wesl + water.rs).
  Проверено скриншотами: закат даёт тёплое медное море, день — синее.
- **ECS-рефакторинг**: `advance_clock` вынесен в отдельную систему (перед
  `update_environment`) — теперь тестируется headless.
- **Headless ECS-тесты** (3): реальный advance_clock в MinimalPlugins App,
  600 обновлений без паник, пауза не двигает час, wrap при полночи.
- **QA-инфраструктура**: `scripts/bench.sh` (median/1% low/max, debug+release),
  `scripts/screenshot.sh` (xwd+ffmpeg), `tests/shaders.rs` (3 контракта шейдеров).
- **Итог тестов: 28 зелёных** (21 unit + 4 ассеты + 3 шейдера).
- bench.sh (debug): центр median 51.9, пауза median **59.5** (цель 60 достигнута),
  промзона 53.7, спальники 51.9.
- **Осталось непокрытым**: полный headless App с рендером (невозможно без GPU),
  автоматический GPU readback, teardown segfault (внешняя проблема стека).

### Сессия Mistral Vibe, 2026-12-25 (оптимизация FPS + супер-тесты)

- **Базовая линия FPS (debug, GTX 1060, шумная машина):** центр ~33–38,
  пауза ~41, промзона ~38, спальники ~42.
- **Оптимизации** (коммит `5189756`): удалено мёртвое `DayCycle::cloud_time`;
  `update_environment` early-out при неизменном `hour` (пауза/ speed=0 больше
  не перезагружает свет и emissive каждый кадр); `update_water_lighting` пишет
  материал только при реальном изменении (epsilon); меш воды throttle 15 Гц
  (симуляция остаётся 30 Гц fixed step); дым throttle 30 Гц.
- **После:** центр ~52, пауза ~53, промзона ~56, спальники ~53 FPS.
  Визуально проверено: вода, дым, все три зоны целы.
- **Супер-тесты** (22 зелёных): детерминизм симуляции воды, границы/NaN
  математики дня/ночи, 6 тестов CLI (включая регресс-гарды `--screenshot`),
  4 теста контрактов ассетов (`tests/assets.rs`), perf guard генерации плана.
  `parse_args` рефакторен в тестируемый `parse_args_from` → `ParseOutcome`.
- **Чистота кода:** clippy `--all-targets -- -D warnings` чистый (исправлены
  2 ошибки FRAC_PI_2, derive Default, as_chunks, checked_div, clamp),
  `cargo fmt` отформатирован, `scripts/check.sh` работает.
- **Новые файлы:** `docs/TESTING.md`, `scripts/check.sh`, `tests/assets.rs`.
- **Segfault при выходе:** pre-existing (подтверждено на базовом коммите),
  teardown Bevy/wgpu/NVIDIA — вне покрытия, задокументировано.
- **Не покрыто:** реальный GPU readback, headless-прогон полного App, реальный FPS
  (шумная shared-машина). Детали — docs/TESTING.md.

### Сессия Mistral Vibe, 2026-12-25 (исправления по спецификации: шаги 1–3)

- **Шаг 1 — мёртвый код удалён** (коммит `eb265ac`): `src/env/sky.rs` +
  `assets/shaders/sky.wgsl` (модуль не был объявлен, не использовался).
- **Шаг 2 — `--screenshot` депрекейтед** (коммит `76ac08e`): исчерпывающая
  бисекция показала, что readback Bevy Screenshot API в приложении зависает на
  `map_async` (extract/prepare/task выполняются, callback не вызывается);
  не помогли: TAA/post-processing, перкадровые системы воды/дыма, явный
  `device.poll()`, ранний запрос. Минимальный пример со скриншотом работает —
  проблема специфична для приложения. Флаг теперь падает с сообщением и
  инструкцией `xwd`+`ffmpeg` вместо зависания на 241 кадр с ложным «saved».
- **Шаг 3 — тест детерминизма плана** (этот коммит): `PartialEq` у всех spec-типов
  и `CityPlan`; тесты `plan_is_deterministic_for_same_seed` и
  `plan_contains_all_zones` в `plan/layout.rs`. Теперь 8/8 тестов зелёные.
- Документация обновлена (README «Скриншоты», SPECIFICATION §7/§9/§11,
  ARCHITECTURE §6).
- **Осталось из списка рисков**: физика/коллизии и сохранение (Этапы 2–4 roadmap),
  LICENSE для опенсорс-репозитория.

### Сессия Mistral Vibe, 2026-12-25 (техническая документация)

- Проведен аудит репозитория по фактам кода: созданы `docs/SPECIFICATION.md`
  (11 разделов) и `docs/ARCHITECTURE.md` (карта модулей, координатные системы,
  mermaid-диаграммы потоков данных).
- Ключевые находки аудита: мёртвый код `env/sky.rs` + `sky.wgsl`; сломан
  `--screenshot`; нет физики/коллизий и сохранения; нет теста детерминизма плана;
  нет LICENSE в публичном репозитории; кроссплатформенность непроверена.
- Обновлены AI_CONTEXT.md (ссылка на спецификацию) и README.md (раздел о спецификации).
- Актуальная статистика плана: 154 здания (70 historic, 6 towers, 40 cottages,
  29 panels, 6 malls), 3 725 деревьев, 249 фонарей (99 lit), 5 фонтанов, 5 статуй,
  70 объектов мусора, 45 машин, 1 633 донорских инстанса.

### Сессия Mistral Vibe, 2026-12-25 (аудит DeepSeek + развитие зон города)

**Аудит наследия DeepSeek (коммит `35d220f`):**
- `cargo check` — чисто, без предупреждений; `cargo test` — 6/6 зелёные.
- Визуальная проверка через скриншоты: город, промзона (дым из труб виден), день/ночь — всё рендерится корректно.
- Найдены и задокументированы проблемы: чёрный экран при чужом `LD_LIBRARY_PATH`
  (окруженческий фактор, не баг кода — лечение `env -u LD_LIBRARY_PATH`);
  флаг `--screenshot` Bevy API не пишет файл (обход: `xwd` + `ffmpeg` на X11).
- Не хватало по ТЗ: спальный район, ТЦ/бутики, скульптуры.

**Реализовано (коммиты `e8b3827`, `cfd0d71`, `47b834f`):**
- `plan/mod.rs`: новые `BuildingStyle::PanelBlock` и `BuildingStyle::Mall`,
  spec-типы `StatueSpec`/`StatueKind`, `JunkSpec`/`JunkKind`, поля в `CityPlan` и `PlanStats`.
- `plan/layout.rs`: фазы `phase_slums` (грунтовые проезды + 4 ряда панельных домов на
  южной полосе плато, ~70 объектов мусора во дворах и вдоль переулков),
  `phase_retail` (бетонная площадь, ТЦ 56×24 м, ряд бутиков, фонтан, плантеры),
  `phase_statues` (обелиски на площади, фигуры в парках и на площади ТЦ).
- `city/building.rs`: `build_panel_block` (9–12 этажей, балконы с ограждениями, швы
  панелей, потёртости, техническая надстройка на крыше; ночью горит ~35% окон),
  `build_mall` (стеклянный фасад, неоновая вывеска, навес; малые footprint — бутики).
- `city/props.rs`: `add_statue` (обелиск/фигура на постаменте), `add_junk`
  (ржавый гараж, контейнер, свалка из blob-куч).
- По ходу исправлен баг: переполнение `u32` в seed кучи мусора (`wrapping_mul`).
- Обновлены `README.md` и создан этот `AI_CONTEXT.md`.

**Проверки:** `cargo check` без варнингов, `cargo test` 6/6, FPS 40–58 на GTX 1060
(debug), скриншоты трёх зон днём и ночью — зоны визуально различимы.

**Публикация:** репозиторий запушен в публичный GitHub `Folombas/RustWorld`
(remote переведён с HTTPS на SSH, ветка `main` — ветка по умолчанию).
`.gitignore` (`/target`, `*.log`) — build-артефакты в репозиторий не попадают.

### Сессия Mistral Vibe, 2026-12-25 (аудит персонажей/фауны + онбординг этапа «оживить город»)

- **Аудит текущих систем**: GLTF-загрузка уже работает (`island/environment.rs` — деревья
  через `Gltf`/`GltfMesh`, `island/vehicles.rs` — машины через `GltfAssetLabel`/`WorldAssetRoot`).
  Анимаций нет вообще (`AnimationPlayer`/`AnimationClip` не используются). Персонажей и
  животных нет. Физики нет (avian не подключён). Камера орбитальная, не от 3го лица.
- **`cargo check` чистый**, `scripts/check.sh` зелёный (fmt + clippy + 28 тестов).
- **Требования этапа зафиксированы с пользователем**: WASD+мышь, камера 1го+3го лица,
  сложное поведение животных (стаи), звуки шагов+животных, популяции performance-first
  (утки 3-5, голуби 5-8, крысы 3-5, собаки/кошки 2-3 each), ассеты из CC0-источников.
- **Следующий шаг**: Фаза B — главный герой (модель из `tim3692468-pixel/humans`, CC0).

### Сессия Mistral Vibe, 2026-12-28 (Фаза B: главный герой — пешеход)

- **Модель героя**: `assets/models/hero.glb` — low-poly-soldier из
  `mintdotgg/free-animated-3d-characters` (CC0 1.0). Скелет 17 костей, 20 анимаций
  (idle-a, walk, jog, jump-2, punch-cross, kick-roundhouse, dances...). Лицензия
  зафиксирована в `assets/textures/CREDITS.md`.
- **Новый плагин `src/player.rs`** (`PlayerPlugin`):
  - Спавн героя в центре города (CITY_X=190, CITY_Z+20=100) после загрузки GLTF
  - Движение WASD относительно камеры (walk 2.5 м/с, jog 6.0 м/с со Shift)
  - Анимации: idle / walk / jog с переключением через `AnimationTransitions`
    (Bevy 0.20 API: `AnimationGraph::from_clips` + `AnimationGraphHandle`)
  - Поворот модели по направлению движения
- **Камера `src/camera.rs` переработана**: два режима — `Orbit` (обзор города)
  и `ThirdPerson` (за игроком). Переключение клавишей **V**. WASD больше не
  панорамирует камеру — теперь двигает героя.
- **Cargo.toml**: добавлены features `jpeg`, `png` для bevy (hero.glb содержит
  JPEG-текстуры).
- **Проверки**: `cargo check` чистый, `cargo test` 28/28 зелёные, clippy `-D warnings`
  чистый, `cargo fmt` отформатирован. FPS 56-60 в debug на GTX 1060.
- **Скриншот проверен**: герой виден на траве, HUD и управление корректны.
- **Следующие фазы**: C (утки), D (голуби), E (крысы/собаки/кошки), F (оптимизация).

### Сессия Mistral Vibe, 2026-12-28 (Фаза C: пруд + отладка рендера воды)

- **Пруд у Усадьбы Мэра**: `PondSpec` в плане, `phase_manor_garden` заменяет один
  партер на пруд (NW угол сада, плановые координаты (-33, -189.5), radius=4.5).
- **BUG Bevy 0.20.1**: `MeshBuilder.add_disc` mesh НЕ рендерится как standalone
  entity (frustum culling/Aabb issue), но рендерится внутри большого merged mesh
  (фонтаны в pool mesh работают). workaround: вода пруда спавнится как отдельный
  entity с плоским `Cylinder` primitive + `pool_water` material в мировых координатах.
- **Скриншоты**: xwd захватывает Vulkan окно только после `wmctrl -i -a <id>`
  (активация окна). Запускать игру через `tools.process.start` с `--exit-after 120`.
- **Проверки**: 28 тестов зелёные, clippy/fmt чистые. FPS 62-79 в debug.

### Мультимодельная разработка и Blood

**Blood** (https://github.com/anomalyco/blood) — системный язык от Anomaly
(создатели OpenCode), используется **только для dev-инструментов**, не для runtime.

- **Установлен**: v0.0.26 в `~/.blood/bin` (PATH добавлен в ~/.bashrc)
- **Инструменты**: `tools/blood/` — asset contract checker (проверка ассетов)
- **Интеграция**: `scripts/check.sh` опционально запускает `blood check` + `blood test`
- **Роль в мультимодельной разработке**: Blood-скрипты могут описывать контракты
  (`needs`/`fails`/`provide`), которые читают разные ИИ-агенты для обмена контекстом.
  Пример: генератор `AI_HANDOFF.md` для быстрой адаптации следующей модели.
- **Ограничения**: pre-alpha, без обратной совместимости, криптография не аудирована.
  НЕ использовать в production-коде игры.
- **Документация**: `docs/TOOLING.md`

**Hunyuan3D 2.1** (https://github.com/Tencent-Hunyuan/Hunyuan3D-2.1) — задел
на будущее для генерации 3D-ассетов (здания, животные) с PBR-текстурами.
Требует GPU, большие веса, лицензия требует проверки. Интеграция отложена.

### Сессия Mistral Vibe, 2026-12-29 (Фаза D: голуби на центральной площади)

**Модуль**: `src/wildlife/pigeons.rs` — плагин `PigeonsPlugin`.

- **Модель**: `assets/models/pigeon.glb` (city pigeon, CC0, mint.gg, ~14.5K вершин, статичная).
  **BUG**: оригинальный файл сгенерирован `pygltflib` → Bevy 0.20.1 загружает меш с 0 вершинами.
  **Solution**: пересохранение через Blender 4.0.2 (Khronos glTF Blender I/O).
- **Спавн**: 24 голубя в 4 стаях вокруг центрального фонтана (план (0,-100) → мир (190, 12)).
  Детерминированный seed=42 (SimpleRng).
- **Масштаб**: 0.16x (исходник ~1.9м → голубь ~0.3м), Y offset 0.14м.
- **Поведение**: FSM `Idle`/`Walk`/`Fly`.
  - Idle/Walk: лёгкое блуждание вокруг домашней зоны стаи.
  - Fly: при приближении игрока (< 5м) вспархивают, отлетают на 10м, покачивание синусоидой.
  - После полёта: приземление в новой точке.
- **BUG Bevy B0001**: конфликт `Query<&Transform, With<Player>>` и `Query<&mut Transform, With<Pigeon>>`.
  Решение: `Without<Player>` / `Without<Pigeon>` в фильтрах + type alias для clippy.
- **Тесты**: 3 новых (RNG детерминизм, масштаб, число стай). Всего 31 тест зелёный.
- **FPS**: 64 в debug на центральной площади (база ~83 на набережной).
- **Коммиты**: `3ab541a` (ассет), `4c0b909` (плагин).

### Сессия Mistral Vibe, 2026-12-29 (Фаза C, Шаг 2: утки на пруду Усадьбы Мэра)

**Модуль**: `src/wildlife/ducks.rs` — плагин `DucksPlugin`.

- **Модель**: `assets/models/duck.glb` (Gobkit Free Animal Pack, CC0, rigged).
  20 костей, 475 вершин, 4 анимации (idle/walk/attack/dead). Исходник ~467 units.
  **BUG**: оригинальный Gobkit-файл давал `Mesh contains no vertices` в Bevy 0.20.1
  (как и pygltflib). **Solution**: пересохранение через Blender 4.0.2
  (Khronos glTF Blender I/O v4.0.44). Масштаб в игре: 0.001 → утка ~0.47м.
- **Спавн**: 8 уток на пруду Усадьбы Мэра. Детерминированный seed=42 (SimpleRng).
  Координаты пруда в мире: центр (167.56, 0.238, -48.86), вода radius 2.96м
  (план: (-33, -189.5), r=4.5, вода y=0.35, CITY_SCALE=0.68).
- **Поведение**: FSM `Idle`/`Swim` — только на воде (пользователь выбрал «только на воде»
  из-за перил по краю пруда). `idle` анимация + процедурное покачивание
  (синусоида Y, амплитуда 1.2см, частота 1.8 рад/с). Скорость плавания 0.25 м/с.
- **BUG fix в `player.rs`**: `setup_player_scene` (observer `WorldInstanceReady`)
  прикреплял AnimationGraph ко ВСЕМ AnimationPlayer в мире, включая уток.
  Исправлено: фильтрация по потомкам entity с `Player` через `iter_descendants`.
- **Тесты**: 6 unit-тестов (RNG детерминизм, масштаб, число уток, координаты пруда,
  радиус воды, sampling в круге) + asset-тест glTF magic для duck.glb/pigeon.glb/hero.glb.
  Всего 44 теста зелёные.
- **FPS**: 47 в debug на пруду (8 анимированных уток). База без уток ~64 (голуби).
- **Визуальная проверка**: скриншот root window (xwd -root) показал уток на воде пруда,
  дорожку, лавочки, фонари, перила — всё рендерится корректно.
- **Коммиты**: `5924a65` (ассет), `5353249` (fix player), `204963c` (плагин+тесты), `5fb24fd` (docs).

## Критическая находка: pygltflib → Bevy 0.20.1

**GLB, сгенерированные `pygltflib`, могут загружаться в Bevy 0.20.1 с 0 вершинами**
(предупреждение `Mesh contains no vertices`, модель молча не рендерится — как с `duck.glb`
и первым `pigeon.glb`).

**Решение**: пересохранить модель через Blender:
```bash
blender --background --python fix_script.py   # import_scene.gltf → export_scene.gltf (GLB)
```
После экспорта генератор становится `Khronos glTF Blender I/O` и модель рендерится.
Всегда проверяйте рендер новой GLB-модели сразу минимальным спавном, до написания плагина.

**Обновление 2026-12-29**: также Gobkit (`Duck.glb`) требовал пересохранения через Blender —
оригинальный файл имел `Mesh contains no vertices` в Bevy, хотя генератор был `Gobkit`,
а не `pygltflib`. Правило: **любая новая GLB-модель требует проверки рендера**, при
`Mesh contains no vertices` — пересохранение через Blender.

## Следующая сессия / Handoff (для других ИИ-моделей)

**Состояние на конец сессии 2026-12-29 (NON-STOP режим)**: **76 тестов зелёных**
(67 unit + 6 asset + 3 shader), clippy/fmt/check.sh чистые (включая Blood).
Все коммиты запушены в `origin/main`.

**Завершено за последнюю сессию (NON-STOP):**
- **Задача A**: GLB фонари — emissive glow sphere (shared `lamp_glow` material,
  day/night синхронизирован) + PointLight в budget. Коммит `f0acc1d`.
- **Задача B**: 4 placeholder эмбиент-трека (OGG, CC0) в `assets/audio/suno/`,
  MusicPlayer кроссфейдет их. Коммит `9bb8592`.
- **Задача C**: bench.sh расширен (8 сцен), perf-guard тест для животных.
  FPS замеры отложены (sandbox без GPU). Коммиты `97406cd`, `116acd7`.
- **Задача D**: доп. GLB модели отложены (highway lamp 404).
- **Задача E**: `docs/PERFORMANCE_REPORT.md`, `docs/GAMEPLAY_VISION.md`,
  README quickstart для непrogrammista. Коммит `d105656`.
- Blood-контракты расширены: GLB фонари + audio OGG файлы.

**Текущие системы:**
- Фазы A–E: герой, набережная, пруд, утки, голуби, крысы, собаки, кошки
- 24-min день/ночь цикл (`TimeOfDayPhase`), `StreetLightConfig` (20 PointLight),
  `update_animation_lod` (80м), `AudioPlugin` (MusicPlayer кроссфейд),
  `GlbLampsPlugin` (GLB фонари + свет + emissive), Interaction skeleton
  (`Interactable` + «Press E» HUD)

**План следующей сессии:**
1. **FPS замеры на целевом железе**: запустить `scripts/bench.sh` на GTX 1060,
  заполнить таблицу «До/После» в `docs/PERFORMANCE_REPORT.md` и `DEVLOG.md`.
2. **Continuous polish**: микро-оптимизации, больше interactive объектов,
  визуальные улучшения (без просадки FPS).
3. **Доп. GLB модели фонарей**: найти рабочие CC0 ссылки (highway lamp,
  Modern LED) через отработанный pipeline.
4. **Этап 2 GAMEPLAY_VISION**: больше интерактивных объектов, диалоги с NPC.

**Правила для всех моделей**: атомарные коммиты на каждый шаг; после каждого шага
`cargo check`, `cargo test`, `cargo clippy --all-targets -- -D warnings`,
`cargo fmt --check`, `./scripts/check.sh`; русские комментарии в коде;
уточнять неясности у пользователя, не додумывать критическое молча;
только CC0/MIT-ассеты с записью в `assets/textures/CREDITS.md`.
**Важно**: при добавлении новой анимированной GLTF-сцены проверяйте, чтоObserver/system
анимации другой сцены не перезаписывают graph — см. баг в `player.rs` (fixed 2026-12-29).
**NON-STOP режим**: если пользователь включил его — работайте автономно, автопуш
после зелёных проверок, останавливайтесь только по команде «Стоп!».

## История изменений

- `3c35b98` baseline (до дебага чёрного вида)
- `35d220f` остров, ассеты-доноры, промзона, физическое освещение (DeepSeek)
- `e8b3827` спальный район-муравейник, торговый квартал, статуи в парках (Mistral Vibe)
- `cfd0d71` документация: три зоны, AI_CONTEXT.md, примечание про чёрный экран
- `47b834f` fewer lit windows in panel blocks (ночной контраст)
- следующий коммит: отчёт этой сессии в AI_CONTEXT.md + правила работы агентов
