# RustWorld — летний город на Rust + Bevy

Процедурно генерируемый 3D-город на острове: река с набережными и мостами, исторический центр,
Усадьба Мэра с садом и беседкой-ротондой, административная площадь с ратушей и театром,
центральный и восточный парки, бульвар, деловой квартал со стеклянными башнями и
неоновыми вывесками, сельский пригород с коттеджами, смена дня и ночи, тени, физическое
небо, вечерние фонари, светящиеся окна и ночной неон.

Остров перенесён из CC0-проекта SlavaDobro/Game: рельеф `height.bin`, симуляция воды
`water.bin` + `water.wesl`, фототекстуры местности с `terrain.wesl`, модели деревьев
`trees.glb` и автомобилей `cars/*.glb`. На юго-восточной отмели построена промзона:
склады, завод с высокой трубой, угольная теплостанция с тремя трубами, гаражи, фуры и
чёрный дым из труб. Геометрия города по-прежнему процедурная и детерминированная
(фиксированный seed, собственный SplitMix64 RNG).

## Запуск

```bash
cargo run                      # интерактивный режим (нужен X/Wayland и Vulkan)
cargo run -- --help            # список CLI-флагов
```

Сборка: `bevy 0.20.1` с `dynamic_linking` (быстрая пересборка крейта), `edition 2024`.
Запускать нужно через `cargo run` (он подставляет путь к `libbevy_dylib.so`).

### Управление

| Клавиши | Действие |
|---|---|
| ПКМ + мышь | вращение камеры вокруг точки фокуса |
| колесо мыши | приближение / отдаление |
| W A S D / стрелки | панорамирование по земле |
| Q / E | поворот вокруг фокуса |
| Shift | ускоренное перемещение |
| Пробел | автоматический облёт («режим витрины») |
| R | сброс камеры |
| T / Y | +1 / −1 час |
| `[` / `]` | медленнее / быстрее время суток |
| P | пауза времени |
| H | скрыть / показать интерфейс |

### CLI-флаги (для скриншотов, замеров и отладки)

```
--time <h>             начальное время суток (0..24); по умолчанию замораживает часы
--speed <h/s>          скорость времени (игровых часов в секунду)
--paused               старт с паузой времени
--cam x,y,z            фиксированная позиция камеры (блокирует управление)
--look x,y,z           точка фокуса камеры
--fov <deg>            угол обзора
--screenshot <path>    сохранить PNG через Bevy Screenshot API и выйти
--frames <n>           сколько кадров отрисовать до скриншота (по умолчанию 150)
--exit-after <sec>     выйти через N секунд
--bench                печатать средний FPS каждые 2 секунды
--hide-hud             старт с скрытым HUD
--auto-orbit           включить автоматический облёт
```

Примеры:

```bash
cargo run -- --time 13 --cam 130,90,110 --look 0,0,-70 --fov 50 --screenshot day.png
cargo run -- --time 20.85 --hide-hud --screenshot sunset.png
cargo run -- --time 23 --cam 60,22,35 --look 100,12,-90 --fov 62 --hide-hud --screenshot neon.png
cargo run -- --bench --exit-after 14
```

## Архитектура

