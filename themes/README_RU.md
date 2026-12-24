# Готовые темы

[English](README.md) · [**Русский**](README_RU.md)

Темы не трогают fastfetch и сохраняют меню запуска приложений пользователя
(включая его значок/изображение кнопки). Simple Application Launcher не требуется.

В Kolira входят девять тем, включая `sakura-dream` и `asuka-eva2`. Установщик добавляет новые и заменяет
изменённые комплектом темы, если вы не меняли их сами (ничего не применяется);
`install-kolira.sh --no-themes` пропускает их. Вручную:

```bash
kolira import themes/glass        # затем: kolira apply glass
```

Темы оформляют собственные панели пользователя и никогда не приносят раскладку (`docs/THEMES.md`).

У каждой темы есть обои по умолчанию в `wallpaper/` и коллекция под её палитру.
Дополнительные файлы в `wallpaper-collection/` доступны офлайн. Удалённые
изображения для активной темы могут скачиваться в фоне.
[Wallpaper Manager](../docs/WALLPAPER_MANAGER.md)

Каждая папка использует формат экспорта Kolira. В ней лежат настройки внешнего
вида (см. `docs/THEMES.md`), а пути к домашнему каталогу записаны через `$HOME`.
Позиции значков рабочего стола и снимки Look & Feel опущены. Публичный экспорт
включает только ресурсы, помеченные как распространяемые. После импорта диалог
Kolira *This Theme Needs* или `kolira deps NAME --install` может загрузить
недостающие ресурсы из их источников. Системные пакеты открываются в терминале
с одной командой установки.

