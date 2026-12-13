use kbok_core::{auth::Account, dirs::Dirs, download::Progress, install, java, launch, manifest};
use std::sync::Arc;

#[tokio::main]
async fn main() -> kbok_core::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let dirs = Dirs::default_root();
    let c = kbok_core::http_client();
    match a.get(1).map(String::as_str) {
        Some("list") => {
            for v in manifest::fetch_manifest(&c).await?.versions.iter().filter(|v| v.kind == "release") { println!("{}", v.id); }
        }
        Some("play") if a.len() >= 4 => {
            let pr = Arc::new(Progress::default());
            let r = install::install_version(&c, &dirs, &a[2], pr).await?;
            let need = r.java_major.unwrap_or(8);
            let j = match java::find_java(&dirs, need) { Some(j) => j, None => java::download_java(&c, &dirs, need).await? };
            let o = launch::LaunchOpts { java: j, game_dir: dirs.instances().join(&a[2]), account: Account::offline(&a[3]), ram_mb: 2048, extra_jvm: vec![], window: None };
            let mut g = launch::launch(&dirs, &r, &o).await?;
            while let Some(l) = g.logs.recv().await { println!("{}", l.text); }
        }
        _ => eprintln!("kbok list | kbok play <версия> <ник>"),
    }
    Ok(())
}
