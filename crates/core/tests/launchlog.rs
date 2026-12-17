#![cfg(unix)]
use kbok_core::{auth::Account, dirs::Dirs, launch, version};
use std::os::unix::fs::PermissionsExt;

#[tokio::test]
async fn game_output_goes_to_log_file() {
    let root = std::env::temp_dir().join("kbok-launchlog");
    let _ = std::fs::remove_dir_all(&root);
    let dirs = Dirs::new(root.clone());
    std::fs::create_dir_all(dirs.versions().join("t")).unwrap();
    std::fs::write(dirs.version_json("t"), r#"{"id":"t","mainClass":"Main","arguments":{"game":["--username","${auth_player_name}"],"jvm":["-cp","${classpath}"]}}"#).unwrap();
    let fake = root.join("fakejava.sh");
    std::fs::write(&fake, "#!/bin/sh\necho \"started $@\"\necho oops 1>&2\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let r = version::resolve(&dirs, "t").unwrap();
    let o = launch::LaunchOpts { java: fake, game_dir: root.join("inst"), account: Account::offline("Alex"), ram_mb: 1024,
        extra_jvm: vec![], window: None, log_file: Some(root.join("inst/kbok-launch.log")) };
    let mut g = launch::launch(&dirs, &r, &o).await.unwrap();
    g.child.wait().await.unwrap();
    let lines = launch::tail_log(&g.log_path, 10);
    assert!(lines.iter().any(|l| l.starts_with("started -Xmx1024M")), "{lines:?}");
    assert!(lines.iter().any(|l| l == "oops"));
    assert!(lines[0].contains("--username Alex") || lines.iter().any(|l| l.contains("--username Alex")));
}
