use kbok_core::download::{download_many, Progress, Task};
use sha1::{Digest, Sha1};
use std::sync::{atomic::Ordering::Relaxed, Arc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn body_for(path: &str) -> Vec<u8> { path.repeat(500).into_bytes() }

async fn serve() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let body = body_for(&path);
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }
    });
    port
}

fn sha(b: &[u8]) -> String { hex::encode(Sha1::digest(b)) }

#[tokio::test]
async fn parallel_download_verifies_and_skips() {
    let port = serve().await;
    let dir = std::env::temp_dir().join("kbok-dl-test");
    let _ = std::fs::remove_dir_all(&dir);
    let mk = |i: usize| {
        let p = format!("/f{i}");
        let b = body_for(&p);
        Task { url: format!("http://127.0.0.1:{port}{p}"), path: dir.join(format!("d{}/f{i}", i % 7)), sha1: Some(sha(&b)), size: b.len() as u64 }
    };
    let tasks: Vec<Task> = (0..300).map(mk).collect();
    let c = kbok_core::http_client();
    let pr = Arc::new(Progress::default());
    download_many(&c, tasks.clone(), pr.clone(), 32).await.unwrap();
    assert_eq!(pr.files_done.load(Relaxed), 300);
    assert_eq!(pr.bytes_done.load(Relaxed), pr.bytes_total.load(Relaxed));
    assert_eq!(std::fs::read(&tasks[5].path).unwrap(), body_for("/f5"));

    // Повторный запуск: всё уже на месте, ничего не качается, прогресс всё равно полный.
    let pr2 = Arc::new(Progress::default());
    download_many(&c, tasks, pr2.clone(), 32).await.unwrap();
    assert_eq!(pr2.files_done.load(Relaxed), 300);
}

#[tokio::test]
async fn bad_hash_fails() {
    let port = serve().await;
    let dir = std::env::temp_dir().join("kbok-dl-test2");
    let _ = std::fs::remove_dir_all(&dir);
    let t = Task { url: format!("http://127.0.0.1:{port}/x"), path: dir.join("x"), sha1: Some("00".repeat(20)), size: 0 };
    let r = download_many(&kbok_core::http_client(), vec![t.clone()], Arc::new(Progress::default()), 4).await;
    assert!(r.is_err());
    assert!(!t.path.exists());
}
