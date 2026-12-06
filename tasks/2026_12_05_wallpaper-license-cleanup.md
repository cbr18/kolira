# Очистка комплекта обоев по лицензиям

**Статус** — DONE (2026-12-06), закрыто по решению пользователя. Инвентаризация
по манифестам и файлам в `themes/` выполнена; публичный экспорт установленных
Asuka / EVA-02 и Everforest подтвердил отсутствие обоих дефолтных файлов в ZIP.

## Файлы в репозитории

| Тема и файл | Что известно | Что сделать |
|---|---|---|
| `asuka-eva2/wallpaper/asuka-eva2-wall.png` | В манифесте `redistributable: false`. В документации указано, что распространение не разрешено. Публичный экспорт исключает файл, но он лежит в дереве репозитория. [Wallhaven](https://wallhaven.cc/w/lyg3ol) | Заменить комплектный дефолт на изображение с подтверждённой лицензией. Проверить репозиторий и установочный комплект, а затем отдельно решить судьбу старых публичных версий. |
| `everforest/wallpaper/les_derevia_mrachnyj_125841_2560x1440.jpg` | Файл побайтово совпадает с загрузкой WallpapersCraft. На странице указана CC0 и есть ссылка на профиль coombesy. [Карточка обоев](https://wallpaperscraft.ru/wallpaper/les_derevia_mrachnyj_125841) | Дефолт оставлен по решению владельца. Манифест пока хранит прежнюю отметку `redistributable: false`. |

## Записи, которые скачиваются с исходных сайтов

У этих записей есть ссылка на источник и контрольная сумма, но право на
распространение файла не подтверждено. Публичный экспорт сохраняет URL.
Проверить автора и лицензию, прежде чем включать скачанные файлы в архив или
переносить их в комплект.

| Тема | Запись | Источник |
|---|---|---|
| Everforest | Forest Steps (`everforest-forest-steps`) | [cool-wallpapers](https://github.com/atraxsrc/cool-wallpapers/blob/main/everforest/forest-stairs-2560x1440.jpg) |
| Sakura Dream | Pastel Waves (`sakura-dream-pastel-waves`) | [Material Sakura](https://github.com/jalexsan/wallpapers/blob/master/Material_Sakura/04.Material_Sakura.jpg) |

Twilight Gaze и Cherry Blossom Umbrella убраны из комплектных коллекций,
локальных пакетов и библиотеки. Чистый импорт Glass и Sakura Dream проверен,
оба дефолта сохранились.
[Правила Backiee](https://backiee.com/faq)

## Локальные файлы без подтверждённой лицензии

Следующие файлы входят в личные локальные пакеты. Для включения в комплект
репозитория нужно подтвердить источник и право распространять копию.
Forest Steps и Pastel Waves по-прежнему представлены ссылками.

| Тема | Файлы |
|---|---|
| `Paper` | `Ink and Gold Koi.jpg`, `Princess Kaguya.jpg` |
| `asuka-eva2` | `Asuka in Crimson.webp`, `Asuka on the Stairwell.webp`, `Evangelion in Red.webp` |
| `dracula` | `Dracula Graveyard.png`, `Dracula Violet Valley.png`, `Mystical Purple Forest.jpg`, `Purple City.jpg` |
| `frutiger-aero-light` | `Aero Glass Horizon.png`, `Glass Windows Logo.jpg` |
| `glass` | `Monochrome Manga City.png`, `Snow and Umbrella.png` |
| `material-you` | `Blue Violet Cityscape.jpg`, `video/Sleep Among Blossoms.mp4` |
| `minecraft-overworld-dark` | `Minecraft Night Adventure.png`, `Torchlit Forest Valley.png` |
| `sakura-dream` | `Pastel Pink Portrait.jpg`, `Sakura and Mount Fuji.jpg`, `video/Field of Cherry Blossom.mp4` |

## Подтверждения, которые стоит приложить к релизу

- Для `sakura-dream-wall-1.png` манифест ссылается на подтверждение
  сопровождающего от 24 ноября 2026 года. Приложить исходное подтверждение
  правообладателя или ссылку на его условия. [Wallhaven](https://wallhaven.cc/w/o3x3qm)
- Для `minecraft-overworld-night.png` заявлена MIT, поле источника пусто.
  Зафиксировать происхождение файла и автора. [Манифест темы](../themes/minecraft-overworld-dark/theme.json)
- Личные файлы в `~/.local/share/wallpapers/` не входят в этот выпуск.
  Перед добавлением любого из них в комплект проверить разрешение отдельно.

Задача закрывается после обновления манифестов, атрибуции, контрольных сумм
и проверки содержимого публичных ZIP и файлов, которые раздаёт установщик.
Проверка публичного экспорта установленных Asuka / EVA-02 и Everforest
подтвердила отсутствие обоих дефолтных файлов в ZIP.
