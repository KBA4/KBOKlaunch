# kboklaunch-content: контент, который лаунчер берёт с GitHub

Это отдельный репозиторий (создай, например, `kboklaunch-content`). Лаунчер скачивает отсюда файлы и обновляется без выпуска новой версии.

| Файл | Что делает |
|------|-----------|
| `telegram.json` | каналы для окна Telegram на главной: меняешь и добавляешь каналы здесь |
| `servers.json` | рекомендуемые серверы: показываются выше пользовательских |
| `panoramas/*.pano.json` | панорамы (одна сцена = один файл) |
| `panorama_map.json` | какая панорама у каких версий |
| `versions.json` | **генерируется**: все версии Minecraft и их панорамы |
| `index.json` | **генерируется**: список файлов с SHA-256 |

## Как это работает
- GitHub Actions (`content.yml`) каждые 6 часов берут список версий Mojang, обновляют `versions.json`, проверяют контент (`tools/validate.py`) и пересобирают `index.json`. Новая версия Minecraft появляется в лаунчере сама, с панорамой от ближайшей подходящей записи `panorama_map.json`.
- Новая панорама: сгенерируй файл по `PROMPT_NEW_PANORAMA.md`, положи в `panoramas/`, добавь правило в `panorama_map.json`, сделай push.
- Лаунчер скачивает `index.json`, сравнивает хеши и тянет только изменившееся. Адреса, по порядку: `raw.githubusercontent.com` → `cdn.jsdelivr.net/gh/<user>/<repo>@main/` (запасной путь, если GitHub недоступен) → кэш на диске.
- Запуск вручную: вкладка Actions → content → Run workflow.

## Проверка локально
    python3 tools/validate.py
    python3 tools/update_versions.py
    python3 tools/build_index.py
