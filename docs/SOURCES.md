# Источники графических решений и лицензии

Актуально на 2026-12-25. Честный аудит внешних репозиториев, упомянутых в ТЗ.

## wildreach (github.com/july20delete-cpu/wildreach)

**Лицензия: ОТСУТСТВУЕТ.** В репозитории нет файла LICENSE — по умолчанию код
«all rights reserved», копировать его в RustWorld нельзя.

Что изучено (только как описание техник, код не копировался):
- `water.wgsl` — layered waves, Schlick Fresnel, depth absorption, foam
- `terrain.wgsl` — multi-biome splatting, triplanar rock, GGX
- `sky.wgsl` — Rayleigh/Mie, звёзды, volumetric clouds
- `foliage.wgsl`, `weather_rain.wgsl`, `post_fx.wgsl`

**Важно:** значительная часть этих техник **уже реализована оригинально в RustWorld**:
- вода: flow-map волны с аналитическим градиентом, поглощение по глубине,
  пена на порогах и у берега, Fresnel-отражение неба (`assets/shaders/water.wesl`);
- рельеф: multi-layer splatting + **tripplanar-проекция скал** с whiteout-блендингом
  нормалей (`assets/shaders/terrain.wesl`);
- небо: физическое `Atmosphere::earth` Bevy (Rayleigh/Mie из коробки).

## 3d-world (github.com/bagobor/3d-world)

**Лицензия: MIT** (copyright 2026 Denis) — код можно адаптировать с атрибуцией.

Что изучено:
- `assets/shaders/planet/*.wesl` — GPU compute-шейдеры планетарной симуляции
  (гидравлика, осадки, растительность, фауна).

**Вывод:** шейдеры 3d-world targeting **другой домен** — compute-симуляция планеты,
а не Bevy Material рендеринг. Прямого адаптации для водного/рельефного рендера
RustWorld нет; техники симуляции (virtual pipes) в RustWorld уже реализованы
оригинально на CPU (`src/island/water.rs`).

## Что взято в RustWorld из внешних источников

- **Ничего дословно.** Все шейдеры и системы RustWorld написаны оригинально.
- Новые улучшения этой сессии (water `sky_tint` с закатным теплом) — оригинальный
  код, inspired общими графическими техниками (Fresnel, depth-based tint), а не
  копией чужого кода.
- Фототекстуры: Poly Haven (CC0), см. `assets/textures/CREDITS.md`.
- Рельеф/вода-донор: SlavaDobro/Game (CC0).

## Рекомендация

Если в будущем нужны готовые шейдеры wildreach — сначала получить от автора
явное разрешение на лицензирование (MIT/Apache-2.0/CC0). До тех пор использовать
только описания техник.
