# RustWorld Tooling — Blood и будущие инструменты

## Blood (язык для dev-инструментов)

**Blood** — general-purpose системный язык от Anomaly (создатели OpenCode).
Используется **только для dev-инструментов**, НЕ для runtime игры.

### Зачем Blood?

- **Мультимодельная разработка**: Blood-скрипты могут описывать контракты
  (`needs`/`fails`/`provide`), которые читают разные ИИ-агенты (Vibe Mistral,
  DeepSeek/OpenCode и др.) для понимания ожидаемых интерфейсов.
- **Автоматизация проверок**: проверка контрактов ассетов, генерация отчётов,
  property-based тесты для математики игры.
- **Обмен контекстом**: Blood-скрипты могут генерировать `AI_HANDOFF.md`
  для быстрой адаптации следующей ИИ-модели.

### Установка

```sh
# Требования: Clang 16+, glibc 2.27+, CPU Intel Haswell / AMD Zen+
# (для старых CPU: BLOOD_CPU=generic)
curl -fsSLO https://github.com/anomalyco/blood/raw/HEAD/tools/install/install.sh
sh install.sh
export PATH="$HOME/.blood/bin:$PATH"   # добавить в ~/.bashrc
blood --version                         # проверка
```

Установлена версия **0.0.26** (linux-x86_64).

### Запуск

```sh
cd tools/blood
blood check          # проверка синтаксиса
blood test           # запуск тестов
blood run -- ../../assets   # запуск asset checker
```

### Интеграция в CI

`scripts/check.sh` опционально запускает Blood-проверки:
- если `blood` в PATH — выполняет `blood check` + `blood test` в `tools/blood/`
- если `blood` не установлен — пропускает с сообщением (не падает)

### Ограничения

- **Pre-alpha**: без обратной совместимости до 1.0
- Криптография/TLS не аудированы
- **НЕ использовать в production-коде игры** — только для dev-инструментов
- Runtime игры (Rust/Bevy) от Blood не зависит

### Структура tools/blood/

```
tools/blood/
├── package.blood          # Package manifest с entry point
└── src/
    └── main.blood         # Asset contract checker + тесты
```

Текущий инструмент: **asset contract checker** — проверяет наличие,
размер (>0) и магические заголовки обязательных ассетов
(`height.bin` → `DLHM`, `water.bin` → `DLWD`, GLB → `glTF` и т.д.).

Проверяемые модели (все GLB с магией `glTF`):

| Ассет | Что это | Источник |
|---|---|---|
| `models/hero.glb` | Главный герой (rиг, 20 анимаций) | mintdotgg, CC0 |
| `models/pigeon.glb` | Голуби (статичная) | mint.gg, CC0 |
| `models/duck.glb` | Утки (rиг, 4 анимации) | Gobkit, CC0 |
| `models/rat.glb` | Крысы (rиг, 4 анимации) | Gobkit, CC0 |
| `models/dog.glb` | Собаки-корги (rиг, 4 анимации) | Gobkit, CC0 |
| `models/cat.glb` | Коты (rиг, 12 анимаций) | Vuena, CC0 |
| `models/trees.glb` | Деревья | Poly Haven, CC0 |
| `models/cars/*.glb` | Припаркованные машины | процедурные |

## Hunyuan3D 2.1 (задел на будущее)

**Hunyuan3D 2.1** — открытая система генерации 3D-ассетов с PBR-текстурами
(металлические отражения, subsurface scattering), image-to-3D / text-to-3D.

- Репозиторий: https://github.com/Tencent-Hunyuan/Hunyuan3D-2.1
- **Что умеет**: генерация 3D-моделей (здания, животные, реквизит) из текста
  или изображения, с PBR-текстурами.
- **Ограничения**: нужна мощная GPU, веса моделей большие (гигабайты),
  лицензия — требует проверки перед использованием.
- **Статус**: интеграция отложена. Не скачиваем веса и не запускаем
  генерацию в рамках текущего этапа.
- **План**: рассмотреть для пополнения библиотеки ассетов (здания,
  животные) после завершения текущих фаз.

## Прочие инструменты

- `scripts/bench.sh` — бенчмарк FPS (median/1% low/max, debug+release)
- `scripts/screenshot.sh` — скриншоты через X11 xwd+ffmpeg
- `scripts/check.sh` — fmt + clippy + тесты + опциональный Blood
