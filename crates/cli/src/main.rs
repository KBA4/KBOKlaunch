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
        _ => eprintln!("kbok list | kbok play <версия> <ник> [fabric|quilt|forge|neoforge]"),
    }
    Ok(())
}
