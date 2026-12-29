# Текстуры

Все наборы взяты с [Poly Haven](https://polyhaven.com) по лицензии
[CC0](https://polyhaven.com/license): можно использовать как угодно, указывать авторство не обязательно.
Указываем из уважения к авторам.

| Папка | Где в игре | Автор | Страница |
|---|---|---|---|
| `leafy_grass` | трава (подкрашивается в шейдере) | Charlotte Baglioni | https://polyhaven.com/a/leafy_grass |
| `dirt_floor` | земля на насыпях и выемках | eye-candy.xyz | https://polyhaven.com/a/dirt_floor |
| `aerial_rocks_02` | скалы | Rob Tuytel | https://polyhaven.com/a/aerial_rocks_02 |
| `coast_sand_01` | пляжи, берега, дно | Rob Tuytel | https://polyhaven.com/a/coast_sand_01 |
| `snow_02` | снег на вершинах | Rob Tuytel | https://polyhaven.com/a/snow_02 |
| `asphalt_02` | дороги, тротуары, разметка | Rob Tuytel | https://polyhaven.com/a/asphalt_02 |

В каждой папке: `diff.jpg` (цвет), `nor_gl.jpg` (нормали, OpenGL), `arm.jpg` (AO / шероховатость / металл), 2K.

## Деревья

Текстуры коры и атласы веток/листьев из моделей Poly Haven (тоже CC0). Сами модели не используются:
`tools/blender/trees_generate.py` вырезает из атласов отдельные веточки и листья, собирает из них
карточки `trees/cards/*.png` и строит свои деревья.

| Папка | Где в игре | Авторы | Страница |
|---|---|---|---|
| `trees/fir_tree_01` | ель: хвоя, кора | Rob Tuytel, Rico Cilliers | https://polyhaven.com/a/fir_tree_01 |
| `trees/pine_tree_01` | сосна: хвоя, кора | Rob Tuytel, Rico Cilliers | https://polyhaven.com/a/pine_tree_01 |
| `trees/tree_small_02` | дуб, берёза, кусты: листья, кора | Rico Cilliers | https://polyhaven.com/a/tree_small_02 |

## Главный герой

`models/hero.glb` — низкополигональный солдат с скелетом (17 костей) и 20 анимациями
(idle, walk, jog, jump, punch, kick, dance и др.).
Источник: [mintdotgg/free-animated-3d-characters](https://github.com/mintdotgg/free-animated-3d-characters),
лицензия **CC0 1.0** (public domain). Модель: `low-poly-soldier.glb`.
Анимации взяты из открытой коллекции [Mesh2Motion](https://mesh2motion.org/) (CC0).

## Голуби

`models/pigeon.glb` — статичная модель голубя (~14.5K вершин, без скина/анимаций).
Источник: [mint.gg](https://mint.gg/free-3d-models/download/city-pigeon.glb), лицензия **CC0 1.0**.
Оригинальный файл был сгенерирован `pygltflib` и не совместим с Bevy 0.20.1 glTF parser
(меш загружается с 0 вершинами). Пересохранён через **Blender 4.0.2**
(Khronos glTF Blender I/O v4.0.44) для корректной загрузки.
Поведение (idle/walk/fly) реализовано через трансформы, не через анимации скелета.

## Утки

`models/duck.glb` — низкополигональная утка с скелетом (20 костей) и 4 анимациями
(idle, walk, attack, dead). ~452 вершины.
Источник: [Gobkit Free Animal Pack](https://gobkit.itch.io/gobkit-free-animal-pack),
лицензия **CC0 1.0** (public domain). Файл: `Duck.glb`.
Исходный размер модели ~467 units → в игре масштаб 0.001 (утка ~0.47 м).
Поведение (Swim/Idle на воде + процедурное покачивание) реализовано в
`src/wildlife/ducks.rs`.

## Крысы, собаки, кошки (Фаза E)

**`models/rat.glb`** — крыса с скелетом и 4 анимациями (idle, walk, attack, dead).
~646 вершин. Источник: [Gobkit Free Animal Pack](https://gobkit.itch.io/gobkit-free-animal-pack),
лицензия **CC0 1.0**. Файл: `Rat.glb`. Исходный размер ~5.8 units → масштаб 0.05 (крыса ~0.29 м).
Пересохранена через Blender 4.0.2. Поведение в `src/wildlife/rats.rs`.

**`models/dog.glb`** — корги с скелетом и 4 анимациями (idle, walk, attack, dead).
~527 вершин. Источник: [Gobkit Free Animal Pack](https://gobkit.itch.io/gobkit-free-animal-pack),
лицензия **CC0 1.0**. Файл: `Corgi.glb`. Исходный размер ~441 units → масштаб 0.0015 (корги ~0.66 м).
Пересохранена через Blender 4.0.2. Поведение в `src/wildlife/dogs.rs`.

**`models/cat.glb`** — кот с скелетом и 12 анимациями (idle, idle_alt, walk, run, jump,
eat, sit, sleep, attack, call, hit, death). ~5823 вершины.
Источник: [Vuena/free-low-poly-animals-cc0](https://github.com/Vuena/free-low-poly-animals-cc0),
лицензия **CC0 1.0**. Файл: `animal_cat.glb`. Модель уже в метрах (~0.6 м) → масштаб 1.0.
Генератор: Khronos glTF Blender I/O (уже совместима с Bevy). Поведение в `src/wildlife/cats.rs`.

## Уличные фонари (GLB, гибрид с процедурными)

**`models/lamps/city_street_lamp.glb`** — современный городской фонарь (~9.12 м исходник,
в игре scale 0.6 → ~5.5 м). Источник: [tevy.dev](https://tevy.dev) City Street Lamp,
лицензия **CC0 1.0**. Оригинал использовал meshopt + Basis (KTX2) compression;
декомпрессирован через gltf-transform + ktx extract, textures конвертированы в PNG.
Размещение: центральная площадь (4 шт). Плагин: `src/city/glb_lamps.rs`.

**`models/lamps/park_lantern.glb`** — классический парковый фонарь (~25.66 м исходник,
в игре scale 0.15 → ~4 м). Источник: [Khronos glTF-Sample-Assets](https://github.com/KhronosGroup/glTF-Sample-Assets),
лицензия **CC0 1.0**. Файл: `Lantern.glb`. Размещение: набережная у Усадьбы Мэра (4 шт).
Плагин: `src/city/glb_lamps.rs`.

Процедурные фонари (add_lamp в `src/city/props.rs`) остаются в остальных зонах.

## Фоновая музыка (placeholder треки)

`assets/audio/suno/{morning,day,evening,night}.ogg` — процедурные эмбиент-лупа
(20 секунд, моно, 22050 Hz, OGG Vorbis), сгенерированы локально Python-скриптом
(синусоидальные аккорды с tremolo и fade in/out для бесшовного зацикливания)
и сконвертированы в OGG через ffmpeg.

Лицензия: **CC0 1.0** (собственная генерация, public domain).
Это placeholder-треки для демонстрации работы MusicPlayer с кроссфейдом.
Для замены на реальные Suno-треки см. `docs/AUDIO_AND_DAYNIGHT.md`.

## Жители

Модели собраны скриптом `tools/blender/people_generate.py` в расширении Blender
[MPFB](http://static.makehumancommunity.org/mpfb.html) из базовой модели и набора
**MakeHuman system assets** (MakeHuman Community, Data Collection AB, Joel Palmius, Jonas Hauquier),
лицензия [CC0](https://creativecommons.org/publicdomain/zero/1.0/) у всех ассетов набора.
Сам MPFB распространяется под GPL-3.0, но это инструмент: в игру попадают только сгенерированные
сетки и текстуры, на которые GPL не распространяется.

| Файлы | Что взято из набора |
|---|---|
| `models/people/man.glb`, `textures/people/man_*.png` | тело, кожа young_caucasian_male, куртка male_casualsuit05, ботинки shoes01, причёска short02, брови eyebrow001, глаза brown |
| `models/people/woman.glb`, `textures/people/woman_*.png` | тело, кожа young_caucasian_female, блузка с юбкой female_elegantsuit01, сапоги shoes03, причёска ponytail01, брови eyebrow010, глаза bluegreen |
| `models/people/child.glb`, `textures/people/child_*.png` | тело, кожа young_caucasian_male, футболка с джинсами male_casualsuit06, кеды shoes05, причёска short04, брови eyebrow001, глаза blue |

## Машины

`models/cars/*.glb`, `textures/cars/palette*.png` целиком созданы скриптом
`tools/blender/cars_generate.py` (геометрия, палитра цветов), без сторонних ассетов. Кузова — по мотивам
общих пропорций седанов разных лет, без марок, эмблем и надписей.
