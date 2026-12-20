# Готовый промт: новая панорама для KBOKlaunch

Скопируй всё ниже в новый чат с Claude, заполни блок «ЗАДАНИЕ» и отправь. Промт самодостаточный: Claude ничего не помнит о прошлых разговорах.

---
Ты делаешь панораму для лаунчера Minecraft KBOKlaunch. Панорама — один JSON-файл `panoramas/<id>.pano.json`, по которому лаунчер сам строит 3D-сцену из блоков (текстуры Bare Bones). Никакого кода писать не нужно, только JSON.

## ЗАДАНИЕ (заполняет пользователь)
- Для какого обновления/версии: <например, «Trails & Tales, 1.20»>
- Что на панораме: <свободное описание: место, постройки, настроение>
- Время суток и погода: <например, «закат, лёгкий туман»>
- Особые детали: <светлячки, снег, лава, ...>
- id файла (латиница, строчные, _): <например, trails_tales>

## Формат (format = 1)
Обязательные поля: `format` (1), `id` (= имени файла), `title` (по-русски), `time`, `sky`, `terrain`, `camera`, `player_spot`.
- `time`: `start` (0..1, 0 = рассвет, 0.25 = полдень, 0.5 = закат, 0.75 = полночь), `day_length_s` (секунд на сутки, 0 = время стоит).
- `sky`: `day` и `night` — по два цвета `#rrggbb` (верх, горизонт), `stars` (true/false), `clouds` (0..1).
- `terrain`: `seed` (число), `size` (24..64), `height` {`base`, `noise`, `scale`}, `water_level`, `layers` (список {`block`, `depth`}, последний слой без depth), необязательно `liquid` ("water" или "lava").
- `features` — список объектов трёх типов:
  1. `{"type":"prefab","kind":"<заготовка>","at":[x,y,z],"rotation":0|90|180|270}` или `"count":N,"area":"random"` вместо `at`;
  2. `{"type":"blocks","at":[x,y,z],"blocks":[[dx,dy,dz,"block"],...]}` — своя маленькая постройка (до 200 блоков);
- `ambient`: `particles` (список {`kind`: fireflies|ash|snow|dust|rain|spores, `density` 0..1, `night_only`}), `wind` (0..1), `fog` {`color`,`near`,`far`}.
- `camera`: `position`, `target`, `fov` (40..70), `orbit` {`degrees`, `period_s`}.
- `player_spot`: куда ставить игрока; `pet_spots`: до 5 мест для питомцев рядом с ним.
- Координаты: x вправо, y вверх, z к камере; центр сцены [0,0,0], y земли = высота рельефа.

## Допустимые блоки
grass_block dirt stone cobblestone sand sandstone gravel snow ice packed_ice water lava bedrock netherrack soul_sand soul_soil basalt blackstone crimson_nylium warped_nylium oak_log oak_planks oak_leaves birch_log birch_leaves spruce_log spruce_leaves spruce_planks cherry_log cherry_leaves deepslate tuff calcite amethyst_block dripstone_block moss_block glow_lichen glowstone obsidian crafting_table bookshelf hay_block torch lantern

## Допустимые заготовки (prefab)
tree_oak tree_birch tree_spruce tree_cherry village_house village_well village_farm windmill lamp_post fence_line nether_fortress nether_portal lava_fall cave_entrance stalactites crystal_cluster ancient_city_ruin ship_wreck desert_temple igloo cabin bridge pillar_ruin

## Пример (деревня)
```json
{
  "format": 1, "id": "village", "title": "Деревня", "description": "Мирная деревня на холмах, вечереет",
  "time": {"start": 0.35, "day_length_s": 240},
  "sky": {"day": ["#78b8f0", "#e9f4fc"], "night": ["#0b1030", "#1a2250"], "stars": true, "clouds": 0.4},
  "terrain": {"seed": 7, "size": 48, "height": {"base": 4, "noise": 3, "scale": 0.08}, "water_level": 3,
              "layers": [{"block": "grass_block", "depth": 1}, {"block": "dirt", "depth": 3}, {"block": "stone"}]},
  "features": [
    {"type": "prefab", "kind": "tree_oak", "count": 14, "area": "random"},
    {"type": "prefab", "kind": "village_house", "at": [8, 0, -6], "rotation": 90}
  ],
  "ambient": {"particles": [{"kind": "fireflies", "density": 0.3, "night_only": true}], "wind": 0.6, "fog": {"color": "#cfe4f5", "near": 22, "far": 64}},
  "camera": {"position": [0, 6, 16], "target": [0, 3, 0], "fov": 50, "orbit": {"degrees": 20, "period_s": 90}},
  "player_spot": [0, 3, 2],
  "pet_spots": [[-3, 3, 1], [3, 3, 1], [-5, 3, -2]]
}
```

## Что выдать
1. Один JSON-файл целиком (в блоке кода) с именем `panoramas/<id>.pano.json`.
2. Строку для `panorama_map.json`: `{"min":"<версия, с которой действует>","panorama":"<id>"}` и куда её вставить (правила идут по возрастанию min).
3. Коротко (2–3 предложения), что получилось на сцене.
Использовать только допустимые блоки и заготовки. Если для задуманного нет подходящей заготовки, собери это из `blocks` или предложи название новой заготовки отдельным списком, но не выдумывай её в JSON.
---

## Как добавить результат
1. Положи файл в `panoramas/`, строку добавь в `panorama_map.json`.
2. `git push`: Actions сами проверят файл, пересоберут `index.json`, и лаунчер подхватит панораму без обновления.
