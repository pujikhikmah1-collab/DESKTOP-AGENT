use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const INSTALLED_PREVIEW: &str = "/opt/floworkos/engine/flowork-slint-preview/flowork-slint-preview";

pub fn find_preview() -> Result<PathBuf, String> {
    preview_candidates(
        Path::new(env!("CARGO_MANIFEST_DIR")),
        std::env::var_os("FLOWORK_SLINT_PREVIEW").map(PathBuf::from),
    )
    .into_iter()
    .find(|path| is_executable_file(path))
    .ok_or_else(|| {
        format!(
            "could not find an executable Slint preview; checked {} and the source/build locations",
            INSTALLED_PREVIEW
        )
    })
}

fn preview_candidates(manifest_dir: &Path, override_path: Option<PathBuf>) -> Vec<PathBuf> {
    let source_dir = manifest_dir.join("../flowork-slint-preview");
    override_path
        .into_iter()
        .chain([
            PathBuf::from(INSTALLED_PREVIEW),
            source_dir.join("flowork-slint-preview"),
            source_dir.join("build/flowork-slint-preview"),
            source_dir.join("build/debug/flowork-slint-preview"),
            source_dir.join("build/release/flowork-slint-preview"),
            source_dir.join("target/release/flowork-slint-preview"),
            source_dir.join("target/debug/flowork-slint-preview"),
        ])
        .collect()
}

fn is_executable_file(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub fn exec_preview(args: impl IntoIterator<Item = OsString>) -> Result<(), String> {
    let executable = find_preview()?;
    let error = Command::new(&executable).args(args).exec();
    Err(format!(
        "could not execute {}: {error}",
        executable.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_candidates_include_deployed_and_source_build_binaries() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let candidates = preview_candidates(&manifest_dir, None);
        assert!(candidates.contains(&PathBuf::from(INSTALLED_PREVIEW)));
        assert!(candidates
            .contains(&manifest_dir.join("../flowork-slint-preview/flowork-slint-preview")));
        assert!(candidates.contains(
            &manifest_dir.join("../flowork-slint-preview/target/debug/flowork-slint-preview")
        ));
    }
}
