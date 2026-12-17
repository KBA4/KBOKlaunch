use crate::auth::Account;
use crate::dirs::Dirs;
use crate::version::{cp_sep, Resolved};
use crate::Result;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Stdio;
use tokio::process::{Child, Command};

#[derive(Clone)]
pub struct LaunchOpts {
    pub java: PathBuf,
    pub game_dir: PathBuf,
    pub account: Account,
    pub ram_mb: u32,
    pub extra_jvm: Vec<String>,
    pub window: Option<(u32, u32)>,
    /// куда писать вывод игры; лаунчер можно закрыть, игра продолжит работу
    pub log_file: Option<PathBuf>,
}

pub struct GameProcess {
    pub child: Child,
    pub log_path: PathBuf,
}

/// Последние `n` строк лога (читаем только хвост файла).
pub fn tail_log(path: &std::path::Path, n: usize) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return vec![] };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(16 * 1024);
    let _ = f.seek(SeekFrom::Start(start));
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    if start > 0 && !lines.is_empty() { lines.remove(0); }
    let k = lines.len().saturating_sub(n);
    lines.split_off(k)
}

/// Версии до 1.6 (alpha/beta/<=1.5.2): аргументы вида "<ник> <сессия> --gameDir ..." без --username.
pub fn is_legacy(r: &Resolved) -> bool {
    r.jvm_args.is_empty()
        && r.legacy_args.as_deref().map(|a| a.contains("${auth_session}") && !a.contains("--username")).unwrap_or(false)
}

#[derive(serde::Deserialize, Default)]
struct IndexFlags {
    #[serde(default, rename = "virtual")] virt: bool,
    #[serde(default)] map_to_resources: bool,
    #[serde(default)] objects: HashMap<String, IndexObj>,
}
#[derive(serde::Deserialize)]
struct IndexObj { hash: String }

