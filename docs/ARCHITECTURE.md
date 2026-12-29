# RustWorld — архитектура

Дополнение к [SPECIFICATION.md](SPECIFICATION.md): подробная карта модулей,
координатные системы и диаграммы потоков данных. Все сведения проверены по коду
на 2026-12-25.

## 1. Карта модулей `src/`

```
src/
├── main.rs            сборка App, порядок Startup-сетов, регистрация плагинов
├── config.rs          константы мира/времени/камеры + enum SetupSet + DEFAULT_SEED
├── camera.rs          орбитальная камера, ввод, атмосфера/AgX/Bloom/SSAO/TAA
├── state.rs           GameState (Menu / Playing)
├── menu.rs            оверлей главного меню
├── ui.rs              HUD (часы, фаза дня, скорость, FPS, подсказки)
├── dev.rs             CLI-флаги, скриншоты, бенчмарк, таймер выхода
├── util/
│   ├── rng.rs         детерминированный SplitMix64 (без crate rand)
│   └── color.rs       hex(), shade(), mix(), общая палитра
├── plan/              ЧИСТЫЕ ДАННЫЕ города (без рендера)
│   ├── mod.rs         речные функции, CityPlan, все Spec-типы
│   ├── occupancy.rs   пространственная сетка занятости
│   └── layout.rs      PlanBuilder: фазовая детерминированная генерация
├── world/             городская инфраструктура (рендер-адаптер плана)
│   ├── terrain.rs     газон, партеры, bases клумб
│   ├── river.rs       городская река: каменные набережные (вода — меш симуляции)
│   └── infrastructure.rs  дороги, разметка, тротуары, площади, дорожки, мосты
├── city/              «застройка» города (рендер-адаптер плана)
│   ├── mesh_builder.rs  процедурный MeshBuilder (боксы, крыши, купола, ribbon, blob…)
│   ├── materials.rs     CityMaterials: matte, grass, water, окна, фонари, неон
│   ├── building.rs      8 стилей: Manor, CivicHall, CivicTheater, Historic,
│   │                    Tower, Cottage, PanelBlock, Mall
│   │                    **Chunk-based batching**: 128×128 plan-unit chunks,
│   │                    one merged mesh per material per chunk (~80 draw calls)
│   ├── props.rs         фонари (+PointLight), скамейки, фонтаны, заборы, изгороди,
│   │                    ротонда, клумбы, статуи, мусор (shared MeshBuilder batching)
│   └── vegetation.rs    прототипы деревьев/кустов, слияние в чанки 64 м
├── island/            остров и промзона (ассеты донора SlavaDobro/Game)
│   ├── mod.rs         CityRoot, placement города и промзоны, plateau_mask, is_built_up
│   ├── terrain.rs     height.bin, чанки 8×8, плато, канал реки, spillway
│   ├── terrain_material.rs  массивы фототекстур + TerrainMaterial (ExtendedMaterial)
│   ├── water.rs       симуляция мелководья (virtual pipes) + WaterMaterial
│   ├── environment.rs trees.glb, кусты и камни по острову
│   │                 **Chunk-based batching**: 192m chunks, raw geometry extracted
│   │                 from glTF, merged per 9 material slots (~300 draw calls)
│   ├── vehicles.rs    припаркованные машины из cars/*.glb (45 штук)
│   └── industry.rs    промзона: склады, завод, ТЭЦ, гаражи, фуры, дым (merged meshes)
├── env/
│   ├── mod.rs         EnvPlugin
│   ├── lighting.rs    DayCycle, Atmosphere, солнце/луна в люксах, emissive, лампы
│   └── water.rs       анимация UV воды городской реки и фонтанов
└── examples/minimal.rs  минимальная sanity-сцена (куб + плоскость)
```

## 2. Координатные системы

В проекте работают **три** системы координат — важно не путать их при правках:

| Система | Где | Описание |
|---|---|---|
| **Donor grid** | `assets/terrain/*.bin`, `island/terrain.rs` | 257×257 вершин, ячейка 4 м, карта [−512, 512] м, уровень моря = 0 |
| **Мир (render world)** | `island/mod.rs`, промзона, kamera | donor XZ без изменений; высоты сдвинуты на `CITY_ELEV = 14`, поэтому плато города на `y = 0`, море на `y = −14` |
| **План города (local)** | `plan/`, `world/`, `city/` | город рисуется в локальных метрах вокруг начала координат, затем масштабируется `CITY_SCALE = 0.68` и ставится на `CityRoot` в мире `(CITY_X = 190, CITY_Z = 80)` |

