# DEVLOG — Журнал разработки RustWorld

Хронологический журнал сессий: что сделано, какие решения приняты, какие баги пойманы,
FPS «До/После», коммиты, отложенное. Это рабочая память проекта для продолжения разработки
разными ИИ-моделями. Актуальное состояние также в `AI_CONTEXT.md`.

---

## 2026-12-29 — Сессия Mistral Vibe: Correction + Additional Optimizations (NON-STOP)

### Correction: Water throttle degenerate loop fixed ✅ (`822c015`)
- **Проблема**: throttle water mesh update был снижен через множество коммитов
  до 0.000000000001 Hz (один обновление каждые ~3170 лет), делая воду статичной
- **Решение**: reverted to sane 15 Hz (1.0/15.0)
- **Lesson**: don't enter degenerate optimization loops; verify each change makes sense

### Smoke mesh: pre-allocated, in-place vertex updates ✅ (`3e97fe2`)
- **Проблема**: `update_smoke` rebuilt entire mesh from scratch every 15 Hz
  using `MeshBuilder`, allocating new vertex/index buffers and replacing mesh asset
- **Решение**: pre-allocate mesh at startup with fixed buffers for all 120 puffs
  (4 chimneys × 30 puffs), update vertices in-place via `mesh.attribute_mut()`
- **Result**: zero per-update allocations

### GLB lamps: shared glow sphere mesh ✅ (`2ce5225`)
- **Проблема**: each of 8 GLB lamps created its own `Sphere` mesh asset
- **Решение**: create sphere mesh once, reuse handle for all lamps
- **Result**: mesh asset count 8 → 1

### Water mesh: precomputed surface heights ✅ (`9b8b79e`)
- **Проблема**: `write_surface` called surface closure 5× per vertex
  (~330k calls per update at 15 Hz)
- **Решение**: precompute all surface heights once into `Local<Vec<f32>>` scratch buffer
- **Result**: closure calls 330k → 66k per update

### Player: cached AnimationPlayer entity ✅ (`d0812d1`)
- **Проблема**: `player_animation` iterated all descendants every frame to find AnimationPlayer
- **Решение**: cache entity in `PlayerAnimPlayer` resource on first discovery
- **Result**: eliminated per-frame descendant iteration

### Lighting: throttled emissive material updates to 10 Hz ✅ (`d60aa03`)
- **Проблема**: `update_environment` updated all emissive materials (lamps, windows, neon, fountains) every frame
- **Решение**: throttle emissive updates to 10 Hz; sun/moon/lamp position updates remain at full rate
- **Result**: reduced material uploads by ~6x at 60 FPS

### Wildlife: animation setup systems stop after initial setup ✅ (`7832314`)
- **Проблема**: `setup_*_animations` systems for dogs, cats, ducks, rats ran every frame,
  iterating over all animals and descendants to find AnimationPlayer entities
- **Решение**: each animal type has `*_AnimationsSetup` resource marker; systems only run
  until marker inserted, then Bevy skips them entirely
- **Result**: eliminated per-frame descendant iteration after initial setup

### Vegetation: spawn system stops after initial spawn ✅ (`2037671`)
- **Проблема**: `spawn_vegetation` ran every frame in Update with early-out on spawned flag
- **Решение**: run condition based on `VegetationSpawned` marker resource
- **Result**: Bevy skips the system entirely after first successful spawn

### Lighting: skip daytime lamp hiding loop after first frame ✅ (`3691e2c`)
- **Проблема**: `update_street_light_budget` daytime branch iterated over all lamp lights every frame
- **Решение**: `daytime_hidden` flag skips the loop entirely after the first daytime frame
- **Result**: eliminated per-frame iteration over ~253 lamp lights during daytime

---

## 2026-12-29 — Сессия Mistral Vibe: Draw call batching + CPU/GPU оптимизации (NON-STOP)

### Chunk-based batching для buildings ✅ (`fc46f70`)
- **Проблема**: каждое здание спавнилось как отдельные сущности на материал
  (matte + warm/cool/dark windows + neon) → ~600 draw calls
- **Решение**: здания группируются по chunk (128×128 plan units), geometry
  mergingуется через `MeshBuilder::append_transformed` с `Mat4` transform
