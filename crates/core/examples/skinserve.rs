// Отладочный запуск сервера скинов: cargo run -p kbok-core --example skinserve
use kbok_core::skinserver::{self, KnownPlayer, SkinState};
#[tokio::main]
async fn main() {
    let st = SkinState::new(reqwest::Client::new(), false, false);
    st.set_players(vec![KnownPlayer { name: "Steve".into(), ..Default::default() }]);
    let port = skinserver::start(st).await.unwrap();
    println!("{port}");
    tokio::time::sleep(std::time::Duration::from_secs(12)).await;
}
