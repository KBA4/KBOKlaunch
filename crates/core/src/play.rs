//! Полный путь «нажали Играть»: ваниль → загрузчик → Java → запуск.
use crate::auth::Account;
use crate::config::{AccountEntry, AccountKind};
use crate::dirs::Dirs;
use crate::download::Progress;
use crate::loaders::{self, Loader};
use crate::{install, java, launch, msauth, Error, Result};
use std::path::PathBuf;
use std::sync::Arc;

pub struct PlayRequest {
    pub mc: String,
    pub loader: Loader,
    pub account: AccountEntry,
    pub ram_mb: u32,
    pub java_override: Option<PathBuf>,
    pub ms_client_id: String,
    /// имя папки сборки в instances/; None — папка по id профиля
    pub instance_dir: Option<String>,
    /// дополнительные аргументы JVM (например, -javaagent для офлайн-скинов)
    pub extra_jvm: Vec<String>,
}

pub struct Started {
    pub game: launch::GameProcess,
    /// аккаунт с обновлёнными токенами (если пришлось обновлять) — его нужно сохранить
    pub account: AccountEntry,
    pub profile_id: String,
}

/// Для аккаунта Microsoft обновляет токен, если он истёк.
pub async fn ensure_account(c: &reqwest::Client, acc: &AccountEntry, fallback_client_id: &str) -> Result<AccountEntry> {
    let mut a = acc.clone();
    if a.kind == AccountKind::Microsoft && msauth::now() >= a.mc_expires {
        let id = if a.ms_client.is_empty() { msauth::effective_client_id(fallback_client_id) } else { a.ms_client.clone() };
        let s = msauth::refresh(c, &id, &a.refresh_token, &a.dev_key, &a.dev_id).await?;
        a.name = s.name; a.uuid = s.uuid; a.mc_token = s.mc_token; a.mc_expires = s.expires_at; a.refresh_token = s.refresh_token;
        a.ms_client = s.client_id; a.dev_key = s.dev_key; a.dev_id = s.dev_id;
    }
    Ok(a)
}

pub async fn play(c: &reqwest::Client, dirs: &Dirs, req: PlayRequest, progress: Arc<Progress>) -> Result<Started> {
    progress.set_stage("Проверка аккаунта");
    let account = ensure_account(c, &req.account, &req.ms_client_id).await?;

    let vanilla = install::install_version(c, dirs, &req.mc, progress.clone()).await?;
    let need = vanilla.java_major.unwrap_or(8);
    progress.set_stage("Поиск Java");
    let d2 = dirs.clone();
    let found = match req.java_override.clone() {
        Some(j) => Some(j),
        None => tokio::task::spawn_blocking(move || java::find_java(&d2, need)).await.ok().flatten(),
    };
    let java = match found {
        Some(j) => j,
        None => { progress.set_stage(&format!("Скачиваю Java {need}")); java::download_java(c, dirs, need).await? }
    };

    let (profile_id, resolved) = if req.loader == Loader::Vanilla {
        (req.mc.clone(), vanilla)
    } else {
        let id = match loaders::find_profile(dirs, &req.mc, req.loader) {
            Some(id) => id,
            None => loaders::install_loader(c, dirs, &req.mc, req.loader, &java, progress.clone()).await?,
        };
        let r = install::install_version(c, dirs, &id, progress.clone()).await?;
        (id, r)
    };

    progress.set_stage("Запуск игры");
    let game_dir = dirs.instances().join(req.instance_dir.as_deref().unwrap_or(&profile_id));
    let acc = Account {
        username: account.name.clone(), uuid: account.uuid.clone(),
        access_token: if account.kind == AccountKind::Microsoft { account.mc_token.clone() } else { "0".into() },
        user_type: if account.kind == AccountKind::Microsoft { "msa".into() } else { "legacy".into() },
    };
    let opts = launch::LaunchOpts {
        java, game_dir: game_dir.clone(), account: acc, ram_mb: req.ram_mb, extra_jvm: req.extra_jvm.clone(), window: None,
        log_file: Some(game_dir.join("kbok-launch.log")),
    };
    let game = launch::launch(dirs, &resolved, &opts).await?;
    if !matches!(game.child.id(), Some(_)) { return Err(Error::Other("Игра не запустилась".into())); }
    Ok(Started { game, account, profile_id })
}
