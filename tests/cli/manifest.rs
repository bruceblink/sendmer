use super::{RunningSend, round_trip_manifest};

#[test]
fn send_recv_manifest_commits_regular_file_root() {
    for payload in [b"single manifest file".as_slice(), b"".as_slice()] {
        let source = tempfile::tempdir().unwrap();
        let output = tempfile::tempdir().unwrap();
        let file = source.path().join("manifest-root.txt");
        std::fs::write(&file, payload).unwrap();
        let modified = filetime::FileTime::from_unix_time(1_700_000_000, 0);
        filetime::set_file_mtime(&file, modified).unwrap();

        let received = round_trip_manifest(&file, source.path(), output.path());

        assert_eq!(received, output.path().join("manifest-root.txt"));
        assert!(received.is_file());
        assert_eq!(std::fs::read(&received).unwrap(), payload);
        assert_eq!(std::fs::read(&file).unwrap(), payload);
        assert_eq!(
            filetime::FileTime::from_last_modification_time(&std::fs::metadata(&received).unwrap()),
            modified
        );
        assert_eq!(std::fs::read_dir(output.path()).unwrap().count(), 1);
    }
}

#[test]
fn send_recv_manifest_preserves_empty_directory_and_metadata() {
    let src_dir = tempfile::tempdir().unwrap();
    let tgt_dir = tempfile::tempdir().unwrap();
    let source_root = src_dir.path().join("manifest-share");
    let empty = source_root.join("empty").join("nested");
    let payload = source_root.join("readme.txt");
    std::fs::create_dir_all(&empty).unwrap();
    std::fs::write(&payload, b"manifest payload").unwrap();
    let source_time = filetime::FileTime::from_unix_time(1_700_000_000, 0);
    filetime::set_file_mtime(&payload, source_time).unwrap();

    let mut send = RunningSend::spawn_with_manifest(&source_root, src_dir.path()).unwrap();
    let ticket = send.read_ticket();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let options = sendmer::ReceiveOptions {
        output_dir: Some(tgt_dir.path().to_path_buf()),
        relay_mode: sendmer::RelayModeOption::Disabled,
        magic_ipv4_addr: None,
        magic_ipv6_addr: None,
        retry_policy: Default::default(),
        receive_cache: None,
    };
    let result = runtime
        .block_on(sendmer::receive_with_events(
            ticket.to_string(),
            options,
            None,
        ))
        .expect("manifest receive should succeed");
    send.cleanup();

    assert_eq!(result.file_path, tgt_dir.path().join("manifest-share"));
    let received_payload = tgt_dir.path().join("manifest-share/readme.txt");
    assert_eq!(
        std::fs::read(&received_payload).unwrap(),
        b"manifest payload"
    );
    assert_eq!(
        filetime::FileTime::from_last_modification_time(
            &std::fs::metadata(received_payload).unwrap()
        )
        .unix_seconds(),
        source_time.unix_seconds()
    );
    assert!(
        tgt_dir.path().join("manifest-share/empty/nested").is_dir(),
        "manifest mode must materialize empty directories"
    );
}

#[test]
fn send_recv_manifest_preserves_empty_root_directory() {
    let src_dir = tempfile::tempdir().unwrap();
    let tgt_dir = tempfile::tempdir().unwrap();
    let source_root = src_dir.path().join("empty-manifest-share");
    std::fs::create_dir_all(&source_root).unwrap();

    let mut send = RunningSend::spawn_with_manifest(&source_root, src_dir.path()).unwrap();
    let ticket = send.read_ticket();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let options = sendmer::ReceiveOptions {
        output_dir: Some(tgt_dir.path().to_path_buf()),
        relay_mode: sendmer::RelayModeOption::Disabled,
        magic_ipv4_addr: None,
        magic_ipv6_addr: None,
        retry_policy: Default::default(),
        receive_cache: None,
    };
    let result = runtime
        .block_on(sendmer::receive_with_events(
            ticket.to_string(),
            options,
            None,
        ))
        .expect("empty root manifest receive should succeed");
    send.cleanup();

    assert_eq!(
        result.file_path,
        tgt_dir.path().join("empty-manifest-share")
    );
    assert!(result.file_path.is_dir());
}