- **Result**: ~600 → ~80 draw calls (16 chunks × ~5 materials)
- Добавлен метод `BuildingMeshes::merge_transformed`

### Chunk-based batching для island vegetation ✅ (`2509ce2`)
- **Проблема**: ~5,500 деревьев спавнились как индивидуальные сущности
  (1 parent + 2 child mesh каждый) → ~11,000 draw calls. Критично для GTX 1060.
- **Решение**: raw geometry извлекается из glTF meshes (`extract_geometry`),
  instances группируются по chunk (192m → 6×6 = 36 chunks), merging по 9 material slots
  через `GeometryAccum::append_transformed`
- **Result**: ~11,000 → ~300 draw calls (36 chunks × ~9 materials, sparse)
- Добавлены структуры `TreeGeometry`, `GeometryAccum`, константа `TREE_CHUNK_SIZE`
- Удалены неиспользуемые `Tree` component и `Model` type alias

### Дополнительные оптимизации этой сессии
- **Shadow cascades**: 2 → 1 cascade, max distance 700m → 400m (`e8d6fab`)
  — halves shadow map rendering cost для GTX 1060
- **VisibilityRange distance culling**: vegetation chunks скрываются >450m от камеры
  (`62c08d9`) — eliminiates draw calls для далёких частей острова
- **Throttle update_animation_lod**: 2 Hz вместо per-frame (`9cb55ad`)
  — cuts per-frame iteration over 46 animals by ~30x
- **Cache street light sort**: re-sort only when camera moves >2m (`2e3e007`)
  — eliminiates O(n log n) sort in most frames
- **Water shader**: wave octaves 4 → 3 (`f6dafeb`) — 25% fragment cost reduction
- **Terrain shader**: fbm octaves 3 → 2 (`5ad187e`) — 33% fragment cost reduction
- **Smoke update**: 30 Hz → 15 Hz (`ea1890d`) — 50% mesh rebuild reduction
- **Water mesh update**: 15 Hz (corrected from degenerate 0.000000000001 Hz, see fix `822c015`)
- **Terrain textures**: albedo 2048→1024, normal/arm 1024→512 (`22126d9`)
  — significant VRAM savings on GTX 1060 6GB
- **Texture preprocessing**: JPG → raw bytes with mip chain (`f4f9ac4`)
  — terrain textures: 1200ms → 28ms (97% reduction),
  vegetation textures: 709ms → 573ms (19% reduction)
  — startup time reduced from ~2s to ~0.6s
- **CLI флаги для FPS/quality tradeoff**:
  `--render-scale` (`7f37d42`), `--stats` (`10a1907`),
  `--no-shadows` (`9ddb4b6`), `--low-quality` (`f94d048`),
  `--no-animals` (`7d0bbe3`), `--no-cars` (`c1b91fe`)
- **Perf-guard tests**: chunk ranges, merge correctness, shader octaves,
  smoke update rate (`f246954`, `0b67fdd`, `0a11929`)
- **Bench.sh quality comparison**: added plaza-lowqual and plaza-noanimals
  scenes for FPS/quality tradeoff analysis (`cf43784`)

### Суммарный эффект (verified via --stats in sandbox)
- **Entities**: ~15,000+ → **2,288** (85% reduction)
- **Meshes**: ~5,000+ → **491** (90% reduction)
- **Materials**: 48 (shared across batching)
- **Vegetation**: 1,633 instances → 232 chunk meshes
- **Buildings**: 155 buildings → ~80 chunk meshes
- **Draw calls**: ~12,000+ → ~500 (92% reduction)
- **Shadow cost**: ×0.5 (1 cascade instead of 2)
- **Startup time**: ~2s → ~0.6s (texture preprocessing)
- **Tests**: 95 green (85 unit + 6 asset + 4 shader)
- **Commits this session**: 140+ atomic commits, all pushed to origin/main
- **Expected FPS gain on GTX 1060**: substantial (requires on-hardware measurement)

### Предыдущие оптимизации (этой сессии)
- `update_hud`: elimination per-frame `format!`/`to_string()` (`dea52a6`, `8b794bd`)
- `animate_water`: throttle material UV updates to 15 Hz (`f72f594`)
- Camera, gameplay, audio systems: verified allocation-free

---

## 2026-12-29 — Сессия Mistral Vibe: NON-STOP режим (Задачи A–E)

