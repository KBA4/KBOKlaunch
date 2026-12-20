use kbok_core::{config::AccountEntry, dirs::Dirs, download::Progress, launch, loaders::Loader, manifest, play};
use std::sync::Arc;

#[tokio::main]
async fn main() -> kbok_core::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let dirs = Dirs::resolve();
    let c = kbok_core::http_client();
    match a.get(1).map(String::as_str) {
        Some("list") => {
            for v in manifest::fetch_manifest(&c).await?.versions.iter().filter(|v| v.kind == "release") { println!("{}", v.id); }
        }
        // kbok play <версия> <ник> [fabric|quilt|forge|neoforge]
        Some("play") if a.len() >= 4 => {
            let loader = a.get(4).map(|s| Loader::from_key(s)).unwrap_or(Loader::Vanilla);
            let req = play::PlayRequest { mc: a[2].clone(), loader, account: AccountEntry::offline(&a[3]), ram_mb: 2048, java_override: None, ms_client_id: String::new(), instance_dir: None, extra_jvm: vec![] };
            let mut st = play::play(&c, &dirs, req, Arc::new(Progress::default())).await?;
            println!("Игра запущена, лог: {}", st.game.log_path.display());
            let mut shown = 0usize;
            loop {
                let lines = launch::tail_log(&st.game.log_path, 200);
                for l in lines.iter().skip(shown.min(lines.len())) { println!("{l}"); }
                shown = lines.len();
                if let Ok(Some(_)) = st.game.child.try_wait() { break; }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        }
        // kbok net-check: какие нужные лаунчеру адреса доступны в этой сети (для РФ и т.п.)
        Some("net-check") => {
            let hosts: Vec<(&str, &str)> = vec![
                ("Modrinth API", "https://api.modrinth.com/v2/"),
                ("Modrinth CDN (загрузка модов)", "https://cdn.modrinth.com/"),
                ("CurseForge API", "https://api.curseforge.com/v1/"),
                ("CurseForge CDN", "https://edge.forgecdn.net/"),
                ("CurseForge CDN 2", "https://mediafilez.forgecdn.net/"),
                ("Зеркало MCIM (Modrinth/CurseForge)", "https://mod.mcimirror.top/"),
                ("Mojang: версии", "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"),
                ("Mojang: ассеты", "https://resources.download.minecraft.net/"),
                ("Mojang: библиотеки", "https://libraries.minecraft.net/"),
                ("Mojang: профили", "https://api.mojang.com/"),
                ("Adoptium (Java)", "https://api.adoptium.net/v3/info/available_releases"),
                ("Fabric meta", "https://meta.fabricmc.net/v2/versions/game"),
                ("Forge maven", "https://maven.minecraftforge.net/"),
                ("NeoForge maven", "https://maven.neoforged.net/"),
                ("GitHub raw (контент лаунчера)", "https://raw.githubusercontent.com/"),
                ("jsDelivr (запасной путь к GitHub)", "https://cdn.jsdelivr.net/"),
                ("GitHub API", "https://api.github.com/"),
                ("Ely.by (скины)", "https://skinsystem.ely.by/"),
                ("Telegram", "https://t.me/"),
            ];
            let client = kbok_core::reqwest::Client::builder().timeout(std::time::Duration::from_secs(8)).user_agent("KBOKlaunch-netcheck").build().unwrap();
            let mut tasks = Vec::new();
            for (name, url) in hosts {
                let c = client.clone();
                tasks.push(tokio::spawn(async move {
                    let t = std::time::Instant::now();
                    let r = match c.get(url).send().await {
                        Ok(r) => format!("OK ({})", r.status().as_u16()),
                        Err(e) if e.is_timeout() => "ТАЙМАУТ (вероятно блокировка)".to_string(),
                        Err(e) if e.is_connect() => "НЕТ СОЕДИНЕНИЯ (блокировка или DNS)".to_string(),
                        Err(e) => format!("ОШИБКА: {}", e.to_string().chars().take(60).collect::<String>()),
                    };
                    (name, url, r, t.elapsed().as_millis())
                }));
            }
            println!("Проверка доступности (8 с на адрес)\n");
            for t in tasks { if let Ok((n, u, r, ms)) = t.await { println!("{:<38} {:<34} {} [{} мс]", n, u.split('/').nth(2).unwrap_or(u), r, ms); } }
            println!("\nПришли этот вывод разработчику: по нему настроим зеркала и прокси.");
        }
        _ => eprintln!("kbok net-check | kbok list | kbok play <версия> <ник> [fabric|quilt|forge|neoforge]"),
    }
    Ok(())
}
