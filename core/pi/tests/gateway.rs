use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use aic_agent::{GatewaySpec, ProviderAdministration};
use aic_pi::PiProviderAdministration;
use tempfile::TempDir;

fn stand_in_server(body: &str, status: &str) -> (String, thread::JoinHandle<()>) {
    stand_in_server_requests(body, status, 1)
}

fn stand_in_server_requests(
    body: &str,
    status: &str,
    requests: usize,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let status = status.to_string();
    let body = body.to_string();
    let handle = thread::spawn(move || {
        for _ in 0..requests {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let read = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..read]);
            assert!(request.starts_with("GET /models HTTP/"));
            assert!(request
                .to_ascii_lowercase()
                .contains("authorization: bearer test-token"));
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (address, handle)
}

fn portable_root() -> TempDir {
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join("engine").join("runtime")).unwrap();
    std::fs::create_dir_all(dir.path().join("engine").join("agent")).unwrap();
    dir
}

#[tokio::test]
async fn gateway_create_refresh_edit_and_remove() {
    let root = portable_root();
    let provider = PiProviderAdministration::new(root.path().to_path_buf());
    let (address, server) = stand_in_server_requests(
        r#"{"data":[{"id":"model-a"},{"id":"model-b"},{"id":"model-a"}]}"#,
        "200 OK",
        3,
    );

    let created = provider
        .create_gateway(GatewaySpec {
            name: "Local gateway".into(),
            address,
            token: "test-token".into(),
        })
        .await
        .unwrap();
    assert_eq!(created.kind, "gateway");
    assert_eq!(created.model_count, Some(2));

    let refreshed = provider.refresh_gateway(&created.id).await.unwrap();
    assert_eq!(refreshed.model_count, Some(2));

    let updated = provider
        .update_gateway(
            &created.id,
            GatewaySpec {
                name: "Updated gateway".into(),
                address: created.address.clone().unwrap(),
                token: "test-token".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.name, "Updated gateway");
    server.join().unwrap();

    provider.remove_gateway(&created.id).await.unwrap();
    assert!(provider
        .list()
        .await
        .unwrap()
        .iter()
        .all(|row| row.id != created.id));
}

#[tokio::test]
async fn gateway_rejects_empty_malformed_and_oversized_lists() {
    let root = portable_root();
    let provider = PiProviderAdministration::new(root.path().to_path_buf());

    for body in [r#"{"data":[]}"#, r#"{"models":[{"id":"wrong-shape"}]}"#] {
        let (address, server) = stand_in_server(body, "200 OK");
        assert!(provider
            .create_gateway(GatewaySpec {
                name: "Bad gateway".into(),
                address,
                token: "test-token".into(),
            })
            .await
            .is_err());
        server.join().unwrap();
    }

    let ids = (0..10_001)
        .map(|n| format!(r#"{{"id":"m{n}"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let body = format!(r#"{{"data":[{ids}]}}"#);
    let (address, server) = stand_in_server(body.as_str(), "200 OK");
    assert!(provider
        .create_gateway(GatewaySpec {
            name: "Oversized gateway".into(),
            address,
            token: "test-token".into(),
        })
        .await
        .is_err());
    server.join().unwrap();
}