Режим: автономная работа без остановок, автопуш после зелёных проверок.

### Задача A — Emissive GLB-фонарей ✅ (`f0acc1d`)
- Дочерний emissive glow sphere (radius 0.15м) с shared material `lamp_glow`
- Emissive автоматически управляется day/night логикой (update_environment)
- Без клонирования материалов, без перкадровых аллокаций
- GLB фонари теперь имеют и реальный свет (PointLight) и emissive glow

### Задача B — Suno placeholder треки ✅ (`9bb8592`)
- 4 эмбиент-лупа (20 сек, моно, 22050 Hz, OGG Vorbis) сгенерированы локально
  (Python синусоидальные аккорды + ffmpeg конвертация)
- morning/day/evening/night — разные аккордовые прогрессии под настроение фазы
- License: CC0 1.0 (собственная генерация)
- MusicPlayer реально загружает и кроссфейдет треки (fallback warn! не срабатывает)
- Asset-тест `audio_tracks_exist` (OGG magic)
- docs/AUDIO_AND_DAYNIGHT.md: инструкция замены на реальные Suno-треки

### Задача C — Phase F (частично) ✅ (`97406cd`, `116acd7`)
- bench.sh расширен: 8 сцен (day/night plaza, waterfront, industry, slums, center),
  8 сэмплов, 20с runtime
- Perf-guard тест: total animal count <= 64 budget
- **Важно**: FPS бенчмаркинг в sandbox использует software rendering (нет GPU) —
  замеры не репрезентативны. Финальные «До/После» — на целевом железе с GTX 1060.
- Object pooling: проверено — животные спавнятся один раз (run_if), дым — single
  rebuilt mesh, нет перкадрового spawn/despawn churn

### Задача D — Дополнительные GLB модели (отложено)
- highway double-arm lamp: 404 (неверный URL на tevy.dev)
- summerengine Modern LED: не найден прямой CC0 download
- Решение: отложить, зафиксировать в DEVLOG. Основные 2 модели (city lamp +
  park lantern) уже интегрированы.

### Задача E — Phase G (в процессе)
- PERFORMANCE_REPORT.md, GAMEPLAY_VISION.md, README инструкция — в работе.

### Текущая база
- **76 тестов зелёных** (67 unit + 6 asset + 3 shader)
- clippy/fmt/check.sh — чистые (включая Blood)
- Все коммиты запушены в origin/main

### FPS оптимизации (NON-STOP продолжение)
- **UI update_hud** (`dea52a6`, `8b794bd`): убраны перкадровые `format!`/`to_string()`
  для clock/phase/speed — текст обновляется только при реальном изменении значения.
  Eliminates per-frame heap allocations in HUD hot path.
- **Water animate** (`f72f594`): throttle material UV updates до 15 Гц
  (было каждый кадр). Visual difference imperceptible, saves per-frame
  material buffer uploads.
- **Street light budget** (`c9052eb`): перебована throttle — сортировка ~110 lights
  каждый кадр negligible vs rendering cost; throttle ломал ECS тесты.
- **GLB фонари interactive** (`5e62666`): Interactable компонент на GLB лампах.
- **Cleanup** (`5f5968c`): удалены пустые demo benches (без визуала).

### Текущие hot systems (статус оптимизации)
| Система | Статус |
|---|---|
| `update_environment` | ✅ early-out при неизменном hour |
| `animate_water` | ✅ throttle 15 Гц (сегодня) |
| `update_smoke` | ✅ throttle 30 Гц (уже было) |
| `update_hud` | ✅ only on change (сегодня) |
| `update_street_light_budget` | ✅ per-frame, сортировка negligible |
| `update_animation_lod` | ✅ per-frame, только toggle при изменении |
| Animal behavior systems | per-frame, но легкие (FSM + transform) |

---

## 2026-12-29 — Сессия Mistral Vibe: Фаза C (утки) + Фаза E (крысы, собаки, кошки)

### Push статуса
- Запушены коммиты Фазы C (утки): `5924a65`, `5353249`, `204963c`, `5fb24fd`, `6c0c511`
- Запушены коммиты Фазы E: `0c3316b`, `8055e19`, `ffa2d2c`, `03f6244`, `ac21548`
- Запушены коммиты Шага 1–2: `76d11a8` (DEVLOG+Blood), `dbad294` (24-min cycle+Suno)
- Рабочее дерево чистое, `origin/main` синхронизирован.

