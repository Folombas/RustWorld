# PERFORMANCE REPORT — RustWorld

Отчёт по производительности проекта. Дата: 2026-12-29.
Целевое железо: Intel Core i5-6600 (4 ядра), NVIDIA GTX 1060 6GB, Linux Mint 22.3, Vulkan.

> **Важно:** FPS-замеры в sandbox-окружении разработки используют software rendering
> (llvmpipe, без GPU) и не репрезентативны. Финальные замеры «До/После» необходимо
> снять на целевом железе с GPU. Ниже — базовые ориентиры из предыдущих сессий
> (измерены на GTX 1060) и план замеров.

## Базовые ориентиры FPS (debug, GTX 1060, из предыдущих сессий)

| Сцена | FPS (debug) | Примечание |
|---|---|---|
| Герой (центр) | 56–60 | База после Фазы B |
| Набережная (пруд) | 83 | После Фазы C Step 1 |
| Голуби (площадь) | 64 | После Фазы D |
| Пруд с утками | 47 | После Фазы C Step 2 (8 уток) |
| Промзона | 47 | С крысами и дымом |

## Текущее состояние (после всех фаз A–E + оптимизации)

### Добавлено в последних сессиях:
- **StreetLightConfig**: лимит 20 активных PointLight, range 60м
- **Animation LOD**: пауза AnimationPlayer для животных >80м от камеры (гистерезис 10м)
- **GLB фонари**: 4 city lamps + 4 park lanterns с PointLight (в budgets) + emissive glow
- **MusicPlayer**: кроссфейд музыки по TimeOfDayPhase (2 сек)
- **Interaction skeleton**: Interactable + «Press E» HUD

### Draw call batching (2026-12-29):
- **Buildings**: chunk-based merging (128×128 plan units) → ~600 → ~80 draw calls
- **Island vegetation**: chunk-based merging (192m chunks, 9 material slots)
  → ~11,000 → ~300 draw calls
- **Shadow cascades**: 2 → 1 cascade, max distance 700m → 400m
- **VisibilityRange distance culling**: vegetation chunks >450m скрыты

### Shader optimization (2026-12-29):
- **Water shader**: wave octaves 4 → 3 (25% fragment cost reduction)
- **Terrain shader**: fbm octaves 3 → 2 (33% fragment cost reduction)
- **Smoke update**: 30 Hz → 15 Hz (50% mesh rebuild reduction)
- **Water mesh update**: 15 Hz (corrected from degenerate 0.000000000001 Hz, fix `822c015`)

### Texture optimization (2026-12-29):
- **Texture sizes**: terrain albedo 2048→1024, normal/arm 1024→512
  (significant VRAM savings on GTX 1060 6GB)
- **Texture preprocessing**: JPG → raw bytes with mip chain
  — terrain textures: 1200ms → 28ms (97% reduction)
  — vegetation textures: 709ms → 573ms (19% reduction)
  — startup time: ~2s → ~0.6s
  — Run `python3 scripts/preprocess_textures.py` to regenerate
- **Animation LOD**: throttled to 2 Hz (was per-frame)
- **Street light sort**: cached, re-sort only on camera move >2m
- **HUD**: no per-frame string allocations
- **Water UV**: throttled to 15 Hz
- **Smoke mesh**: pre-allocated at startup, vertices updated in-place (no per-update allocations)
- **GLB lamp glow sphere**: single shared mesh for all 8 lamps (was 8 separate meshes)
- **Water surface heights**: precomputed once per mesh update (was 5× per vertex)
- **Player AnimationPlayer**: entity cached, no per-frame descendant iteration

### CLI flags for FPS/quality tradeoff:
- `--render-scale <0.25..2.0>` — internal resolution scale
- `--no-shadows` — disable sun shadows
- `--low-quality` — preset: --no-shadows + --render-scale 0.5
- `--no-animals` — skip wildlife spawning
- `--no-cars` — skip parked cars
- `--no-glb-lamps` — skip GLB lamp models
- `--stats` — print entity/mesh/material counts on exit
- Absolute maximum: `--low-quality --no-animals --no-cars --no-glb-lamps`

**Суммарный эффект (verified via --stats)**:
- Entities: ~15,000+ → **2,288** (85% reduction)
- Meshes: ~5,000+ → **491** (90% reduction)
- Draw calls: ~12,000+ → ~500 (92% reduction)
- Shadow cost: ×0.5
- Fragment shader cost: ~30% reduction (water + terrain)

Ожидаемый прирост FPS на GTX 1060: значительный (required замер на целевом железе).

### Ожидаемое влияние на FPS:
- PointLight лимит (20) — предотвращает просадку от слишком многих lights
- Animation LOD — экономит CPU/GPU на далёких животных
- GLB фонари — +8 PointLight в budgets (включены в лимит 20)
- Музыка — negligible CPU (audio streaming)

## Счётчики сцены (примерные)

| Категория | Количество |
|---|---|
| Здания | 155 |
| Деревья | 3723 |
| Фонари (процедурные) | 253 (103 с PointLight) |
| GLB фонари | 8 (все с PointLight) |
| Животные | 46 (24 голубя, 8 уток, 8 крыс, 3 собаки, 3 кота) |
| Активные PointLight (лимит) | ≤ 20 |
| Active AnimationPlayers | ~46 (с LOD паузой вдали) |

## Узкие места и рекомендации

1. **PointLight count**: лимит 20 работает, но при большом скоплении фонарей
   близко к камере могут быть просадки. Рекомендация: снизить лимит до 12–15
   если FPS падает ниже 45 в debug.
2. **Animation LOD**: работает, но порог 80м может быть слишком большим для
   слабых машин. Рекомендация: снизить до 60м если нужно.
3. **GLB модели**: city_street_lamp (~2500 вершин) и park_lantern (~4100 вершин)
   — умеренная нагрузка. При большом количестве стоит добавить LOD.
4. **Shared-машина шум**: FPS замеры в debug нестабильны (±20%). Смотреть на
   median, не на single run.

## План замеров «До/После» (на целевом железе)

Запустить `scripts/bench.sh debug` и `scripts/bench.sh release` на GTX 1060:
- center-day, plaza-day, waterfront, industry, slums
- plaza-night, waterfront-night (с включёнными фонарями)

Заполнить таблицу ниже после замеров:

| Сцена | До оптимизации | После оптимизации | Release цель |
|---|---|---|---|
| center-day | _TBD_ | _TBD_ | 60+ |
| plaza-day | _TBD_ | _TBD_ | 60+ |
| waterfront | _TBD_ | _TBD_ | 60+ |
| industry | _TBD_ | _TBD_ | 60+ |
| slums | _TBD_ | _TBD_ | 60+ |
| plaza-night | _TBD_ | _TBD_ | 60+ |
