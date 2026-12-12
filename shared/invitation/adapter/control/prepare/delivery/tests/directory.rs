use super::*;

const PORTABLE_MTIME_SECONDS: i64 = 1_700_000_000;
const PORTABLE_MTIME_NANOS: u32 = 123_000_000;

/// 设置 TM1 支持的可移植元数据，避免测试依赖宿主的默认权限。
fn set_portable_metadata(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    #[cfg(windows)]
    {
        let mut permissions = std::fs::metadata(path).unwrap().permissions();
        permissions.set_readonly(mode & 0o200 == 0);
        std::fs::set_permissions(path, permissions).unwrap();
    }
    filetime::set_file_mtime(
        path,
        filetime::FileTime::from_unix_time(PORTABLE_MTIME_SECONDS, PORTABLE_MTIME_NANOS),
    )
    .unwrap();
}

fn assert_portable_metadata(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(path).unwrap().permissions().mode() & 0o7777,
            mode
        );
    }
    #[cfg(windows)]
    {
        assert_eq!(
            std::fs::metadata(path).unwrap().permissions().readonly(),
            mode & 0o200 == 0
        );
    }
    assert_eq!(
        filetime::FileTime::from_last_modification_time(&std::fs::metadata(path).unwrap()),
        filetime::FileTime::from_unix_time(PORTABLE_MTIME_SECONDS, PORTABLE_MTIME_NANOS)
    );
}

fn scenario_directory() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("directory");
    std::fs::create_dir(&path).unwrap();
    let empty = path.join("empty");
    std::fs::create_dir(&empty).unwrap();
    let one = path.join("one.bin");
    std::fs::write(&one, b"one").unwrap();
    std::fs::write(path.join("two.bin"), b"two").unwrap();
    set_portable_metadata(&empty, 0o750);
    set_portable_metadata(&one, 0o640);
    std::fs::create_dir(root.path().join("output")).unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), "directory-success");
    let prepared = authenticate(&published)
        .prepare_directory(path, directory_options(), Some(events.clone()))
        .unwrap();
    let summary: DirectorySummary = prepared.directory_summary();
    assert_eq!(summary.entry_count, 3);
    assert_eq!(summary.file_count, 2);
    assert_eq!(summary.total_size_bytes, 6);
    let reservation = prepared
        .confirm_directory(|view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();
    let result = reservation.deliver();
    receiver.finish();
    assert_eq!(result, Ok(()));
    events.terminal(true);
    assert_eq!(owner.budget.shares(), 0);
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(
            crate::invitation::admission::AdmissionError::Used
        ))
    );
    verify_directory_output(root.path());
    assert_portable_metadata(&root.path().join("output/directory/empty"), 0o750);
    assert_portable_metadata(&root.path().join("output/directory/one.bin"), 0o640);
}

fn scenario_empty_directory() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("directory");
    std::fs::create_dir(&path).unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), "directory-empty");
    let prepared = authenticate(&published)
        .prepare_directory(path, directory_options(), Some(events.clone()))
        .unwrap();
    let summary: DirectorySummary = prepared.directory_summary();
    assert_eq!(summary.entry_count, 0);
    assert_eq!(summary.file_count, 0);
    assert_eq!(summary.total_size_bytes, 0);
    let reservation = prepared
        .confirm_directory(|view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();
    let result = reservation.deliver();
    receiver.finish();
    assert_eq!(result, Ok(()));
    events.terminal(true);
    assert_eq!(owner.budget.shares(), 0);
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(
            crate::invitation::admission::AdmissionError::Used
        ))
    );
    verify_empty_directory_output(root.path());
}

fn scenario_directory_conflict() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("directory");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("one.bin"), b"one").unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), "directory-conflict");
    let prepared = authenticate(&published)
        .prepare_directory(path, directory_options(), Some(events.clone()))
        .unwrap();
    let summary: DirectorySummary = prepared.directory_summary();
    let reservation = prepared
        .confirm_directory(|view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();
    let result = reservation.deliver();
    receiver.finish();
    assert!(result.is_err());
    events.terminal(false);
    assert_eq!(owner.budget.shares(), 0);
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(
            crate::invitation::admission::AdmissionError::Used
        ))
    );
    verify_directory_conflict_output(root.path());
}

#[test]
fn real_independent_directory_handoff_and_signed_receipt() {
    scenario_directory();
}

#[test]
fn real_independent_empty_directory_handoff_and_signed_receipt() {
    scenario_empty_directory();
}

#[test]
fn existing_directory_target_rejects_without_replacing_contents() {
    scenario_directory_conflict();
}
