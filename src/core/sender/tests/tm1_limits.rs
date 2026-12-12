use super::super::lifecycle::send_handle;
use super::super::validation::{validate_share_limits, validate_tm1_walk_entry};
use crate::core::events::{TransferErrorCode, TransferPhase, classified_transfer_error};
use crate::core::manifest::{MAX_MANIFEST_ENTRIES, MAX_MANIFEST_PATH_DEPTH};
use crate::core::options::{RelayModeOption, SendOptions};
use std::num::NonZeroU64;

#[test]
fn tm1_walk_counts_children_and_includes_root_in_path_depth() {
    assert!(validate_tm1_walk_entry(0, 0).is_ok());
    assert!(validate_tm1_walk_entry(MAX_MANIFEST_ENTRIES, MAX_MANIFEST_PATH_DEPTH - 1).is_ok());
    assert!(validate_tm1_walk_entry(MAX_MANIFEST_ENTRIES + 1, 1).is_err());
    assert!(validate_tm1_walk_entry(MAX_MANIFEST_PATH_DEPTH, MAX_MANIFEST_PATH_DEPTH).is_err());
}

#[tokio::test]
async fn tm1_send_rejects_an_overdeep_empty_tree_in_preflight() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("share");
    let deepest_allowed = (1..MAX_MANIFEST_PATH_DEPTH).fold(root.clone(), |path, _| path.join("d"));
    std::fs::create_dir_all(&deepest_allowed).unwrap();
    validate_share_limits(
        &root,
        &SendOptions {
            manifest_mode: true,
            ..SendOptions::default()
        },
    )
    .expect("the root plus 255 child components is valid");
    std::fs::create_dir(deepest_allowed.join("d")).unwrap();

    for max_files in [None, NonZeroU64::new(1)] {
        let options = SendOptions {
            manifest_mode: true,
            max_files,
            relay_mode: RelayModeOption::Disabled,
            ..SendOptions::default()
        };
        let failure = match send_handle(root.clone(), options).await {
            Ok(_) => panic!("TM1 should reject a tree past the path depth limit"),
            Err(error) => error,
        };
        let details = classified_transfer_error(&failure).unwrap();
        assert_eq!(details.code, TransferErrorCode::InvalidInput);
        assert_eq!(details.phase, TransferPhase::Preparing);
        assert!(!details.retryable);
        assert!(
            failure
                .chain()
                .any(|error| error.to_string().contains("TM1 path depth limit"))
        );
    }
}
