# KBOKlaunch

Лаунчер Minecraft на Rust. Две версии: **Lite** (готова) и полная (в разработке).

## Состав
- `crates/core` — общее ядро: манифест Mojang (релизы, снапшоты, beta, alpha), параллельная загрузка с SHA-1,
  библиотеки/ассеты/нативы, профили Fabric/Quilt, автопоиск Java (с кэшем), скачивание JRE, запуск,
  удаление версий, поддержка старых версий (до 1.5.2) и офлайн-UUID.
- `crates/lite` — Lite-версия (egui) в стиле Minecraft Bedrock.
- `crates/cli` — консольный запуск для отладки: `kbok list`, `kbok play 1.21.4 Ник`.

## Где что лежит
- Лаунчер — один exe, установка не нужна.
- Данные: `%APPDATA%\.kboklaunch` (Windows) или `~/.kboklaunch`.
  `versions/`, `libraries/`, `assets/` — общие для всех версий; `instances/<версия>/` — миры и настройки конкретной версии.
- Портативный режим: создай папку `KBOKdata` рядом с exe, и всё будет храниться в ней.

## Java
Лаунчер ищет Java на ПК (Program Files, JAVA_HOME, PATH, папки официального лаунчера, Prism, Modrinth) и кэширует
результат в `java_cache.json`. Скачивает Temurin JRE только если подходящей нет. Выбрать Java вручную можно в настройках.

## Сборка
    cargo test -p kbok-core
    cargo run --release -p kbok-lite
Релиз exe собирается в GitHub Actions: тег `v0.2.0` создаёт релиз с `KBOKlaunch-Lite.exe`.
Ярлык: `KBOKlaunch-Lite.exe --play 1.21.4` запускает игру без окна лаунчера.

## Лицензии ресурсов
- Шрифт Monocraft (SIL OFL 1.1) — `crates/lite/assets/Monocraft-OFL.txt`.
- Иконки и текстура Стива взяты из github.com/Mojang/bedrock-samples и подпадают под Minecraft EULA.
  Для личного использования это нормально; при публичном распространении сверься с Minecraft Usage Guidelines.
