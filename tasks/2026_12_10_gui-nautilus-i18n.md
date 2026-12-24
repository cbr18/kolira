# Добавить локализацию действия перезапуска Nautilus

**Статус** DONE · P2. [План](../plans/2026_12_10_gui-nautilus-i18n.md).

В текущем diff actions.rs добавляет Nautilus, но каталог Core не содержит Restart Nautilus. Падает test_i18n_strings_cover_fields_apps_and_core.

## Реализация и проверка

Покрытие строк Core прошло. QTranslator загрузил собранный русский каталог и вернул перевод названия, причины и предупреждения Nautilus.
