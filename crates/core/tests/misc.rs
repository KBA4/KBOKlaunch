use kbok_core::{dirs::Dirs, install, java};

fn tmp(name: &str) -> Dirs {
    let d = std::env::temp_dir().join(format!("kbok-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    Dirs::new(d)
}

#[test]
fn java_autodetect_uses_release_file_and_cache() {
    let dirs = tmp("java");
    let home = dirs.runtime().join("java-21");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    std::fs::write(home.join("bin").join(if cfg!(windows) { "java.exe" } else { "java" }), b"x").unwrap();
    std::fs::write(home.join("release"), "JAVA_VERSION=\"21.0.2\"\n").unwrap();
    let list = java::detect(&dirs, true);
    assert!(list.iter().any(|j| j.major == 21));
    assert!(dirs.root.join("java_cache.json").exists());
    assert!(java::find_java(&dirs, 21).is_some());
    assert!(java::find_java(&dirs, 17).is_some()); // новее подходит
    assert!(java::find_java(&dirs, 99).is_none());
}

#[test]
fn installed_and_delete() {
    let dirs = tmp("inst");
    for id in ["1.20.1", "broken"] {
        std::fs::create_dir_all(dirs.versions().join(id)).unwrap();
        std::fs::write(dirs.version_json(id), format!(r#"{{"id":"{id}"}}"#)).unwrap();
    }
    std::fs::write(dirs.version_jar("1.20.1"), b"jar").unwrap();
    std::fs::create_dir_all(dirs.instances().join("1.20.1/saves")).unwrap();
    let set = install::installed_versions(&dirs);
    assert!(set.contains("1.20.1") && !set.contains("broken"));
    install::delete_version(&dirs, "1.20.1", false).unwrap();
    assert!(!install::installed_versions(&dirs).contains("1.20.1"));
    assert!(dirs.instances().join("1.20.1/saves").exists()); // миры сохранены
    install::delete_version(&dirs, "1.20.1", true).unwrap();
    assert!(!dirs.instances().join("1.20.1").exists());
    assert!(install::delete_version(&dirs, "../x", true).is_err());
}
