use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Dirs {
    pub root: PathBuf,
}

impl Dirs {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
    /// Портативный режим: если рядом с exe лежит папка `KBOKdata`, всё хранится в ней.
    /// Иначе: %APPDATA%\.kboklaunch (Windows) или ~/.kboklaunch.
    pub fn resolve() -> Self {
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("KBOKdata"))) {
            if dir.is_dir() { return Self::new(dir); }
        }
        Self::default_root()
    }
    pub fn is_portable(&self) -> bool {
        self.root.file_name().map(|n| n == "KBOKdata").unwrap_or(false)
    }
    pub fn default_root() -> Self {
        let base = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(base.join(".kboklaunch"))
    }
    pub fn versions(&self) -> PathBuf { self.root.join("versions") }
    pub fn version_json(&self, id: &str) -> PathBuf { self.versions().join(id).join(format!("{id}.json")) }
    pub fn version_jar(&self, id: &str) -> PathBuf { self.versions().join(id).join(format!("{id}.jar")) }
    pub fn libraries(&self) -> PathBuf { self.root.join("libraries") }
    pub fn assets(&self) -> PathBuf { self.root.join("assets") }
    pub fn natives(&self, id: &str) -> PathBuf { self.root.join("natives").join(id) }
    pub fn runtime(&self) -> PathBuf { self.root.join("runtime") }
    pub fn capes(&self) -> PathBuf { self.root.join("capes") }
    pub fn skins(&self) -> PathBuf { self.root.join("skins") }
    pub fn instances(&self) -> PathBuf { self.root.join("instances") }
}