Код этого репозитория — MIT; каждый ресурс ниже сохраняет свою лицензию. Остальные
файлы — это конфигурация, написанная для этих тем (цвета, шрифты, CSS, настройки
эффектов); промпт oh-my-posh — собственная тема oh-my-posh `aliens` (MIT,
https://github.com/JanDeDobbeleer/oh-my-posh).

## glass

Тёмное полупрозрачное стекло: блюр везде, Kvantum OrchisDark, акцент от монохромных обоев Сатурна

**Включённые ресурсы**

| Ресурс | Название | Лицензия | Источник |
|---|---|---|---|
| color-scheme | Breeze1 | LGPL-2.0-or-later (производная от KDE Breeze) | [ссылка](https://invent.kde.org/plasma/breeze) |
| look-and-feel | glass | MIT (kolira) | — |
| btop | noctalia | MIT (сгенерировано noctalia) | — |
| wallpaper | glass-saturn-mono.jpg | Public domain (NASA/JPL-Caltech/Space Science Institute, PIA17172; обесцвечено) | [ссылка](https://commons.wikimedia.org/wiki/File:PIA17172_Saturn_eclipse_mosaic_bright_crop_(cropped).jpg) |

**Зависимости** (устанавливаются по запросу из их источника)

| Тип | Название | Откуда | Ссылка |
|---|---|---|---|
| icons | Yet Another Monochrome Icon Set For KDE Plasma | KDE Store (совпадение поиска — подтвердите) | [ссылка](https://store.kde.org/p/2303161) |
| gtk | Fluent-Dark | AUR | [ссылка](https://aur.archlinux.org/packages/fluent-gtk-theme) |
| decoration | org.kde.klassy | AUR | [ссылка](https://aur.archlinux.org/packages/klassy) |
| widget-style | kvantum | Пакет Arch | [ссылка](https://archlinux.org/packages/?q=kvantum) |
| kwin-effect | better_blur_dx | AUR | [ссылка](https://aur.archlinux.org/packages/kwin-effects-better-blur-dx) |
| oh-my-posh | oh-my-posh (промптам обычно нужен Nerd Font) | AUR | [ссылка](https://ohmyposh.dev/docs/installation/linux) |
| kvantum | Orchis kvantum | KDE Store (совпадение поиска — подтвердите) | [ссылка](https://store.kde.org/p/1458909) |

## Paper

Светлая, плоская и тёплая: Kvantum Sandstone, без прозрачности, акварельные обои

**Включённые ресурсы**

| Ресурс | Название | Лицензия | Источник |
|---|---|---|---|
| color-scheme | KoliraPaper | LGPL-2.0-or-later (производная от KDE Breeze Light) | [ссылка](https://invent.kde.org/plasma/breeze) |
| look-and-feel | paper | MIT (kolira) | — |
| btop | paper | MIT (kolira) | — |
| wallpaper | paper-falat-sviciaz.jpg | Public domain (Юлиан Фалат, Śviciaź, 1883–84; Национальный музей в Варшаве) | [ссылка](https://commons.wikimedia.org/wiki/File:%C5%9Avicia%C5%BA._%D0%A1%D1%8C%D0%B2%D1%96%D1%86%D1%8C%D0%B7%D1%8C_(J._Fa%C5%82at,_1883-84).jpg) |

**Зависимости** (устанавливаются по запросу из их источника)

| Тип | Название | Откуда | Ссылка |
|---|---|---|---|
| icons | klassy | AUR | [ссылка](https://aur.archlinux.org/packages/klassy) |
| gtk | Fluent-Light | AUR | [ссылка](https://aur.archlinux.org/packages/fluent-gtk-theme) |
| widget-style | kvantum | Пакет Arch | [ссылка](https://archlinux.org/packages/?q=kvantum) |
| kwin-effect | better_blur_dx | AUR | [ссылка](https://aur.archlinux.org/packages/kwin-effects-better-blur-dx) |
| kwin-effect | glass | AUR | [ссылка](https://aur.archlinux.org/packages/kwin-effects-glass-git) |
| oh-my-posh | oh-my-posh (промптам обычно нужен Nerd Font) | AUR | [ссылка](https://ohmyposh.dev/docs/installation/linux) |
| kvantum | Sandstone | KDE Store (совпадение поиска — подтвердите) | [ссылка](https://store.kde.org/p/2355624) |

## everforest

Everforest Dark Medium: матовая зелёная палитра, виджеты/GTK Breeze и тёмные лесные обои.

**Включённые ресурсы**

| Ресурс | Название | Лицензия | Источник |
|---|---|---|---|
| color-scheme | Everforest | LGPL-2.0-or-later (производная от KDE Breeze) | [ссылка](https://invent.kde.org/plasma/breeze) |
| look-and-feel | glass | MIT (kolira) | — |
| wallpaper | `les_derevia_mrachnyj_125841_2560x1440.jpg` | Право на распространение не подтверждено, исключено из `--public` экспорта | Файл пользователя |

**Зависимости** (устанавливаются по запросу из их источника)

| Тип | Название | Откуда | Ссылка |
|---|---|---|---|
| icons | Yet Another Monochrome Icon Set For KDE Plasma | KDE Store (совпадение поиска — подтвердите) | [ссылка](https://store.kde.org/p/2303161) |
| decoration | org.kde.klassy | AUR | [ссылка](https://aur.archlinux.org/packages/klassy) |
| kwin-effect | better_blur_dx | AUR | [ссылка](https://aur.archlinux.org/packages/kwin-effects-better-blur-dx) |
| oh-my-posh | oh-my-posh (промптам обычно нужен Nerd Font) | AUR | [ссылка](https://ohmyposh.dev/docs/installation/linux) |
| kvantum | Orchis kvantum | KDE Store (совпадение поиска — подтвердите) | [ссылка](https://store.kde.org/p/1458909) |

## dracula

Палитра Dracula на стекле: фиолетовый акцент, перекрашенный Kvantum, блюр

**Включённые ресурсы**

| Ресурс | Название | Лицензия | Источник |
|---|---|---|---|
| color-scheme | KoliraDracula | MIT (сгенерировано kolira) | — |
| kvantum | KoliraDracula | GPL-3.0-or-later (перекрашено из Kvantum KvArc) | — |
| look-and-feel | glass | MIT (kolira) | — |
| wallpaper | dracula-kde.png | MIT (Dracula Theme) | [ссылка](https://github.com/dracula/wallpaper) |

**Зависимости** (устанавливаются по запросу из их источника)

| Тип | Название | Откуда | Ссылка |
|---|---|---|---|
| icons | Yet Another Monochrome Icon Set For KDE Plasma | KDE Store (совпадение поиска — подтвердите) | [ссылка](https://store.kde.org/p/2303161) |
| gtk | Fluent-Dark | AUR | [ссылка](https://aur.archlinux.org/packages/fluent-gtk-theme) |
| decoration | org.kde.klassy | AUR | [ссылка](https://aur.archlinux.org/packages/klassy) |
| widget-style | kvantum | Пакет Arch | [ссылка](https://archlinux.org/packages/?q=kvantum) |
| kwin-effect | better_blur_dx | AUR | [ссылка](https://aur.archlinux.org/packages/kwin-effects-better-blur-dx) |
| oh-my-posh | oh-my-posh (промптам обычно нужен Nerd Font) | AUR | [ссылка](https://ohmyposh.dev/docs/installation/linux) |

## frutiger-aero-light

Frutiger Aero Light — Windows 7 в исходном виде: белые окна с чёрным текстом, стеклянные заголовки Aero с чёрными светящимися надписями (Se7en Aero Light), светлый Kvantum, стеклянные GTK 3 и libadwaita, GTK Windows 7, значки Seven, курсоры Aero, обои Frutiger Aero CC0

**Включённые ресурсы**

| Ресурс | Название | Лицензия | Источник |
|---|---|---|---|
| color-scheme | KoliraFrutigerAeroLight | MIT (сгенерировано kolira) | — |
| kvantum | KoliraFrutigerAeroLight | GPL-3.0-or-later (перекрашено из Kvantum KvRoughGlass) | — |
| aurorae | Se7enAeroLight | GPL-2.0 (производное от Se7en Aero от Infinality: чёрный текст заголовков) | [ссылка](https://store.kde.org/p/1406638) |
| konsole-scheme | KoliraFrutigerAeroLight | MIT (сгенерировано kolira) | — |
| wallpaper | frutiger-aero-bubble.jpg | CC0-1.0 (leeviaho12, через Wikimedia Commons) | [ссылка](https://commons.wikimedia.org/wiki/File:Frutiger_Aero_(1).jpg) |

**Зависимости** (устанавливаются по запросу из их источника)

| Тип | Название | Откуда | Ссылка |
|---|---|---|---|
| icons | Seven Icons for KDE | KDE Store | [ссылка](https://store.kde.org/p/1631627) |
| cursors | Aero Mouse Cursors with Drop Shadow | KDE Store | [ссылка](https://store.kde.org/p/999972) |
| gtk | Aero | KDE Store | [ссылка](https://store.kde.org/p/1012735) |
| widget-style | kvantum | Пакет Arch | [ссылка](https://archlinux.org/packages/?q=kvantum) |
| kwin-effect | better_blur_dx | AUR | [ссылка](https://aur.archlinux.org/packages/kwin-effects-better-blur-dx) |
| kwin-effect | kwin4_effect_shapecorners | AUR | [ссылка](https://aur.archlinux.org/packages/kwin-effect-rounded-corners-git) |
| discord-client | Vesktop (Discord с Vencord) — или установите Vencord в Discord: https://vencord.dev/download/ | AUR | [ссылка](https://vencord.dev/download/) |
| oh-my-posh | oh-my-posh (промптам обычно нужен Nerd Font) | AUR | [ссылка](https://ohmyposh.dev/docs/installation/linux) |
| plasma-theme | Se7en Aero Plasma Style | KDE Store | [ссылка](https://store.kde.org/p/1407084) |

## minecraft-overworld-dark

Полупрозрачные серо-каменные поверхности со стеклянным Better Blur DX и зелёными акцентами травы, квадратные объёмные Qt/GTK-контролы, детали дубовой панели и воксельный ночной пейзаж. Better Blur DX включён; стандартный блюр KWin и переключатели анимаций выключены. Раскладки панелей и fastfetch сохраняются.

В комплект под лицензией MIT входят SVG и конфиг Kvantum `MinecraftOverworld`, цветовая схема KDE, 22 пиксельных SVG-значка `Kolira-Overworld` с наследованием `breeze,hicolor`, умолчания Look & Feel, семейство Zed, палитры btop/Konsole и сгенерированные ИИ ночные обои. Файл `minecraft-overworld-dark/LICENSE` включается в экспорт.

Внешние зависимости: Better Blur DX, плагин виджетов Kvantum, декорация Klassy и шрифт Monocraft (`otf-monocraft` в AUR); GTK использует системную базу Breeze. VS Code/Cursor используют встроенную тему Default Dark Modern с локальными переопределениями цветов. Для этой темы ничего не скачивается из магазина расширений редактора. Размеры шрифтов при применении остаются пользовательскими.

Вложенный `export.json` покрывает файлы SHA-256, поэтому установщик и `kolira import themes/minecraft-overworld-dark` используют один и тот же проверенный пакет.

## sakura-dream

Светлая пастельно-розовая тема Plasma с фиксированным сакуровым акцентом, скруглёнными окнами Klassy, полупрозрачными поверхностями и подходящей палитрой приложений.

| Включённый ресурс | Лицензия и источник |
|---|---|
| Цветовые схемы KDE и Konsole KoliraSakura, Look & Feel Sakura Dream, сгенерированные палитры приложений | MIT, Kolira |
| Стиль Kvantum SakuraOrchis | GPL-3.0-or-later, перекраска Sakura Dream из [Orchis KDE](https://github.com/vinceliuice/Orchis-kde) |
| Пастельно-розовые значки `Kolira-Sakura` | GPL-3.0-only, адаптация Sakura Dream [Mignon от Igor Moraes и участников](https://github.com/igorfmoraes/Mignon-icon-theme) |
| `sakura-dream-wall-1.png` | Оригинальные обои 3840 × 2160. Мейнтейнер Kolira подтвердил право на распространение 2026-11-24. [Источник](https://wallhaven.cc/w/o3x3qm). |

Тема использует Klassy, Better Blur DX, Oh My Posh и `Fluent-pink-Light`, когда они доступны. Этот пакет репозитория включает оригинальные обои рабочего стола. Остальные оригинальные изображения перечислены для справки.
[Вторые](https://wallhaven.cc/w/o3kw6p), [третьи](https://wallhaven.cc/w/2y7dy9).

## asuka-eva2

Чёрно-красная тема Аски / Evangelion Unit-02 на основе `dracula`: почти чёрные поверхности с акцентом Eva-red (`#E2231A`), перекрашенный Kvantum и шрифты M PLUS 1 + JetBrains Mono. Тема использует непрозрачные панели и поверхности Breeze Dark, заголовки Klassy с непрозрачностью 100% и радиусом 10, сплошные фоны Wofi, а также непрозрачные фоны Kitty, Alacritty, Ghostty и Konsole. Better Blur DX включён для поверхностей, поддерживающих блюр, с силой 11 и радиусом 10. GTK 3 и GTK 4 обе используют M PLUS 1.
Палитры приложений (терминалы, Zed, Konsole, btop, браузеры, редакторы, лаунчеры) генерируются из палитры пакета; `kolira lint` не выдаёт предупреждений.

| Включённый ресурс | Лицензия и источник |
|---|---|
| Цветовые схемы KDE и Konsole `KoliraAsukaEva2`, тема Zed `Kolira asuka-eva2`, Look & Feel `kolira-asuka-eva2`, тема btop `kolira`, сгенерированные палитры приложений | MIT, Kolira |
| Стиль Kvantum `KoliraAsukaEva2` | GPL-3.0-or-later, перекрашено из Kvantum KvArc |
| `asuka-eva2-wall.png` | Авторское право, **не распространяется**. [Wallhaven w/lyg3ol](https://wallhaven.cc/w/lyg3ol). Исключено из `--public` экспорта (только локальное использование). |

Внешние зависимости (устанавливаются по запросу): Fluent-Dark GTK, декорация Klassy, Kvantum, Better Blur DX, oh-my-posh и шрифты `M PLUS 1` / `JetBrains Mono`. Если шрифты не установлены, используется системный; размеры шрифтов при применении остаются пользовательскими. Foot, Fuzzel, WezTerm и браузерные интеграции сохраняют собственные настройки прозрачности пользователя.

## material-you

Тёмный Material You с приглушёнными графитовыми поверхностями, синим акцентом из обоев, полупрозрачным рабочим столом в стиле Glass и фотографией мелководья на Тиносе. В комплект входит сохранённая палитра.

В комплект входят цветовая схема KDE `KoliraMaterialYou` (MIT, сгенерировано), Look & Feel `glass` (MIT), тема btop `noctalia` (MIT), сгенерированные ресурсы цветов Zed/Konsole/Neovim и редакторов, а также `shallow-waters-tinos.jpg` от Jules Verne Times Two (CC BY-SA 4.0). [Источник и атрибуция](https://commons.wikimedia.org/wiki/File:Shallow_waters,_Isternion_Beach,_Tinos,_Greece_julesvernex2.jpg)
Личные пути домашнего каталога, полные профили браузеров, копии библиотек значков и кэши сторонних расширений редакторов исключены из публичного пакета.

Внешние зависимости сохраняют свои лицензии: значки YAMIS, Kvantum OrchisDark, Fluent-Dark GTK, декорация Klassy, Better Blur DX и Noto Sans. Их метаданные используют существующие источники в пакете; в репозиторий они не копируются.

## Как добавить тему

1. Сделайте нужный вид и сохраните: `kolira save NAME --description=…`.
2. Отметьте, что можно распространять (свои обои, свой Look & Feel…):
   `kolira license NAME ASSET --license=SPDX --source=URL` (`kind:name`, когда два
   ресурса делят имя). Всё непомеченное остаётся вне пакета и становится зависимостью.
3. `kolira export NAME --dir=themes/NAME --public`, проверьте папку, откройте PR.

## Охват приложений

У всех пакетов есть палитра base16, явные `app_targets[]` и офлайн-ресурсы для
первых десяти групп приложений из [APPLICATIONS.md](../docs/APPLICATIONS.md).
Cursor / VS Code используют встроенные Default Dark/Light Modern плюс переопределения
цветов/токенов палитры, без установки расширений. Zed получает сгенерированную
MIT-тему; Neovim — данные палитры и фиксированный загрузчик ядра. Существующие
размеры шрифтов терминала, сочетания клавиш и поведение остаются локальными.
Прозрачность/блюр схемы Konsole и прозрачность Kitty остаются с сохранённой темой.

Zen и Firefox несут нативный акцент и день/ночь в переносимом слоте `kolira.default`
user.js, сопоставленном с фактическим профилем получателя по умолчанию. Они не
включают поддержку таблиц стилей и не патчат userChrome, кнопки панели, подписи
или значки. Устаревший управляемый браузерный CSS выведен из эксплуатации; старые
UI-скины, настройки плотности/прозрачности и произвольный UI-CSS исключены из пакетов.
Obsidian использует локально выбранные хранилища; первый выбор описан в контракте
приложения. Pywalfox намеренно остаётся дополнительным opt-in, требующим настроенного
нативного host/addon и базовой линии; в комплектных темах он не включается.

Все пакеты также содержат данные второй партии P0 № 11–20: fish/Pure, btop/Cava,
Yazi/bat, Wofi/fzf, lazygit/Zellij и нативное оформление для OpenCode V2, Claude
Code и Codex. OMP перекрашивается только при существующем подключении. AI-креденшелы,
модели, permissions и исполняемые hooks не входят в пакеты. Границы автоматического
включения — в [APPLICATIONS.md](../docs/APPLICATIONS.md).

Обновление 2026-11-16: GTK/Breeze и KDE-ресурсы/поля цветов согласованы с `palette`;
Alacritty/Ghostty/OMP также обновляются. Снимки браузеров содержат нативный акцент +
день/ночь, без генерируемого chrome CSS. Ресурсы прозрачности и формы widgets
сохраняются. Акцент пакетной палитры не вычисляется заново из текущих обоев при каждом
Apply (`accent_from_wallpaper=false`).

Третья партия: все пакеты содержат нативные ресурсы палитры для Micro, lsd/Glow,
Chromium/Chrome, GIMP 3, Heroic, Prism, Vim, mpv/Cliamp и VSCodium. В каждом 35 явных
`app_targets`; LibreOffice исключён. Chromium/Chrome: ресурс требует ручной
загрузки/reload и сброса в браузере. Обновление исходной палитры требует повторного
запуска maintenance-генератора; явные сохранённые ресурсы при Apply имеют приоритет
над fallback-генерацией. [Контракт](../docs/APPLICATIONS.md).

Генератор сохраняет выбор акцента Plasma от обоев: `glass` и `material-you` — `true`,
остальные шесть — `false`. Прикладные ресурсы по-прежнему берут сохранённую палитру
пакета. `theme.json`, `manifest.json` и канонический ключ `kdeglobals` согласованы,
конфликтующие варианты регистра удаляются.

Выбранная KDE-схема сохраняется при maintenance refresh. По решению пользователя в
комплектных темах остаются BreezeLight/BreezeDark; генератор не подменяет их схемой
Kolira. Прикладные ресурсы продолжают брать цвета из сохранённой палитры.

Все пакеты также несут данные палитры для Starship, tmux, Foot и WezTerm (35 явных
app targets на пакет). WezTerm Lua и tmux-команды/склейка не пакуются; только ядро
генерирует локальные подключения. Существующий выбор KDE-схемы и акцента от обоев
сохраняется при maintenance refresh.

Обновление прикладных ресурсов воспроизводимо на Rust, для пакетов репозитория/стейджинга
(никогда для живого каталога темы):

```bash
cargo run --manifest-path gui/qt-app/src/core/rust_core/Cargo.toml \
  --example refresh_theme_apps -- themes
```

Пример не выполняет загрузок, сохраняет ресурсы KDE/GTK (устаревшие имена GTK CSS/import
мигрируют вместе), обновляет хэши экспорта и заменяет выборы цветов редактора на
переносимые сгенерированные/встроенные. Используйте его на копии стейджинга перед
проверкой изменений.