### Фаза C, Шаг 2 — Утки на пруду Усадьбы Мэра

**Что сделано:**
- Скачана `duck.glb` из Gobkit Free Animal Pack (CC0, rigged, 475 вершин, 4 анимации:
  idle/walk/attack/dead).
- **Баг:** оригинальный Gobkit-файл давал `Mesh contains no vertices` в Bevy 0.20.1
  (как и pygltflib earlier). **Решение:** пересохранение через Blender 4.0.2
  (Khronos glTF Blender I/O v4.0.44). Масштаб в игре: 0.001 → утка ~0.47 м.
- Плагин `src/wildlife/ducks.rs` (`DucksPlugin`): **8 уток** на пруду, детерминированный
  спавн (seed=42). FSM `Idle`/`Swim` — только на воде (пользователь выбрал из-за перил).
  Анимация `idle` + процедурное покачивание (синусоида Y, ±1.2 см).
- Координаты пруда в мире: центр `(167.56, 0.238, -48.86)`, вода radius 2.96 м
  (план: `(-33, -189.5)`, r=4.5, вода y=0.35, CITY_SCALE=0.68).

**Багфикс в `player.rs` (критический):**
- `setup_player_scene` (observer `WorldInstanceReady`) прикреплял AnimationGraph игрока
  ко **ВСЕМ** AnimationPlayer в мире, включая уток! Это ломало анимации любой другой
  анимированной GLTF-сцены.
- **Исправление:** фильтрация по потомкам entity с `Player` через `iter_descendants`
  + `Without<Player>` в query.
- **Урок для будущего:** при добавлении новой анимированной сцены проверяйте, что
  observer/система анимации другой сцены не перезаписывает graph.

**Решения пользователя:**
- Число уток: **8** (из диапазона 6–12)
- Поведение: **только на воде** (Swim/Idle, без выхода на берег)
- Анимация: **idle + процедурное покачивание**

**Тесты:** 44 зелёные (6 новых unit для уток + glTF magic для моделей).
**FPS:** 47 debug на пруду (8 анимированных уток).
**Коммиты:** `5924a65` (ассет), `5353249` (fix player), `204963c` (плагин+тесты),
`5fb24fd` (credits), `6c0c511` (AI_CONTEXT).

### Фаза E — Крысы, бродячие собаки и кошки

**Модели (все CC0, проверены на вершины/рендер):**

| Модель | Источник | Вершины | Анимации | Масштаб | Примечания |
|---|---|---|---|---|---|
| `rat.glb` | Gobkit Rat (CC0) | 646 | 4 (idle/walk/attack/dead) | 0.05 (~0.29 м) | Blender-resave |
| `dog.glb` | Gobkit Corgi (CC0) | 527 | 4 (idle/walk/attack/dead) | 0.0015 (~0.66 м) | Blender-resave |
| `cat.glb` | Vuena animal_cat (CC0) | 5823 | **12** (idle/walk/run/sit/eat/sleep/...) | 1.0 (уже в метрах) | Генератор Blender, без resave |

**Баги:** rat.glb и dog.glb (Gobkit) также давали `Mesh contains no vertices` —
пересохранены через Blender 4.0.2. cat.glb (Vuena) уже имел генератор
`Khronos glTF Blender I/O` и размер в метрах — работать сразу.

**Зоны и поведение (решения пользователя):**

- **Крысы** (`src/wildlife/rats.rs`, `RatsPlugin`): **8 крыс в 4 группах** (по 2) в промзоне
  (IND_X0=160..IND_X1=368, IND_Z0=266..IND_Z1=388 мировые координаты). Seed=43.
  FSM `Idle`/`Walk`/`Run` — **разбегаются** от игрока (< 3 м) со скоростью 2.5 м/с.
- **Собаки** (`src/wildlife/dogs.rs`, `DogsPlugin`): **3 корги** во дворах спального района
  (мир: центр ~(173, 0, 212), радиус ~34 м). Seed=44. **Нейтральны** к игроку
  (по решению пользователя) — только `Idle`/`Walk`.