fn read_index(dirs: &Dirs, id: &str) -> IndexFlags {
    std::fs::read(dirs.assets().join("indexes").join(format!("{id}.json"))).ok()
        .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Старые версии ждут ассеты с «настоящими» именами файлов:
/// `virtual` — в assets/virtual/<id>, `map_to_resources` — в <gameDir>/resources.
pub fn prepare_assets(dirs: &Dirs, r: &Resolved, game_dir: &std::path::Path) -> Result<()> {
    let Some(ai) = &r.asset_index else { return Ok(()) };
    let idx = read_index(dirs, &ai.id);
    let target = if idx.virt { dirs.assets().join("virtual").join(&ai.id) }
        else if idx.map_to_resources { game_dir.join("resources") } else { return Ok(()) };
    for (name, o) in &idx.objects {
        let dest = target.join(name);
        if dest.exists() { continue; }
        let src = dirs.assets().join("objects").join(&o.hash[..2]).join(&o.hash);
        if let Some(p) = dest.parent() { std::fs::create_dir_all(p)?; }
        let _ = std::fs::copy(src, dest);
    }
    Ok(())
}

fn subst(s: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = s.to_string();
    for (k, v) in vars { out = out.replace(&format!("${{{k}}}"), v); }
    out
}

pub fn classpath(dirs: &Dirs, r: &Resolved) -> String {
    let mut seen = HashSet::new();
    let mut parts: Vec<String> = Vec::new();
    for lib in r.libraries.iter().filter(|l| l.allowed()) {
        if lib.artifact().is_some() && seen.insert(lib.key()) {
            parts.push(dirs.libraries().join(lib.artifact().unwrap().path.unwrap()).to_string_lossy().into_owned());
        }
    }
    parts.push(dirs.version_jar(&r.jar_id).to_string_lossy().into_owned());
    parts.join(cp_sep())
}

pub fn build_args(dirs: &Dirs, r: &Resolved, o: &LaunchOpts) -> Vec<String> {
    let mut vars: HashMap<&str, String> = HashMap::new();
    let s = |p: PathBuf| p.to_string_lossy().into_owned();
    vars.insert("auth_player_name", o.account.username.clone());
    vars.insert("auth_uuid", o.account.uuid.clone());
    vars.insert("auth_access_token", o.account.access_token.clone());
    vars.insert("auth_session", format!("token:{}:{}", o.account.access_token, o.account.uuid));
    vars.insert("user_type", o.account.user_type.clone());
    vars.insert("user_properties", "{}".into());
    vars.insert("clientid", String::new());
    vars.insert("auth_xuid", String::new());
    vars.insert("version_name", r.id.clone());
    vars.insert("version_type", r.kind.clone());
    vars.insert("game_directory", s(o.game_dir.clone()));
    vars.insert("assets_root", s(dirs.assets()));
    let virt = r.asset_index.as_ref().map(|a| read_index(dirs, &a.id).virt).unwrap_or(false);
    vars.insert("game_assets", s(if virt { dirs.assets().join("virtual").join(r.asset_index.as_ref().map(|a| a.id.as_str()).unwrap_or("legacy")) } else { dirs.assets() }));
    vars.insert("assets_index_name", r.asset_index.as_ref().map(|a| a.id.clone()).unwrap_or_default());
    vars.insert("natives_directory", s(dirs.natives(&r.id)));
    vars.insert("library_directory", s(dirs.libraries()));
    vars.insert("classpath_separator", cp_sep().into());
    vars.insert("launcher_name", "KBOKlaunch".into());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").into());
    vars.insert("classpath", classpath(dirs, r));
    let (w, h) = o.window.unwrap_or((854, 480));
    vars.insert("resolution_width", w.to_string());
    vars.insert("resolution_height", h.to_string());

    let mut args = vec![format!("-Xmx{}M", o.ram_mb), format!("-Xms{}M", (o.ram_mb / 4).max(256))];
    args.extend(o.extra_jvm.iter().cloned());

    let jvm: Vec<String> = if r.jvm_args.is_empty() {
        vec!["-Djava.library.path=${natives_directory}".into(), "-cp".into(), "${classpath}".into()]
    } else {
        r.jvm_args.iter().flat_map(|a| a.values()).collect()
    };
    args.extend(jvm.iter().map(|a| subst(a, &vars)));
    args.push(r.main_class.clone());

    let game: Vec<String> = match &r.legacy_args {
        Some(l) if r.game_args.is_empty() => l.split_whitespace().map(String::from).collect(),
        _ => r.game_args.iter().flat_map(|a| a.values()).collect(),
    };
    args.extend(game.iter().map(|a| subst(a, &vars)));
    args
}

pub async fn launch(dirs: &Dirs, r: &Resolved, o: &LaunchOpts) -> Result<GameProcess> {
    let mut o = o.clone();
    let legacy = is_legacy(r);
    let home = o.game_dir.clone();
    if legacy {
        // Старые версии кладут данные в <APPDATA|user.home>/.minecraft: подменяем «дом»,
        // чтобы каждая версия жила в своей папке instances/<версия>/.minecraft
        o.game_dir = home.join(".minecraft");
        o.extra_jvm.push(format!("-Duser.home={}", home.display()));
        o.extra_jvm.push(format!("-Dminecraft.applet.TargetDirectory={}", o.game_dir.display()));
    }
    tokio::fs::create_dir_all(&o.game_dir).await?;
    {
        let (d, rr, g) = (dirs.clone(), r.clone(), o.game_dir.clone());
        tokio::task::spawn_blocking(move || prepare_assets(&d, &rr, &g))
            .await.map_err(|e| crate::Error::Other(e.to_string()))??;
    }
    let log_path = o.log_file.clone().unwrap_or_else(|| home.join("kbok-launch.log"));
    if let Some(p) = log_path.parent() { tokio::fs::create_dir_all(p).await?; }
    let log = std::fs::File::create(&log_path)?;
    let mut cmd = Command::new(&o.java);
    if legacy { cmd.env("APPDATA", &home); }
    cmd.args(build_args(dirs, r, &o))
        .current_dir(&o.game_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .kill_on_drop(false);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // без чёрного окна консоли
    let child = cmd.spawn()?;
    Ok(GameProcess { child, log_path })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::version::resolve;

    #[test]
    fn modern_and_inherited_args() {
        let root = std::env::temp_dir().join("kbok-test-launch");
        let dirs = Dirs::new(root.clone());
        let base = r#"{"id":"1.21.4","mainClass":"net.minecraft.client.main.Main","type":"release",
          "assetIndex":{"id":"19","url":"http://x"},"javaVersion":{"majorVersion":21},
          "downloads":{"client":{"sha1":"aa","size":1,"url":"http://c"}},
          "libraries":[{"name":"a:b:1","downloads":{"artifact":{"path":"a/b/1/b-1.jar","url":"http://l","size":1}}}],
          "arguments":{"game":["--username","${auth_player_name}",{"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}],
          "jvm":["-Djava.library.path=${natives_directory}","-cp","${classpath}"]}}"#;
        let child = r#"{"id":"fabric-1.21.4","inheritsFrom":"1.21.4","mainClass":"net.fabricmc.loader.impl.launch.knot.KnotClient",
          "libraries":[{"name":"net.fabricmc:fabric-loader:0.16.9","url":"https://maven.fabricmc.net/"}]}"#;
        for (id, j) in [("1.21.4", base), ("fabric-1.21.4", child)] {
            std::fs::create_dir_all(dirs.versions().join(id)).unwrap();
            std::fs::write(dirs.version_json(id), j).unwrap();
        }
        let r = resolve(&dirs, "fabric-1.21.4").unwrap();
        assert_eq!(r.jar_id, "1.21.4");
        let o = LaunchOpts { java: "java".into(), game_dir: root.join("g"), account: Account::offline("Steve"), ram_mb: 2048, extra_jvm: vec![], window: None, log_file: None };
        let a = build_args(&dirs, &r, &o);
        assert!(a.contains(&"net.fabricmc.loader.impl.launch.knot.KnotClient".to_string()));
        assert!(a.contains(&"Steve".to_string()));
        assert!(!a.contains(&"--demo".to_string()));
        assert!(a.iter().any(|x| x.contains("fabric-loader-0.16.9.jar") && x.contains("b-1.jar")));
        assert_eq!(a[0], "-Xmx2048M");
    }
}
