//! Read-only local directory separation for checked invitation recovery.
//!
//! Resolve existing aliases and preserve absent suffixes without creating a
//! directory. This does not claim protection against a hostile local process
//! that can race path replacement after validation.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
pub struct RecoveryPaths {
    output: PathBuf,
    cache: PathBuf,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "invalid recovery directory layout",
    )
}

fn prospective_directory(path: &Path) -> io::Result<PathBuf> {
    // Parent traversal through an absent component or symlink has ambiguous
    // semantics. Reject it rather than lexically normalizing it.
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err(invalid());
    }
    let mut ancestor = path;
    let mut suffix = Vec::new();
    let existing = loop {
        match fs::symlink_metadata(ancestor) {
            Ok(_) => {
                let canonical = ancestor.canonicalize()?;
                if !fs::metadata(&canonical)?.is_dir() {
                    return Err(invalid());
                }
                break canonical;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let name = ancestor.file_name().ok_or_else(invalid)?;
                // Windows treats these suffixes as aliases in ordinary
                // Win32 paths. Refuse them before the directory exists.
                #[cfg(windows)]
                if name.to_string_lossy().ends_with(['.', ' ']) {
                    return Err(invalid());
                }
                suffix.push(name);
                ancestor = ancestor.parent().ok_or_else(invalid)?;
            }
            Err(error) => return Err(error),
        }
    };
    let mut resolved = existing;
    for component in suffix.into_iter().rev() {
        resolved.push(component);
    }
    Ok(resolved)
}

#[cfg(any(windows, target_os = "macos"))]
fn contains(parent: &Path, child: &Path) -> bool {
    // Conservatively fold case as the existing TM1 export target policy
    // does. Compare components, not string prefixes (cache vs cache-old).
    let parent = parent.to_string_lossy().to_lowercase();
    let child = child.to_string_lossy().to_lowercase();
    Path::new(&child).starts_with(Path::new(&parent))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn contains(parent: &Path, child: &Path) -> bool {
    child.starts_with(parent)
}

impl RecoveryPaths {
    pub fn resolve(output: &Path, cache: &Path) -> io::Result<Self> {
        let output = prospective_directory(output)?;
        let cache = prospective_directory(cache)?;
        if contains(&cache, &output) || contains(&output, &cache) {
            return Err(invalid());
        }
        Ok(Self { output, cache })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // std-only fixtures can run independently with the actual MSRV compiler.
    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            for index in 0..100 {
                let path = std::env::temp_dir().join(format!(
                    "sendmer-recovery-paths-{}-{stamp}-{index}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => panic!("cannot create path fixture: {error}"),
                }
            }
            panic!("cannot allocate path fixture")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_directories_are_disjoint_without_creating_them() {
        let root = TestDir::new();
        let cache = root.0.join("cache");
        let output = root.0.join("cache-other/output");
        assert!(RecoveryPaths::resolve(&output, &cache).is_ok());
        assert!(!cache.exists());
        assert!(!output.exists());
        for (output, cache) in [
            (cache.clone(), cache.clone()),
            (cache.join("v1/entry/output"), cache.clone()),
            (root.0.join("output"), root.0.join("output/cache")),
            (root.0.join("missing/../cache"), cache.clone()),
            (PathBuf::from("relative"), cache.clone()),
        ] {
            assert!(RecoveryPaths::resolve(&output, &cache).is_err());
        }
        assert!(!cache.exists());
        assert!(!root.0.join("output").exists());
    }

    #[test]
    fn existing_file_is_not_a_directory() {
        let root = TestDir::new();
        let file = root.0.join("file");
        fs::write(&file, b"sentinel").unwrap();
        assert!(RecoveryPaths::resolve(&file, &root.0.join("cache")).is_err());
        assert!(RecoveryPaths::resolve(&file.join("child"), &root.0.join("cache")).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"sentinel");
    }

    #[cfg(unix)]
    #[test]
    fn existing_symlink_ancestor_cannot_hide_overlap_or_a_changed_target() {
        let root = TestDir::new();
        let cache = root.0.join("cache");
        let other = root.0.join("other");
        let alias = root.0.join("alias");
        fs::create_dir(&cache).unwrap();
        fs::create_dir(&other).unwrap();
        std::os::unix::fs::symlink(&cache, &alias).unwrap();
        assert!(RecoveryPaths::resolve(&alias.join("v1/output"), &cache).is_err());
        fs::remove_file(&alias).unwrap();
        std::os::unix::fs::symlink(&other, &alias).unwrap();
        let first = RecoveryPaths::resolve(&alias.join("output"), &cache).unwrap();
        fs::remove_file(&alias).unwrap();
        std::os::unix::fs::symlink(&root.0, &alias).unwrap();
        let next = RecoveryPaths::resolve(&alias.join("output"), &cache).unwrap();
        assert_ne!(first, next);
        assert!(!other.join("output").exists());
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn missing_case_variants_are_conservatively_rejected() {
        let root = TestDir::new();
        assert!(
            RecoveryPaths::resolve(&root.0.join("Cache/output"), &root.0.join("cache"),).is_err()
        );
    }
}