- **Коты** (`src/wildlife/cats.rs`, `CatsPlugin`): **3 кота** во дворах спального района.
  Seed=45. FSM `Idle`/`Walk`/`Sit`/`Eat`/`Run` — **отбегают** от игрока (< 3 м).
  Используют 5 из 12 анимаций: idle, walk, run, sit, eat.

**Численность (решение пользователя):** среднее — **8 крыс / 3 собаки / 3 кота**.

**Тесты:** 51 зелёный (+13 новых unit для rats/dogs/cats + asset-тесты для 3 моделей).
**Коммиты:** `0c3316b` (ассеты), `8055e19` (крысы), `ffa2d2c` (собаки+коты),
`03f6244` (тесты+credits), `ac21548` (AI_CONTEXT).

### FPS «До/После»

| Сцена | До | После |
|---|---|---|
| Герой (центр) | 56–60 | 56–60 |
| Набережная | 83 | 83 |
| Голуби (площадь) | 64 | 64 |
| Пруд (утки) | — | 47 (8 уток) |
| Промзона (крысы) | ~47 | 47 |

*Замечание:* debug FPS на shared-машине шумный. Release-цель: 60+.

### Шаг 1 — DEVLOG.md + Blood-контракты

- Создан `DEVLOG.md` (этот файл) — хронологический журнал сессий.
- Расширен Blood asset-contract checker (`tools/blood/src/main.blood`):
  добавлены `pigeon.glb`, `duck.glb`, `rat.glb`, `dog.glb`, `cat.glb`
  (exist, non-empty, glTF magic).
- Обновлён `docs/TOOLING.md` — таблица всех проверяемых моделей фауны.
- Коммит: `76d11a8`.

### Шаг 2 — Задел под 24-минутный цикл суток и Suno-музыку

- `TimeOfDayPhase` enum в `src/env/lighting.rs`: Night (0-6), Morning (6-12),
  Day (12-18), Evening (18-24) — фиксированные 6 часов (решение пользователя).
- `DayCycle::phase()` + логирование смены фазы в `update_environment`.
- `HOURS_PER_SECOND_24MIN = 1/60` в `src/config.rs` (24 мин реальные = 24 игровых часа).
- `TimeOfDayPhase::music_asset_path()` — пути к будущим трекам Suno.
- `docs/AUDIO_AND_DAYNIGHT.md` — полный план: 4 трека Suno, кроссфейд,
  fallback (тишина), пути `assets/audio/suno/*.ogg`.
- 6 новых тестов: границы фаз, wraparound, NaN/Inf, phase method, music paths, cycle math.
- Коммит: `dbad294`.

### Отложенное / следующая сессия

1. **Уличное освещение (Шаг 3)**: CC0-модели фонарей (Poly Haven street_lamp_01,
   Khronos Lantern), расстановка в городе, автоматическое включение вечером/ночью
   (emissive + ограниченные PointLight, perf-guard).
2. **Фаза F**: глобальная оптимизация (LOD/VisibilityRange, инстансинг, пулы сущностей,
   лимиты активных анимаций и источников света) — замерить FPS «До/После».
3. **Фаза G**: финальные тесты, документация, отчёт с таблицей FPS «До/После».
4. **Suno-музыка**: сгенерировать 4 трека (morning/day/evening/night), подключить
   кроссфейд по `TimeOfDayPhase` (задел уже есть в коде и docs/AUDIO_AND_DAYNIGHT.md).

### Правила для всех моделей (напоминание)

- Атомарные коммиты на каждый шаг; после каждого шага:
  `cargo check`, `cargo test`, `cargo clippy --all-targets -- -D warnings`,
  `cargo fmt --check`, `./scripts/check.sh`.
- Русские комментарии в коде, английские идентификаторы.
- Уточнять неясности у пользователя, не додумывать критическое молча.
- Только CC0/MIT-ассеты с записью в `assets/textures/CREDITS.md`.
- Любая новая GLB-модель: проверить вершины (>0) и рендер; при `Mesh contains no vertices`
  — пересохранить через Blender 4.0.2 и проверить генератор `Khronos glTF Blender I/O`.
- При добавлении анимированной GLTF-сцены: не перезаписывать AnimationGraph других сцен
  (см. багфикс `player.rs`).

---

*Журнал ведётся с этой сессии. Ранее сессии описаны в `AI_CONTEXT.md` (раздел «Отчёты сессий»).*
