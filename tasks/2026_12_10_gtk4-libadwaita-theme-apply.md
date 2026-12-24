# GTK 4/libadwaita следует палитре темы

**Статус:** DONE · 2026-12-15.
**План:** [GTK 4/libadwaita при применении темы](../plans/2026_12_10_gtk4-libadwaita-theme-apply.md).

## Результат

- GTK 4/libadwaita CSS формируется из палитры текущего theme package в общем
  `Plan`; preview, pre-apply backup, rollback и история смены видят те же файлы.
- Пакет без палитры удаляет только Kolira import и сгенерированный
  `gtk-4.0/kolira.css`, возвращая libadwaita к системным цветам.
- При изменении GTK4 конфигурации запущенный Nautilus появляется в действиях
  после применения. Перезапуск не запускается сам: он закрывает окна и может
  прервать файловые операции.
- Описание поведения добавлено в `docs/THEMES.md`, `docs/PALETTE.md` и
  Unreleased changelog.

Проверены сборка, Rust-тесты выбора компонента, применения, восстановления и XDG. [Визуальная проверка Nautilus](2026_12_10_bundled-gtk-theme-refresh.md) выполнена для девяти тем.