Промзона живёт **напрямую в мировых координатах** на своей площадке
(x ∈ [160, 368], z ∈ [266, 388], y = 0) — без `CityRoot`.

## 3. Потоки данных

### 3.1. Старт и генерация плана

```mermaid
flowchart LR
    A[CLI-флаги<br/>dev.rs] --> B[DevOptions<br/>ресурс]
    C[PlanBuilder<br/>layout.rs] --> D[CityPlan<br/>ресурс]
    C --> E[OccupancyGrid]
    D --> F[world/ — инфраструктура]
    D --> G[city/ — здания и пропы]
    D --> H[city/vegetation — деревья]
    I[Heightmap<br/>height.bin] --> J[island/terrain — чанки]
    I --> K[island/water — симуляция]
    L[DayCycle] --> M[env/lighting — каждый кадр]
```

### 3.2. Порядок стартовых наборов

```
Materials → Plan → Terrain → Infrastructure → Buildings → Props
          → Vegetation → Environment → Camera → Hud   ( SetupSet, config.rs )
```

`Plan` гарантированно выполняется после `Materials`; все спавнеры — после `Plan`.
`EnvPlugin` регистрирует `DayCycle` до `DevPlugin`, чтобы CLI-флаги могли сразу
выставить время суток.

### 3.3. Обновление каждый кадр

```
DayCycle (hour, speed, paused)
   │
   ▼
env/lighting::update_environment
   ├── DirectionalLight (солнце/луна, люксы)
   ├── PointLight фонарей (base_intensity × lamp × LAMP_GAIN)
   ├── emissive окон / фонарей / неона / воды фонтанов
   └── туман, униформа неба
   ▼
env/water::animate_water  (UV-сдвиг normal map)
   ▼
island/water::simulate → update_water_mesh → update_water_lighting
```

## 4. Материалы

| Материал | Назначение |
|---|---|
| `matte` | единый вершинно-цветной `StandardMaterial` для зданий, пропов, дорог |
| `grass` | процедурная тайлящаяся текстура 256², UV в мировых метрах / 9 |
| `water` / `pool_water` / `jet` | городская река, бассейны и струи фонтанов |
| `window_warm` / `window_cool` / `window_dark` | стекло; ночью emissive растёт |
| `lamp_glow` / `lamp_cool`, `neon[i]` | плафоны и неон; emissive анимируется в `lighting.rs` |
| `TerrainMaterial` | `ExtendedMaterial` + `terrain.wesl`: фотослои (трава/земля/скалы/песок/снег) |
| `WaterMaterial` | `ExtendedMaterial` + `water.wesl`: глубина, течение, рябь, пена |
| `asphalt` | `asphalt_02` (diff/normal/ARM) для проезжей части и промзоны |

## 5. Ключевые ресурсы и компоненты

- `CityMaterials` — хендлы всех общих материалов.
- `CityPlan` — сгенерированный план (+ `PlanStats`).
- `DayCycle` — часы и скорость времени.
- `Heightmap` — рельеф острова (base/height/initial_water).
- `WaterSim` — состояние симуляции мелководья.
- `CityRoot(Entity)` — родитель всех процедурных мешей города.
- `CameraRig` — фокус, yaw/pitch/distance, auto_orbit, locked, fov.
- `DevOptions` — разобранные CLI-флаги.
- Маркеры: `LampLight { base_intensity }`, `SunLight`, `MoonLight`, `HudRoot`…

## 6. Техдолг (актуально на аудит 2026-12-25)

- ~~`src/env/sky.rs` + `assets/shaders/sky.wgsl`~~ — мёртвый купольный шейдер неба
  **удалён** (коммит «chore: remove dead sky shader code»). Небо рисует
  `Atmosphere::earth` Bevy.
- `--screenshot` (`dev.rs`) **депрекейтед**: readback Bevy Screenshot API зависает
  в этом приложении; флаг падает с сообщением при старте, обход `xwd`+`ffmpeg`
  описан в README «Скриншоты» и SPECIFICATION §8.