#[cfg(unix)]
#[test]
fn send_recv_manifest_preserves_posix_mode() {
    use std::os::unix::fs::PermissionsExt;

    let src_dir = tempfile::tempdir().unwrap();
    let tgt_dir = tempfile::tempdir().unwrap();
    let source_root = src_dir.path().join("mode-manifest-share");
    let payload = source_root.join("private.txt");
    std::fs::create_dir_all(&source_root).unwrap();
    std::fs::write(&payload, b"mode payload").unwrap();
    std::fs::set_permissions(&payload, std::fs::Permissions::from_mode(0o640)).unwrap();

    let received_root = round_trip_manifest(&source_root, src_dir.path(), tgt_dir.path());
    let received_mode = std::fs::metadata(received_root.join("private.txt"))
        .unwrap()
        .permissions()
        .mode()
        & 0o7777;
    assert_eq!(received_mode, 0o640);
}

#[cfg(windows)]
#[allow(clippy::permissions_set_readonly_false)]
#[test]
fn send_recv_manifest_preserves_windows_read_only_attribute() {
    let src_dir = tempfile::tempdir().unwrap();
    let tgt_dir = tempfile::tempdir().unwrap();
    let source_root = src_dir.path().join("readonly-manifest-share");
    let payload = source_root.join("readonly.txt");
    std::fs::create_dir_all(&source_root).unwrap();
    std::fs::write(&payload, b"readonly payload").unwrap();
    let mut source_permissions = std::fs::metadata(&payload).unwrap().permissions();
    source_permissions.set_readonly(true);
    std::fs::set_permissions(&payload, source_permissions).unwrap();

    let received_root = round_trip_manifest(&source_root, src_dir.path(), tgt_dir.path());
    let received_payload = received_root.join("readonly.txt");
    let received_readonly = std::fs::metadata(&received_payload)
        .unwrap()
        .permissions()
        .readonly();

    // Restore write access so temporary-directory cleanup is deterministic on Windows.
    let mut target_permissions = std::fs::metadata(&received_payload).unwrap().permissions();
    target_permissions.set_readonly(false);
    std::fs::set_permissions(&received_payload, target_permissions).unwrap();
    let mut source_permissions = std::fs::metadata(&payload).unwrap().permissions();
    source_permissions.set_readonly(false);
    std::fs::set_permissions(&payload, source_permissions).unwrap();

    assert!(
        received_readonly,
        "manifest receive must restore the Windows read-only attribute"
    );
}

// Linux preserves arbitrary Unix filename bytes; macOS filesystems reject this fixture with EILSEQ.
#[cfg(target_os = "linux")]
#[test]
fn send_recv_manifest_round_trips_non_utf8_filename() {
    use std::os::unix::ffi::OsStringExt;

    let src_dir = tempfile::tempdir().unwrap();
    let tgt_dir = tempfile::tempdir().unwrap();
    let source_root = src_dir.path().join("raw-name-manifest-share");
    let raw_name = std::ffi::OsString::from_vec(vec![b'c', 0xff, b'.', b't', b'x', b't']);
    let payload = source_root.join(&raw_name);
    std::fs::create_dir_all(&source_root).unwrap();
    std::fs::write(&payload, b"raw name payload").unwrap();

    let received_root = round_trip_manifest(&source_root, src_dir.path(), tgt_dir.path());
    assert_eq!(
        std::fs::read(received_root.join(raw_name)).unwrap(),
        b"raw name payload"
    );
}