```
src/
├── main.rs            сборка App, порядок Startup-сетов
├── config.rs          все константы мира/времени/камеры + enum SetupSet
├── util/
│   ├── rng.rs         детерминированный SplitMix64 (без crate rand)
│   └── color.rs       hex(), shade(), mix(), общая палитра
├── plan/              ЧИСТЫЕ ДАННЫЕ города (без единого обращения к рендеру)
│   ├── mod.rs         River-функции, CityPlan, Specs (дороги, здания, фонари, ...)
│   ├── occupancy.rs   пространственная сетка занятости (резервирование участков)
│   └── layout.rs      PlanBuilder: фазовая генерация плана
├── world/             статическая среда
│   ├── river.rs       вода + каменные набережные
│   ├── terrain.rs     газон (ближние полосы вдоль реки + дальняя земля), партеры
│   └── infrastructure.rs  дороги, разметка, тротуары, площади, дорожки, мосты
├── city/              «застройка»
│   ├── mesh_builder.rs  процедурный MeshBuilder (боксы, крыши, купола, ribbon, blob, ...)
│   ├── materials.rs     CityMaterials: matte, grass, water, окна, фонари, неон
│   ├── building.rs      6 стилей зданий: Manor, CivicHall, CivicTheater, Historic, Tower, Cottage
│   ├── props.rs         фонари (+PointLight), скамейки, фонтаны, заборы, изгороди, ротонда, клумбы
│   └── vegetation.rs    прототипы деревьев/кустов, слияние в чанки 64 м
├── island/            остров и промзона (ассеты и код донора SlavaDobro/Game)
│   ├── mod.rs         CityRoot, размещение города и промзоны, формирование плато
│   ├── terrain.rs     height.bin, чанки 8×8, плато города/промзоны, русло реки
│   ├── terrain_material.rs  массивы фототекстур (трава/земля/скалы/песок/снег)
│   ├── water.rs       симуляция мелководья (virtual pipes) и меш воды/моря
│   ├── environment.rs trees.glb, кусты и камни по острову
│   ├── vehicles.rs    припаркованные машины из cars/*.glb
│   └── industry.rs    склады, завод, теплостанция, гаражи, фуры, дым
├── env/
│   └── lighting.rs    DayCycle, атмосфера Earth, солнце/луна в люксах, emissive, лампы
├── camera.rs          орбитальная камера, ввод, атмосфера/AgX/Bloom/SSAO/TAA
├── ui.rs              HUD на Bevy UI (часы, фаза дня, скорость, FPS, подсказки)
└── dev.rs             разбор CLI-флагов, скриншоты, бенчмарк, таймер выхода
assets/
├── terrain/           height.bin, water.bin, springs.txt (CC0)
├── textures/          фототекстуры Poly Haven, карты листвы/машин, CREDITS.md
├── models/            trees.glb, cars/{classic,modern,wedge}.glb
├── shaders/           terrain.wesl, water.wesl
└── fonts/             DejaVu Sans / Bold (кириллица)
```

### Поток данных

Ключевая идея — **разделение «что есть в городе» и «как это нарисовать»**:

1. `plan` ничего не знает о Bevy-рендере: `PlanBuilder` наполняет `CityPlan`
   (дороги, здания, фонари, скамейки, фонтаны, клумбы, деревья, заборы, беседки, газоны-партеры)
   и проверяет пересечения через сетку занятости `OccupancyGrid`. План воспроизводим
   побайтно при одном seed — его легко тестировать, сериализовать и использовать
   будущему геймплею (стройка, симуляция жителей, экономика).
2. `world` и `city` — «рендер-адаптеры»: читают `CityPlan` и превращают его в меши.
   Почти всё статичное сливается в минимальное число мешей (один matte-меш на категорию,
   деревья — в чанки 64 м), чтобы держать низкое число draw-call'ов.
3. `env` каждый кадр читает только `DayCycle` и ресурсы и обновляет свет, туман,
   униформу неба, emissive-материалы и интенсивность `PointLight` фонарей.
4. `camera`, `ui`, `dev` — независимые слои поверх.

### Порядок старта (`SetupSet`, см. `config.rs` и `main.rs`)

```
Materials → Plan → Terrain → Infrastructure → Buildings → Props → Vegetation → Environment → Camera → Hud
```

`Plan` гарантированно выполняется после `Materials`, а все спавнеры — после `Plan`.
`EnvPlugin` регистрирует `DayCycle` до `DevPlugin`, чтобы CLI-флаги могли сразу
выставить время.

### Ресурсы и компоненты

- `CityMaterials` — хендлы всех общих материалов (matte, grass, water, pool_water, jet,
  lamp_glow, lamp_cool, window_warm/cool/dark, `neon: Vec<Handle<StandardMaterial>>`).
- `CityPlan` — сгенерированный план (данные + `PlanStats`).
- `DayCycle { hour, speed, paused, cloud_time }` — часы и скорость времени.
- `SkyHandle(Handle<SkyMaterial>)` — единственный экземпляр материала неба.
- `CameraRig { focus, yaw, pitch, distance, auto_orbit, locked, fov_deg }`.
- `DevOptions` — разобранные CLI-флаги.
- Компоненты-маркеры: `LampLight { base_intensity }` (фонари с реальным `PointLight`),
  `SunLight`, `MoonLight`, `HudRoot` / `ClockText` / ... .

### Материалы

- `matte` — единый вершинно-цветной `StandardMaterial` (roughness ≈ 0.9) для зданий,
  пропов, дорог, площадей, деревьев. Цвета берутся из `ATTRIBUTE_COLOR` меша.
