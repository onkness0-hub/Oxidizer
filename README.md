# Oxidizer

**Автоматический оптимизатор настроек Rust (New Engine / Ferrite) под конкретное железо.**  
Один клик — и `client.cfg` подогнан под твои GPU, VRAM, ОЗУ, процессор и экран. Без ручного выбора пресетов, инжектов и вмешательства в EAC.

[![CI](https://github.com/onkness0-hub/Oxidizer/actions/workflows/ci.yml/badge.svg)](https://github.com/onkness0-hub/Oxidizer/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/onkness0-hub/Oxidizer?color=ff7a1a)](https://github.com/onkness0-hub/Oxidizer/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-orange.svg)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-1f6feb)
![Rust](https://img.shields.io/badge/Rust-2024%20edition-b7410e?logo=rust&logoColor=white)

![Стартовый экран Oxidizer](docs/screenshot-start.png)

## Что делает

1. **Находит Rust.** Steam и библиотеки (`libraryfolders.vdf`), ветка `new-engine`, манифест сборки, `cfg\client.cfg`, параметры запуска. Если игра стоит в нестандартном месте — папку можно указать вручную.
2. **Сканирует железо.** Процессор и число потоков, ОЗУ, видеокарты и объём VRAM (реестр + лог движка), дисплей и герцовку, версию Windows.
3. **Разбирает лог Ferrite.** Какую GPU реально выбрал движок и почему, версию Vulkan и драйвера, статус `meets the minimum` / `below the minimum`, выходы за бюджет VRAM, всплески GPU-времени, неизвестные команды запуска.
4. **Считает профиль и правит `client.cfg`.** Только при закрытой игре: резервная копия → пересчёт 39 параметров → атомарная запись с сохранением форматирования и переводов строк.
5. **Показывает, что изменилось и почему.** Для каждого параметра — старое значение, новое и объяснение. Кнопка **«ИГРАТЬ»** запускает Rust через Steam (`steam://rungameid/252490`).
6. **Умеет откатиться.** «Откатить изменения» возвращает `client.cfg` из резервной копии (только при закрытой игре).
7. **Проверяет обновления.** «Проверить обновления» запрашивает последний релиз через GitHub Releases API и сравнивает его с установленной версией; если вышла новая — открывает страницу релиза в браузере.

![Экран результата Oxidizer](docs/screenshot-result.png)

## Почему это безопасно для EAC

Oxidizer не делает ничего, что могло бы конфликтовать с Easy Anti-Cheat:

- не инжектит DLL, не читает память игры и не перехватывает её API;
- не эмулирует ввод, не автоматизирует игровые действия и не «ускоряет» сеть;
- не изменяет файлы движка, кроме пользовательского `cfg\client.cfg`;
- не трогает параметры запуска Steam и настройки системы;
- правит конфиг только когда Rust закрыта: если игра запущена, сначала предложит закрыть её (вежливо через `WM_CLOSE`, при отказе — принудительно);
- перед каждой записью создаёт резервную копию и умеет её восстановить.

Всё, что нужно приложению, — обычные пользовательские файлы и стандартные вызовы Windows API (реестр, `GlobalMemoryStatusEx`, Toolhelp, перечисление дисплеев).

## Как подбирается профиль

Пресетов на выбор нет: уровень считается из характеристик железа и данных лога Ferrite.

| Уровень | Название | Ориентир (типичные видеокарты и условия) | Потолок FPS |
|:---:|---|---|:---:|
| 0 | Минимальный | встроенная графика, GPU ниже минимума движка, VRAM < 2,5 ГБ, очень слабый CPU | 60 |
| 1 | Лёгкий | RTX 2050, GTX 1650/1050, RX 6500/5500, Arc A380; ОЗУ < 9 ГБ или CPU ≤ 2 потоков | 75 |
| 2 | Сбалансированный | RTX 3050/4050/2060, GTX 1660, RX 6600/5600, Arc A750; VRAM ≤ 6,5 ГБ или ОЗУ < 15 ГБ | 100 |
| 3 | Высокий | RTX 3060/3070/4060/4060 Ti/5060, RX 7600/9060, Arc B570/B580; VRAM ≤ 11,5 ГБ | 120 |
| 4 | Максимальный | RTX 4070/5070 и новее, RTX 3080/3090, RX 7800/9070 и новее | 144 |

Итоговый лимит FPS — меньшее из герцовки основного монитора и потолка уровня (не ниже 30).

Ограничения, которые срезают уровень, даже если GPU мощная:

- **VRAM:** < 2,5 ГБ → уровень 0; ≤ 6,5 ГБ → не выше 2; ≤ 11,5 ГБ → не выше 3.
- **ОЗУ:** < 9 ГБ → не выше 1; < 15 ГБ → не выше 2. Пороги с запасом, чтобы ловить машины с 8 и 16 ГБ, у которых система показывает ~7,6–8,1 и ~15,9–16,3 тыс. МБ.
- **CPU:** ≤ 2 потоков → не выше 1; ≤ 4 потоков → не выше 2.
- **Данные лога:** встроенная GPU или статус `below the minimum` → уровень 0.
- **Режим экономии VRAM:** VRAM ≤ 4,6 ГБ или в логе были выходы за бюджет — сильнее ужимаются облака, вода, отражения и дальность.

Главный принцип: **оптимизатор только снижает нагрузку**.

- числовые параметры стоимости снижаются до целевого значения, но не поднимаются, если у игрока уже стоит более лёгкое значение;
- `graphics.lodbias` только увеличивается (раньше включаются упрощённые модели);
- выключатели, которые уже выключены, никогда не включаются обратно;
- `graphics.vsync` выключается ради минимальной задержки ввода, а `fps.limit` всегда получает положительный лимит;
- повторный СТАРТ на уже настроенном конфиге ничего не ломает: если менять нечего, приложение сообщает, что профиль уже оптимален, и не плодит лишние бэкапы.

## Что меняется в `client.cfg`

39 параметров из шаблонов New Engine (`client.cfg`, `default_graphics.cfg`):

- **Видеопамять и дальность:** `graphics.drawdistance`, `graphics.af`, `graphics.volumetric_clouds`, `reflection.planarreflections`, `water.reflections`, `water.quality`.
- **Геометрия и мир:** `mesh.quality`, `tree.quality`, `tree.meshes`, `terrain.quality`, `decor.quality`, `grass.quality`, `grass.displacement`, `particle.quality`, `graphics.lodbias`, `graphics.parallax`.
- **Тени, свет и эффекты:** `graphicssettings.shadowqualitypreset`, `graphics.shadowlights`, `graphics.giquality`, `effects.ao`, `effects.shafts`, `graphics.contactshadows`, `graphics.impostorshadows`, `graphicssettings.softparticles`, `graphicssettings.pixellightcount`, `graphicssettings.particleraycastbudget`, `effects.maxgibs`, `graphics.dof`, `effects.bloom`, `effects.lensdirt`, `effects.motionblur`, `effects.vignet`, `effects.antialiasing`.
- **Отклик и кадры:** `graphics.vsync`, `fps.limit`, `fps.limitinbackground`, `fps.backgroundlimit`, `fps.limitinmenu`, `fps.menulimit`.

Если какого-то ключа в `client.cfg` нет, он добавляется со значением профиля. Остальные строки, комментарии, регистр ключей, CRLF/LF и наличие финального перевода строки сохраняются.

### Параметры запуска Steam

Oxidizer **не меняет** параметры запуска. Но если в логе движок написал `Command 'high' not found`, приложение подскажет, что New Engine игнорирует `-high` (и подобные устаревшие ключи), и предложит убрать их вручную в Steam → Свойства Rust → Параметры запуска.

## Бэкапы и откат

- Резервные копии: `%LOCALAPPDATA%\Oxidizer\backups\<id>\client.cfg` + `meta.json` (дата, путь, число изменений, профиль, GPU).
- Хранятся 12 последних копий.
- Активный бэкап последнего применения записан в `%LOCALAPPDATA%\Oxidizer\state.json`; там же хранится ручной путь к Rust.
- Кнопка **«Откатить изменения»** на экране результата возвращает `client.cfg` из активного бэкапа. Пока игра запущена, откат отклоняется.
- Вручную: закрой Rust и скопируй `client.cfg` из нужной папки бэкапа в `<папка Rust>\cfg\client.cfg`.

## Обновления

- Кнопка **«Проверить обновления»** есть на стартовом экране, на экране результата и в окне «Как это работает».
- Запрос идёт только по нажатию: один `GET` к `api.github.com/repos/onkness0-hub/Oxidizer/releases/latest` через системный WinHTTP (TLS Windows, без сторонних библиотек и без отправки данных о ПК).
- Если на GitHub вышла версия новее установленной, Oxidizer покажет список изменений и предложит открыть страницу релиза в браузере. Автоскачивания и фоновых проверок нет.
- Если интернета нет или GitHub недоступен, окно подскажет открыть страницу релизов вручную.

## Требования

- Windows 10 или 11 (x64).
- Microsoft Edge WebView2 Runtime — встроен в Windows 11 и почти всегда уже есть в Windows 10 (ставится вместе с Edge/Steam).
- Steam и установленная **Rust (ветка New Engine / Ferrite)** с файлом `cfg\client.cfg` (запусти игру хотя бы раз, чтобы он появился).
- Права администратора обычно не нужны, если папка игры доступна на запись.

## Запуск

1. Скачай `Oxidizer.exe` со страницы [Releases](https://github.com/onkness0-hub/Oxidizer/releases) или собери сам (см. ниже).
2. Закрой Rust.
3. Запусти `Oxidizer.exe` → **СТАРТ** → посмотри изменения → **ИГРАТЬ**.

> `Oxidizer.exe` пока не подписан сертификатом, поэтому SmartScreen может показать предупреждение «Windows защитила ваш компьютер». Это нормально для открытых сборок: «Подробнее» → «Выполнить в любом случае».

## Сборка из исходников

Нужен [Rust](https://rustup.rs/) stable (edition 2024, рекомендуется 1.85+) и один из компоновщиков:

- Visual Studio Build Tools с компонентом «C++ build tools» (MSVC), либо
- WinLibs (MinGW-w64): `winget install BrechtSanders.WinLibs.POSIX.UCRT` + цель `rustup target add x86_64-pc-windows-gnu`.

```powershell
git clone https://github.com/onkness0-hub/Oxidizer.git
cd Oxidizer

.\build.ps1 -Test       # 21 юнит-тест
.\build.ps1 -Release    # релизная сборка → Oxidizer.exe рядом со скриптом
.\build.ps1 -Release -Run
```

`build.ps1` сам выбирает тулчейн: MSVC, если находит `link.exe` / Build Tools, иначе GNU-тулчейн + WinLibs (каталог сборки при этом выносится в `%LOCALAPPDATA%\Oxidizer-target`, чтобы MinGW не спотыкался о кириллицу в пути). Готовый exe самодостаточен: HTML/CSS/JS встроены в бинарник через `include_str!`, внешних ресурсов нет. В debug-сборке включены DevTools WebView2.

## Тесты

```powershell
.\build.ps1 -Test
```

21 юнит-тест покрывает парсинг и форматирование `client.cfg`, VDF/ACF Steam, разбор логов Ferrite, оценку видеокарт по названию, ограничения по VRAM/ОЗУ/потокам, подбор профиля для RTX 3050, идемпотентность, уважение уже низких настроек, а также разбор ответа GitHub Releases API и сравнение версий (включая предрелизы).

В репозитории настроен CI (GitHub Actions): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` и релизная сборка на `windows-latest`.

## Ограничения

- Только **Rust New Engine (Ferrite)** в Steam на Windows. Старый Unity-клиент не поддерживается — Oxidizer честно скажет об этом и предложит переключиться на ветку `new-engine`.
- Не обновляет драйверы, не меняет параметры запуска, BIOS, Windows и файлы игры, кроме `client.cfg`.
- Уровень GPU определяется по названию модели; для экзотических или неизвестных дискретных карт берётся средняя оценка, которую всё равно ограничивают VRAM, ОЗУ и данные лога.
- New Engine активно развивается: набор ключей и формат лога могут меняться. Если ключа нет в конфиге, Oxidizer добавит его со значением профиля; незнакомые ключи не трогаются.
- Приложение не заменяет апгрейд: на встроенной графике или GPU ниже минимума движка даже минимальные настройки не гарантируют стабильный FPS.

## Структура проекта

```
Oxidizer/
├─ src/
│  ├─ main.rs          окно (tao), WebView2 (wry), IPC, сценарии СТАРТ/откат/путь/обновления
│  ├─ steam.rs         поиск Steam и Rust, VDF/ACF, параметры запуска, запуск игры
│  ├─ sysinfo.rs       железо, парсинг логов Ferrite, процессы Rust, закрытие игры
│  ├─ config.rs        client.cfg, атомарная запись, бэкапы, state.json
│  ├─ optimizer/       подбор профиля и 39 параметров
│  │  ├─ mod.rs        публичные типы и главная функция plan()
│  │  ├─ tiers.rs      оценка видеокарты и выбор уровня профиля
│  │  ├─ params.rs     таблица параметров и правила их значений
│  │  ├─ verdict.rs    вердикты, заметки и диагностика
│  │  └─ tests.rs      юнит-тесты оптимизатора
│  ├─ update.rs        проверка обновлений через GitHub Releases API (WinHTTP)
│  └─ shell.rs         открытие папок в проводнике и ссылок в браузере
├─ ui/                 index.html, style.css, app.js (встраиваются в exe)
├─ docs/               скриншоты для README
├─ .github/            CI и шаблоны issue / pull request
├─ build.ps1           сборка/тесты (MSVC или GNU + WinLibs)
├─ CHANGELOG.md        история версий
├─ CONTRIBUTING.md     как помочь проекту
├─ SECURITY.md         политика безопасности
├─ Cargo.toml / Cargo.lock
└─ LICENSE
```

## Участие в проекте

Проект открыт для идей, багрепортов и pull request'ов:

- как собрать, что проверить перед PR и каких правил придерживаться — в [CONTRIBUTING.md](CONTRIBUTING.md);
- история изменений — в [CHANGELOG.md](CHANGELOG.md);
- как сообщить об уязвимости — в [SECURITY.md](SECURITY.md);
- идеи и ошибки — через [Issues](https://github.com/onkness0-hub/Oxidizer/issues) (шаблоны подскажут, какие данные приложить).

## Лицензия

[MIT](LICENSE).

Oxidizer — независимый проект сообщества. Не связан с Facepunch Studios, Valve или Easy Anti-Cheat. Rust и Steam — товарные знаки их владельцев.
