# KBOKlaunch

Исходники лаунчера Minecraft: общее ядро Rust, Lite (egui), CLI и начальная полная версия Tauri 2 + Svelte 5.

## Сборка через GitHub Actions

В `.github/workflows/build-full.yml` настроены тесты ядра/Lite и сборка Windows-артефактов на GitHub-hosted runners. Локально устанавливать Rust и Node.js не требуется для CI-сборки.

1. Создайте GitHub-репозиторий и загрузите **содержимое** этой папки.
2. На GitHub откройте **Actions → build-full → Run workflow** либо отправьте push в `main`.
3. Установщики и исполняемые файлы появятся в артефакте `KBOKlaunch-windows`.
4. Для публикации релиза создайте тег вида `v0.5.1` и отправьте его в GitHub — workflow приложит собранные файлы к Release.

## Локальная разработка (необязательно)

Нужны Rust stable 1.85+, Node.js 20+ и npm:

```powershell
cargo test -p kbok-core -p kbok-lite
cd apps/full
npm install
npm run tauri dev
```

## Текущий статус

Lite и общее ядро исходников включены. Полное Tauri-приложение — ранний каркас: сетевой fallback/proxy, запуск игры из полной версии, Telegram-лента и настоящая 3D-панорама пока не реализованы; CSS-сцена — заглушка.

Контент и промт панорамы также вынесены отдельным архивом `kboklaunch-content.zip` в папке экспорта.

## Перед публичной публикацией

Добавьте корневую лицензию проекта. Отдельно проверьте Minecraft Usage Guidelines для иллюстраций Mojang/Bedrock перед публичным распространением. Ключи и `.env` не включены; секреты CI храните в GitHub Actions Secrets.