- `grass` — процедурная тайлящаяся текстура 256², UV в мировых метрах / 9.
- `water` — процедурная normal map 128² + полупрозрачность; `pool_water` / `jet` — фонтаны.
- `window_warm` / `window_cool` / `window_dark` — стекло; ночью emissive растёт.
- `lamp_glow` / `lamp_cool`, `neon[i]` — плафоны и неон; emissive анимируется в `lighting.rs`.
- `TerrainMaterial` — `ExtendedMaterial<StandardMaterial, TerrainExtension>`,
  шейдер `assets/shaders/terrain.wesl`: фотослои (трава, земля, скалы, песок, снег)
  смешиваются по весам вершин (песок/земляные работы/дно) и по уклону/высоте.
- `WaterMaterial` — `ExtendedMaterial<StandardMaterial, WaterExtension>`,
  шейдер `assets/shaders/water.wesl`: глубина, течение, рябь, пена и прозрачность.
- `asphalt` — `asphalt_02` (diff/normal/ARM) для проезжей части города и промзоны.
- `SkyMaterial` (старый `env/sky.rs` и `assets/shaders/sky.wgsl`) больше не используется:
  небо рисует `Atmosphere::earth` Bevy с `AtmosphereSettings` и
  `AtmosphereEnvironmentMapLight` на камере.

### Модель суток

- Восход 05:00, солнечный полдень 13:00, закат 21:00; луна — своя дуга 21:00 → 05:00.
- Факторы (`smoothstep` от высоты солнца): `day_t`, `night_t`, `twilight`, `lamp`,
  `sun_factor`, `moon_factor`, `win_factor`.
- Палитры `day` / `sunset` / `night` смешиваются в `Pal::mix3`; из них получаются цвета
  неба, солнца, облаков, ambient, тумана и directional-света.
- Солнце: физический `DirectionalLight` (raw sunlight в люксах, `SunDisk::EARTH`,
  2 каскада теней до 700 м), краснеющее у горизонта; луна: до 220 lux без теней.
- Камера: `Exposure::SUNLIGHT` (EV100 = 15), `Tonemapping::AgX`, `Bloom::NATURAL`,
  SSAO (Medium), TAA (MSAA выключен).
- Каждый кадр обновляются: `DirectionalLight` (солнце/луна), `PointLight` фонарей
  (`base_intensity * lamp * LAMP_GAIN`), emissive окон, фонарей, неона и воды фонтанов
  (масштабированы под физическую экспозицию).
- `SetupSet::Terrain` также строит рельеф острова и меш воды; вода симулируется в `Update`.

### Как расширять

- **Новый стиль здания**: добавить вариант в `BuildingStyle` (`plan/mod.rs`),
  функцию `build_*` в `city/building.rs` и ветку в `spawn_buildings`; планировщик
  размещает `BuildingSpec` через `add_building`.
- **Новый проп**: структура в `plan/mod.rs` + `PlanBuilder::add_*` (с резервированием
  места в `OccupancyGrid`) + спавн в `city/props.rs` или `world/infrastructure.rs`.
- **Новый материал**: поле в `CityMaterials` и создание в `setup_materials`.
- **Новый шейдер/эффект**: по образцу `env/sky.rs` (`Material` + `MaterialPlugin`).
- **Геймплей**: `CityPlan` и `DayCycle` уже отделены от рендера — логику (стройка,
  жители, транспорт, экономика) можно добавлять отдельными плагинами в `Update`,
  читающими план и время.

## Текущие показатели

- Генерация плана: ~50–65 мс; в городе 119 зданий, 3 806 деревьев, 227 фонарей
  (93 с реальным источником света), 58 скамеек, 177 клумб, 4 фонтана, 20 дорог.
- Рендер 1600×900 на GTX 1060 (Vulkan): ~50–60 FPS, цель 60 (vsync); на фоне
  нагрузки системы возможны кратковременные просадки. Днём точечные источники
  фонарей скрываются из рендера, в шейдерах воды и рельефа есть быстрые ветки.

## Возможные следующие шаги

- Анимация течения воды (сдвиг UV normal map во времени) и «жизнь» города
  (машины, пешеходы, птицы).
- Интерактивная стройка/редактирование: выбор здания, размещение объектов по сетке
  занятости, сохранение/загрузка плана.
- Смена сезонов/погоды (дождь, облачность), улучшение облаков и объёмного света.
- Звук: ветер, вода, шаги, вечерний гомон.
