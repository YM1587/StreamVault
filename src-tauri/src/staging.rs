//! Partial downloads live in `<destination>/.streamvault-staging/<job id>`.
//! Failed and interrupted jobs keep theirs so a retry can resume; everything else
//! is removed. Only directories named after a job are ever touched.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const ROOT: &str = ".streamvault-staging";

pub fn directory(destination: &Path, id: Uuid) -> PathBuf {
    destination.join(ROOT).join(id.to_string())
}

fn is_real_directory(metadata: &std::fs::Metadata) -> bool {
    metadata.is_dir() && !metadata.file_type().is_symlink()
}

pub async fn create(destination: &Path, id: Uuid) -> std::io::Result<PathBuf> {
    let path = directory(destination, id);
    for directory in [destination.join(ROOT), path.clone()] {
        match tokio::fs::create_dir(&directory).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        if !is_real_directory(&tokio::fs::symlink_metadata(&directory).await?) {
            return Err(std::io::Error::other(
                "Staging path is not a safe directory",
            ));
        }
    }
    Ok(path)
}

/// Removes one job's partial files, then the staging root if nothing else uses it.
pub async fn remove(destination: &Path, id: Uuid) {
    let root = destination.join(ROOT);
    if !matches!(tokio::fs::symlink_metadata(&root).await, Ok(ref m) if is_real_directory(m)) {
        return;
    }
    remove_directory(&directory(destination, id)).await;
    let _ = tokio::fs::remove_dir(&root).await; // Fails harmlessly unless empty.
}

async fn remove_directory(path: &Path) {
    // Windows can hold a stopped process's files open for a moment.
    for delay in [50, 200, 500] {
        match tokio::fs::symlink_metadata(path).await {
            Ok(ref metadata) if is_real_directory(metadata) => {}
            _ => return,
        }
        if tokio::fs::remove_dir_all(path).await.is_ok() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
    }
    tracing::warn!("Could not remove partial download files");
}

/// Splits `<job id>` or the `<job id>-<attempt>` form used up to version 0.2.0.
fn parse_name(name: &str) -> Option<(Uuid, Option<i64>)> {
    let id = Uuid::parse_str(name.get(..36)?).ok()?;
    match &name[36..] {
        "" => Some((id, None)),
        rest => {
            let attempt = rest.strip_prefix('-')?;
            if !attempt.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            Some((id, Some(attempt.parse().ok()?)))
        }
    }
}

/// Startup cleanup: drops partial files whose job is finished, canceled or gone.
/// `resumable` maps the jobs that may still use their files to their attempt.
pub async fn sweep(destinations: &HashSet<PathBuf>, resumable: &HashMap<Uuid, i64>) {
    for destination in destinations {
        let root = destination.join(ROOT);
        if !matches!(tokio::fs::symlink_metadata(&root).await, Ok(ref m) if is_real_directory(m)) {
            continue;
        }
        let Ok(mut entries) = tokio::fs::read_dir(&root).await else {
            continue;
        };
        let mut found = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            if let Some(parsed) = entry.file_name().to_str().and_then(parse_name) {
                found.push((entry.path(), parsed));
            }
        }
        for (path, (id, attempt)) in found {
            let current = resumable.get(&id);
            if current.is_some() && attempt.is_none() {
                continue;
            }
            // Carry the latest partial files from an older version forward.
            let target = directory(destination, id);
            if current.is_some()
                && current == attempt.as_ref()
                && tokio::fs::symlink_metadata(&target).await.is_err()
                && tokio::fs::rename(&path, &target).await.is_ok()
            {
                continue;
            }
            remove_directory(&path).await;
        }
        let _ = tokio::fs::remove_dir(&root).await; // Fails harmlessly unless empty.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sweep_keeps_only_resumable_partial_files() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join(ROOT);
        let (kept, upgraded, gone) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let names = [
            kept.to_string(),
            format!("{upgraded}-1"),
            format!("{upgraded}-2"),
            gone.to_string(),
            format!("{gone}-1"),
            format!("{gone}-notes"),
            "my files".into(),
        ];
        for name in &names {
            std::fs::create_dir_all(root.join(name)).unwrap();
            std::fs::write(root.join(name).join("media.mp4.part"), name).unwrap();
        }
        std::fs::write(folder.path().join("finished.mp4"), "keep").unwrap();
        sweep(
            &HashSet::from([folder.path().to_path_buf()]),
            &HashMap::from([(kept, 1), (upgraded, 2)]),
        )
        .await;
        let mut left: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let mut expected = vec![
            kept.to_string(),
            upgraded.to_string(),
            format!("{gone}-notes"),
            "my files".to_string(),
        ];
        expected.sort();
        assert_eq!(left, expected);
        let carried = root.join(upgraded.to_string()).join("media.mp4.part");
        assert_eq!(
            std::fs::read_to_string(carried).unwrap(),
            format!("{upgraded}-2")
        );
        assert!(folder.path().join("finished.mp4").exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cleanup_does_not_follow_links() {
        let folder = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("precious.txt"), "keep").unwrap();
        let id = Uuid::new_v4();
        std::fs::create_dir(folder.path().join(ROOT)).unwrap();
        std::os::unix::fs::symlink(outside.path(), directory(folder.path(), id)).unwrap();
        assert!(create(folder.path(), id).await.is_err());
        remove(folder.path(), id).await;
        sweep(
            &HashSet::from([folder.path().to_path_buf()]),
            &HashMap::new(),
        )
        .await;
        assert!(outside.path().join("precious.txt").exists());
    }
}