#[test]
fn tm1_exact_directory_quota_and_over_limit_rejection() {
    use std::num::NonZeroU64;
    let source = tempfile::tempdir().unwrap();
    let root = source.path().join("quota-share");
    std::fs::create_dir_all(root.join("empty")).unwrap();
    std::fs::write(root.join("a"), b"abc").unwrap();
    std::fs::write(root.join("b"), b"").unwrap();
    let mut sender = RunningSend::spawn_with_manifest(&root, source.path()).unwrap();
    let ticket = sender.read_ticket();
    let rt = tokio::runtime::Runtime::new().unwrap();
    for (files, bytes, accepted) in [(2, 3, true), (1, 3, false), (2, 2, false)] {
        let output = tempfile::tempdir().unwrap();
        let options = sendmer::ReceiveOptions {
            output_dir: Some(output.path().to_path_buf()),
            relay_mode: sendmer::RelayModeOption::Disabled,
            ..Default::default()
        };
        let limits = sendmer::ReceiveLimits {
            max_files: NonZeroU64::new(files),
            max_total_size_bytes: NonZeroU64::new(bytes),
        };
        let result = rt.block_on(sendmer::receive_with_limits(
            ticket.to_string(),
            options,
            limits,
            None,
        ));
        assert_eq!(
            result.is_ok(),
            accepted,
            "unexpected quota result: {result:?}"
        );
        if accepted {
            assert_eq!(
                std::fs::read(output.path().join("quota-share/a")).unwrap(),
                b"abc"
            );
            assert_eq!(
                std::fs::read(output.path().join("quota-share/b")).unwrap(),
                b""
            );
            assert!(output.path().join("quota-share/empty").is_dir());
        } else {
            assert_eq!(std::fs::read_dir(output.path()).unwrap().count(), 0);
        }
    }
    sender.cleanup();
}

#[cfg(feature = "persistent-recovery")]
#[test]
fn tm1_exact_quota_survives_receiver_process_restart() {
    use super::{
        recovery::{read_snapshot, wait_for_live_checkpoint},
        sendmer_bin,
    };
    use std::process::{Command, Stdio};
    const BYTES: usize = 2 * 1024 * 1024 + 13;
    let source = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let path = source.path().join("tm1-restart.bin");
    let data = (0..BYTES).map(|i| (i % 251) as u8).collect::<Vec<_>>();
    std::fs::write(&path, &data).unwrap();
    let mut sender =
        RunningSend::spawn_with_manifest_rate(&path, source.path(), Some(256 * 1024)).unwrap();
    let ticket = sender.read_ticket();
    let entry = cache
        .path()
        .join("v1")
        .join(format!("1-{}", ticket.hash().to_hex()));
    let receiver = || {
        let mut command = Command::new(sendmer_bin());
        command
            .args([
                "receive",
                "--relay",
                "disabled",
                "--magic-ipv4-addr",
                "127.0.0.1:0",
                "--no-progress",
                "--max-files",
                "1",
                "--max-total-size",
            ])
            .arg(BYTES.to_string())
            .arg("--cache-dir")
            .arg(cache.path())
            .arg("--output-dir")
            .arg(output.path())
            .arg(ticket.to_string())
            .env_remove("RUST_LOG");
        command
    };
    let mut interrupted = receiver()
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for_live_checkpoint(&entry, &mut interrupted, 256 * 1024);
    interrupted.kill().unwrap();
    interrupted.wait().unwrap();
    assert!(!output.path().join("tm1-restart.bin").exists());
    assert!(read_snapshot(&entry).can_resume());
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let store = iroh_blobs::store::fs::FsStore::load(&entry).await.unwrap();
        let local = store
            .remote()
            .local(ticket.hash_and_format())
            .await
            .unwrap();
        assert!(!local.is_complete());
        assert!(local.local_bytes() >= 256 * 1024);
        assert_ne!(
            local.missing(),
            iroh_blobs::protocol::GetRequest::all(ticket.hash())
        );
        store.shutdown().await.unwrap();
    });
    let result = receiver().output().unwrap();
    sender.cleanup();
    assert!(
        result.status.success(),
        "resumed TM1 receive failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        std::fs::read(output.path().join("tm1-restart.bin")).unwrap(),
        data
    );
    assert!(!entry.exists());
}
