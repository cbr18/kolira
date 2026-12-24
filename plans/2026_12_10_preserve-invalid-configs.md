# Предотвратить потерю содержимого GTK и Alacritty при ошибках чтения и разбора

[Задача](../tasks/2026_12_10_preserve-invalid-configs.md).

1. Обрабатывать NotFound отдельно; читать и проверять все входы до записи. Для Alacritty возвращать ошибку разбора исходного TOML.
2. Сравнить байты обоих файлов до и после ошибки. Проверить обычный первый запуск с отсутствующим файлом и успешное объединение валидных данных.

## Где начать и как проверить

Начать с Rust extras.rs::gtk_apply_palette и profile.rs::split_live_hosts, merge_toml.

Зафиксировать исходные байты gtk.css с не-UTF-8 комментарием и kolira.toml с незакрытым массивом. Вызвать соответственно palette apply --targets=gtk и save. Ошибка должна предшествовать изменениям затронутых host/include; проверить также GTK 3 при ошибке в GTK 4. При успешной записи использовать permission-preserving helper проекта.

Целевой прогон из корня репозитория после добавления регрессионного сценария:

```bash
cargo test --manifest-path gui/qt-app/src/core/rust_core/Cargo.toml --test first_ten
```
