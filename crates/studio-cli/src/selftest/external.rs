//! Only section 1 host tools can be absent on a clean GitHub Actions runner.
use super::Row;
use std::io::{self, ErrorKind};
use std::path::Path;

pub(super) fn ci_mode(actions: Option<&str>, profile: Option<&str>, full: bool) -> bool {
    !full && actions == Some("true") && profile == Some("github-hosted")
}

pub(super) fn check(name: &str, path: &Path, optional: bool, ci: bool) -> Row {
    if path.as_os_str().is_empty() {
        return Row::fail(name, "Пустой путь к компоненту");
    }
    let file = path.metadata().map(|meta| meta.is_file());
    classify(name, path, optional, ci, file)
}

fn classify(name: &str, path: &Path, optional: bool, ci: bool, file: io::Result<bool>) -> Row {
    let detail = path.display().to_string();
    match file {
        Ok(true) => Row::ok(name, detail),
        Ok(false) => Row::fail(name, format!("Ожидался файл: {detail}")),
        Err(err) if err.kind() == ErrorKind::NotFound && optional => Row::skip(name, detail),
        Err(err) if err.kind() == ErrorKind::NotFound && ci => {
            Row::skip(name, format!("CI: внешний компонент отсутствует: {detail}"))
        }
        Err(err) => Row::fail(name, format!("{detail}: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_github_profile_allows_missing_tools() {
        let profile = Some("github-hosted");
        assert!(ci_mode(Some("true"), profile, false));
        assert!(!ci_mode(None, profile, false));
        assert!(!ci_mode(Some("false"), profile, false));
        assert!(!ci_mode(Some("true"), None, false));
        assert!(!ci_mode(Some("true"), Some("other"), false));
        assert!(!ci_mode(Some("true"), profile, true));
    }

    #[test]
    fn host_files_are_checked_even_in_ci() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let missing = dir.join("Cargo.toml.absent-selftest");
        for ci in [false, true] {
            let present = check("tool", &dir.join("Cargo.toml"), false, ci);
            assert!(present.ok && !present.skipped);
            let absent = check("tool", &missing, false, ci);
            assert_eq!(absent.ok, ci);
            assert_eq!(absent.skipped, ci);
            assert!(check("optional", &missing, true, ci).skipped);
            for invalid in [dir, Path::new("")] {
                let row = check("tool", invalid, false, ci);
                assert!(!row.ok && !row.skipped);
            }
        }
    }

    #[test]
    fn access_errors_are_never_skipped() {
        for optional in [false, true] {
            let row = classify(
                "tool",
                Path::new("tool"),
                optional,
                true,
                Err(ErrorKind::PermissionDenied.into()),
            );
            assert!(!row.ok && !row.skipped);
        }
    }
}
