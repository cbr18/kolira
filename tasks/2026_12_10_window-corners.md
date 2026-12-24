# Радиусы окон и кнопок в комплектных темах

**Статус:** DONE · 2026-12-15.

## Цель

Свести углы окон к 15 px, а кнопок/полей к 8 px в закруглённых пакетных темах,
чтобы контур GTK-окна совпадал с Better Blur DX и KDE decoration.

## Выполнение

- Значения хранятся в snapshot-файлах тем; runtime-логика Rust их не генерирует.
- Обновлены GTK3/GTK4 `gtk.css`, Wofi CSS, Better Blur DX, Klassy, включённые
  пресеты Klassy и `theme.json` для Asuka Eva 2, Dracula, Everforest, Frutiger
  Aero Light, Glass, Material You и Sakura Dream. Wofi окна используют 15 px,
  поля поиска и строки — 8 px.
- Для Frutiger Aero Light также выставлен радиус 15 в Rounded Corners.
- Paper и Minecraft оставлены без изменений: у них квадратный стиль.
- Kvantum не имеет общего параметра радиуса; формы его controls заданы
  собственными SVG-ресурсами и сохранены per-theme.
- Экспортные хеши пересчитаны штатным `refresh_theme_apps`. Семь обновлённых
  пакетов импортированы локально через `--force`; старые версии сохранены в
  `~/.config/kolira/backups/pre-import-*`. Темы на рабочий стол не применялись.
- В отдельном KWin Wayland с загруженным Better Blur DX просмотрены
  27 снимков Nautilus, KDialog и Wofi на клетчатом фоне для девяти тем.
  У семи закруглённых тем проверены контуры и поля. Квадратный стиль
  Paper и Minecraft оставлен без изменений. Конкретная декорация KDE
  и libadwaita могут рисовать свой радиус. Это визуальная проверка в одном
  масштабе, без утверждения о попиксельном совпадении всех движков.
- У Asuka прямой запуск Wofi из посторонней папки дал ошибку импорта
  kolira.css. Обе команды запуска в theme-menu теперь выбирают каталог
  стилей. На Asuka и Everforest повторно проверено меню без ошибок CSS.
  Тест `wofi_uses_package_apply_and_checks_requirements` и Clippy прошли.
  Рабочий каталог сторонних запусков Wofi Kolira не меняет.

План: [window corners](../plans/2026_12_10_window-corners.md).
