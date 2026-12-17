use base64::{engine::general_purpose::STANDARD, Engine};
use kbok_core::skinserver::{self, KnownPlayer, SkinState};
use serde_json::Value;

fn tiny_png(tag: u8) -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    v.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', tag, 0, 0, 0, 0, 0, 0, 0]);
    v
}

#[tokio::test]
async fn serves_profiles_and_textures_like_yggdrasil() {
    let dir = std::env::temp_dir().join("kbok-skinsrv");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (skin, cape) = (dir.join("s.png"), dir.join("c.png"));
    std::fs::write(&skin, tiny_png(1)).unwrap();
    std::fs::write(&cape, tiny_png(2)).unwrap();

    let st = SkinState::new(reqwest::Client::new(), false, false);
    st.set_players(vec![
        KnownPlayer { name: "Steve".into(), skin: Some(skin), slim: true, cape: Some(cape) },
        KnownPlayer { name: "OnlyName".into(), ..Default::default() },
    ]);
    let port = skinserver::start(st.clone()).await.unwrap();
    assert_eq!(skinserver::start(st.clone()).await.unwrap(), port);
    let c = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{port}");

    // метаданные для authlib-injector
    let meta: Value = c.get(&base).send().await.unwrap().json().await.unwrap();
    assert_eq!(meta["meta"]["serverName"], "KBOKlaunch");
    assert!(meta["skinDomains"].as_array().unwrap().iter().any(|d| d == "127.0.0.1"));

    // профиль по офлайн-UUID (с дефисами и без)
    let uuid = kbok_core::auth::offline_uuid("Steve");
    let r = c.get(format!("{base}/sessionserver/session/minecraft/profile/{uuid}?unsigned=true")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let p: Value = r.json().await.unwrap();
    assert_eq!(p["name"], "Steve");
    assert_eq!(p["id"], skinserver::undashed(&uuid));
    let prop = p["properties"][0]["value"].as_str().unwrap();
    let tex: Value = serde_json::from_slice(&STANDARD.decode(prop).unwrap()).unwrap();
    assert_eq!(tex["profileName"], "Steve");
    assert_eq!(tex["textures"]["SKIN"]["metadata"]["model"], "slim");
    let skin_url = tex["textures"]["SKIN"]["url"].as_str().unwrap();
    let cape_url = tex["textures"]["CAPE"]["url"].as_str().unwrap();
    assert_eq!(c.get(skin_url).send().await.unwrap().bytes().await.unwrap().to_vec(), tiny_png(1));
    assert_eq!(c.get(cape_url).send().await.unwrap().bytes().await.unwrap().to_vec(), tiny_png(2));

    // игрок без файлов и без интернета-источников: 204, игра покажет стандартный скин
    let r = c.get(format!("{base}/sessionserver/session/minecraft/profile/{}", skinserver::undashed(&kbok_core::auth::offline_uuid("OnlyName")))).send().await.unwrap();
    assert_eq!(r.status(), 204);
    // неизвестный UUID
    assert_eq!(c.get(format!("{base}/sessionserver/session/minecraft/profile/00000000000000000000000000000000")).send().await.unwrap().status(), 204);

    // поиск профилей по никам
    let list: Value = c.post(format!("{base}/api/profiles/minecraft")).json(&serde_json::json!(["Steve", "Nobody"])).send().await.unwrap().json().await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["name"], "Steve");

    // замеченные в игре ники добавляются на лету
    assert!(st.learn_name("Newcomer"));
    assert!(!st.learn_name("Newcomer"));
}
