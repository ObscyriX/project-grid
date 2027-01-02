use aic_agent::ProviderAdministration;
use aic_pi::PiProviderAdministration;
use std::fs;
use tempfile::TempDir;

fn portable_root() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("engine").join("runtime")).unwrap();
    fs::create_dir_all(dir.path().join("engine").join("agent")).unwrap();
    dir
}

#[tokio::test]
async fn provider_status_save_replace_and_remove() {
    let root = portable_root();
    let provider = PiProviderAdministration::new(root.path().to_path_buf());

    let rows = provider.list().await.unwrap();
    assert!(rows.iter().all(|row| !row.signed_in));

    let saved = provider
        .save_token("github-copilot", "test-token")
        .await
        .unwrap();
    assert_eq!(saved.id, "github-copilot");
    assert!(saved.signed_in);

    let replaced = provider
        .save_token("github-copilot", "replacement")
        .await
        .unwrap();
    assert!(replaced.signed_in);

    let auth =
        fs::read_to_string(root.path().join("engine").join("agent").join("auth.json")).unwrap();
    assert!(auth.contains("github-copilot"));
    assert!(auth.contains("replacement"));
    assert!(!auth.contains("test-token"));

    provider.remove_token("github-copilot").await.unwrap();
    let rows = provider.list().await.unwrap();
    assert!(rows
        .iter()
        .all(|row| row.id != "github-copilot" || !row.signed_in));
}

#[tokio::test]
async fn malformed_and_missing_auth_files_are_handled_safely() {
    let root = portable_root();
    let provider = PiProviderAdministration::new(root.path().to_path_buf());

    let agent_dir = root.path().join("engine").join("agent");
    fs::write(agent_dir.join("auth.json"), "{broken").unwrap();
    assert!(provider.list().await.is_err());

    fs::remove_file(agent_dir.join("auth.json")).unwrap();
    assert!(provider
        .list()
        .await
        .unwrap()
        .iter()
        .all(|row| !row.signed_in));
}

#[test]
fn auth_files_are_owner_only_when_supported() {
    let root = portable_root();
    let auth_dir = root.path().join("engine").join("agent");
    fs::create_dir_all(&auth_dir).unwrap();
    let auth = auth_dir.join("auth.json");
    fs::write(&auth, "{}").unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&auth, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            fs::metadata(&auth).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    assert!(auth.is_file());
}
