use super::*;
use sendmer::{TransferErrorCode, TransferPhase};
use std::ffi::OsString;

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

// Four directories and four regular files exactly meet the existing fixture
// entry/file quotas. Identical basenames in different folders have different
// content; empty regular files must remain distinct from empty directories.
fn prepare_source(path: &Path) {
    let deep = path.join("nested/deep");
    std::fs::create_dir_all(deep.join("empty")).unwrap();
    std::fs::create_dir(path.join("empty")).unwrap();
    std::fs::write(path.join("one.bin"), b"one").unwrap();
    std::fs::write(path.join("two.bin"), b"two").unwrap();
    std::fs::write(deep.join("one.bin"), b"deep").unwrap();
    std::fs::write(path.join("nested/zero.bin"), b"").unwrap();
    for (name, mode) in [
        ("empty", 0o750),
        ("nested/deep/empty", 0o700),
        ("nested/deep", 0o750),
        ("nested", 0o700),
        ("one.bin", 0o640),
        ("nested/deep/one.bin", 0o600),
        ("nested/zero.bin", 0o640),
        ("two.bin", 0o644),
    ] {
        set_portable_metadata(&path.join(name), mode);
    }
}

fn assert_names(path: &Path, expected: &[&str]) {
    let mut actual: Vec<_> = std::fs::read_dir(path)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    let mut expected: Vec<_> = expected.iter().map(|name| OsString::from(*name)).collect();
    actual.sort();
    expected.sort();
    assert_eq!(actual, expected);
}

fn assert_summary(summary: DirectorySummary, empty: bool) {
    assert_eq!(summary.entry_count, if empty { 0 } else { 8 });
    assert_eq!(summary.file_count, if empty { 0 } else { 4 });
    assert_eq!(summary.total_size_bytes, if empty { 0 } else { 10 });
}

fn verify_directory_output(root: &Path) {
    let output = root.join("output");
    assert_names(&output, &["directory"]);
    let directory = output.join("directory");
    assert_names(&directory, &["empty", "nested", "one.bin", "two.bin"]);
    assert_names(&directory.join("empty"), &[]);
    assert_names(&directory.join("nested"), &["deep", "zero.bin"]);
    assert_names(&directory.join("nested/deep"), &["empty", "one.bin"]);
    assert_names(&directory.join("nested/deep/empty"), &[]);
    for (name, content) in [
        ("one.bin", &b"one"[..]),
        ("two.bin", &b"two"[..]),
        ("nested/deep/one.bin", &b"deep"[..]),
        ("nested/zero.bin", &b""[..]),
    ] {
        assert_eq!(std::fs::read(directory.join(name)).unwrap(), content);
    }
    for (name, mode) in [
        ("empty", 0o750),
        ("nested/deep/empty", 0o700),
        ("nested/deep", 0o750),
        ("nested", 0o700),
        ("one.bin", 0o640),
        ("nested/deep/one.bin", 0o600),
        ("nested/zero.bin", 0o640),
        ("two.bin", 0o644),
    ] {
        assert_portable_metadata(&directory.join(name), mode);
    }
    assert_names(&root.join("cache/v1"), &[]);
}

fn verify_empty_directory_output(root: &Path) {
    let output = root.join("output");
    assert_names(&output, &["directory"]);
    assert_names(&output.join("directory"), &[]);
    assert_names(&root.join("cache/v1"), &[]);
}

fn create_conflict(root: &Path, mode: &str) {
    let target = root.join("output/directory");
    if mode == "directory-conflict-file" {
        std::fs::write(target, b"existing file").unwrap();
    } else {
        std::fs::create_dir_all(target.join("nested/deep")).unwrap();
        std::fs::write(target.join("keep.txt"), b"existing").unwrap();
        std::fs::write(target.join("nested/deep/one.bin"), b"existing nested").unwrap();
    }
}

fn verify_directory_conflict_output(root: &Path, mode: &str) {
    let output = root.join("output");
    // No sibling staging directory or extra destination may survive failure.
    assert_names(&output, &["directory"]);
    let target = output.join("directory");
    if mode == "directory-conflict-file" {
        assert_eq!(std::fs::read(target).unwrap(), b"existing file");
    } else {
        assert_names(&target, &["keep.txt", "nested"]);
        assert_names(&target.join("nested"), &["deep"]);
        assert_names(&target.join("nested/deep"), &["one.bin"]);
        assert_eq!(std::fs::read(target.join("keep.txt")).unwrap(), b"existing");
        assert_eq!(
            std::fs::read(target.join("nested/deep/one.bin")).unwrap(),
            b"existing nested"
        );
    }
}

fn is_conflict(mode: &str) -> bool {
    matches!(mode, "directory-conflict" | "directory-conflict-file")
}

pub(super) fn is_mode(mode: &str) -> bool {
    is_conflict(mode) || matches!(mode, "directory-empty" | "directory-success")
}

fn assert_conflict_events(events: &Events) {
    let recorded = events.0.lock().unwrap();
    let terminals: Vec<_> = recorded
        .iter()
        .filter(|event| event.event.is_terminal())
        .collect();
    assert_eq!(terminals.len(), 1);
    assert!(
        recorded
            .iter()
            .all(|event| event.session_id == recorded[0].session_id)
    );
    assert!(matches!(
        &terminals[0].event,
        TransferEventData::Failed { error }
            if error.code == TransferErrorCode::TargetConflict
                && error.phase == TransferPhase::Exporting
                && !error.retryable
    ));
    drop(recorded);
}

pub(super) fn receive_worker(
    owner: &ControlOwner,
    address: SocketAddr,
    pin: &[u8; 32],
    code: &ShortCode,
    root: &Path,
    mode: &str,
) {
    if is_conflict(mode) {
        create_conflict(root, mode);
    }
    let reservation = owner
        .connect(address, pin, code)
        .unwrap()
        .confirm_directory(8, 4, 1024, 8 * 1024 * 1024, |view| {
            assert_summary(view.summary, mode == "directory-empty");
            Decision::Allow
        })
        .unwrap();
    let events = Arc::new(Events::default());
    let received = reservation.receive_directory(receive_options(root), Some(events.clone()));
    if is_conflict(mode) {
        assert!(matches!(received, Err(ControlError::Core)));
        assert_conflict_events(&events);
        verify_directory_conflict_output(root, mode);
    } else {
        let received = received.unwrap();
        assert!(received.result.file_path.ends_with("directory"));
        assert_eq!(received.receipt, Ok(()));
        events.terminal(true);
        if mode == "directory-empty" {
            verify_empty_directory_output(root);
        } else {
            verify_directory_output(root);
        }
    }
    assert_eq!(owner.budget.shares(), 0);
    assert_eq!(owner.budget.usage(), (0, 0));
}

fn scenario_directory() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("directory");
    prepare_source(&path);
    std::fs::create_dir(root.path().join("output")).unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), "directory-success");
    let prepared = authenticate(&published)
        .prepare_directory(path, directory_options(), Some(events.clone()))
        .unwrap();
    let summary: DirectorySummary = prepared.directory_summary();
    assert_summary(summary, false);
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

fn scenario_directory_conflict(mode: &str) {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("directory");
    prepare_source(&path);
    std::fs::create_dir(root.path().join("output")).unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), mode);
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
    verify_directory_conflict_output(root.path(), mode);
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
    scenario_directory_conflict("directory-conflict");
}

#[test]
fn existing_file_target_rejects_directory_without_replacing_contents() {
    scenario_directory_conflict("directory-conflict-file");
}
