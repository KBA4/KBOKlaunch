//! KBOKlaunch core: общее ядро для Lite и полной версии.
pub mod auth;
pub mod config;
pub mod dirs;
pub mod download;
pub mod error;
pub mod install;
pub mod java;
pub mod launch;
pub mod loaders;
pub mod msauth;
pub mod play;
pub mod skinserver;
pub mod manifest;
pub mod version;

pub use error::{Error, Result};

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("KBOKlaunch/", env!("CARGO_PKG_VERSION")))
        .pool_max_idle_per_host(32)
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .expect("http client")
}
pub use reqwest;
