//! What `ai-memory upgrade` adds under a skills profile
//! (`custom/upgrade-complete` in `FORK.md`), so one command leaves nothing to
//! do by hand:
//!
//! - before the swap, a backup of the data and of the executable, without
//!   which nothing is replaced;
//! - after it, the profile's skills and the Grok rule, only where a managed
//!   copy is already installed;
//! - once the upgrade succeeded, only the newest [`KEEP_BACKUPS`] of the
//!   backups it made itself;
//! - `--check`, which reports the versions and changes nothing.

use std::fs;
use std::path::{Path, PathBuf};

use ai_memory_core::routing_skills_ownercode::{SkillFamily, SkillsProfile, profile_marker_in};
use anyhow::{Context, Result, bail};

use crate::cli::{InstallSkillsAgent, InstallSkillsArgs, InstallSkillsScope};
use crate::commands::path_util::{
    agent_config_home, claude_config_dir, home_dir, strip_windows_verbatim_prefix,
};
use crate::commands::{backup, install_mcp, install_skills};
use crate::config::Config;
use crate::http_client::{ServerEndpoint, post_to_file};

/// How many of its own backups `upgrade` keeps.
const KEEP_BACKUPS: usize = 3;
/// Written last into a finished backup. Pruning only ever looks at
/// directories that hold it, so a backup made by hand is never deleted.
const BACKUP_MARKER: &str = ".ai-memory-upgrade-backup";
const DATA_ARCHIVE: &str = "data.tar.gz";

/// `<data dir>-backups`, next to the data dir: outside what `backup`
/// archives and what `reset` wipes.
fn backups_root(data_dir: &Path) -> Result<PathBuf> {
    let name = data_dir
        .file_name()
        .with_context(|| format!("{} has no directory name", data_dir.display()))?;
    let mut name = name.to_os_string();
    name.push("-backups");
    Ok(data_dir.with_file_name(name))
}

fn display(path: &Path) -> String {
    strip_windows_verbatim_prefix(&path.to_string_lossy()).into_owned()
}

/// Back up the data and the executable before `upgrade` replaces it. With a
/// remote server only the executable is copied: this upgrade does not touch
/// that server's data.
///
/// # Errors
/// The server does not answer or a copy cannot be written. The caller must
/// then leave the install as it is.
pub(super) async fn backup_before_swap(
    config: &Config,
    exe: &Path,
    installed: &str,
    local_server: bool,
) -> Result<()> {
    let root = backups_root(&config.data_dir)?;
    let stamp = jiff::Timestamp::now().strftime("%Y-%m-%d-%H%M%S");
    let name = format!("{stamp}-upgrade-from-{installed}");
    println!("→ backing up to {}", display(&root.join(&name)));
    let archive = async |dest: &Path| -> Result<()> {
        if !local_server {
            println!("    (the server is remote: only the executable is copied)");
            return Ok(());
        }
        let endpoint = ServerEndpoint::from_config_resolving_auth(config).await;
        let size = post_to_file(&endpoint, "/admin/backup", dest).await?;
        println!("  ✓ data ({})", backup::human_bytes(size));
        Ok(())
    };
    write_backup(&root, &name, exe, archive).await.context(
        "the backup before the upgrade failed, so nothing was replaced; start the server \
         (`ai-memory service start`) and try again, or pass --no-backup",
    )
}

/// Write one backup into `root/name`: the data through `archive`, the
/// executable, then the marker. An unfinished one is removed.
async fn write_backup(
    root: &Path,
    name: &str,
    exe: &Path,
    archive: impl AsyncFnOnce(&Path) -> Result<()>,
) -> Result<()> {
    fs::create_dir_all(root).with_context(|| format!("creating {}", root.display()))?;
    let dir = root.join(name);
    // Not `create_dir_all`: an existing directory is not this backup's.
    fs::create_dir(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let written = async {
        archive(&dir.join(DATA_ARCHIVE)).await?;
        let exe_name = exe.file_name().context("the executable has no file name")?;
        fs::copy(exe, dir.join(exe_name)).with_context(|| format!("copying {}", exe.display()))?;
        fs::write(dir.join(BACKUP_MARKER), "").context("marking the backup as finished")
    }
    .await;
    if written.is_err()
        && let Err(error) = fs::remove_dir_all(&dir)
    {
        tracing::warn!(path = %dir.display(), %error, "removing an unfinished upgrade backup");
    }
    written
}

/// Delete the backups `upgrade` made beyond the newest [`KEEP_BACKUPS`]. The
/// upgrade is already done, so a failure is only reported.
pub(super) fn prune_backups(config: &Config) {
    let pruned = backups_root(&config.data_dir).and_then(|root| prune_in(&root, KEEP_BACKUPS));
    match pruned {
        Ok(removed) => {
            for path in removed {
                println!("→ removed the old upgrade backup {}", display(&path));
            }
        }
        Err(error) => eprintln!("ai-memory: note: old upgrade backups were kept: {error:#}"),
    }
}

fn prune_in(root: &Path, keep: usize) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("reading {}", root.display())),
    };
    let mut own = Vec::new();
    for entry in entries {
        let entry = entry.with_context(|| format!("reading {}", root.display()))?;
        // `file_type` does not follow links, so a linked directory is skipped.
        if entry.file_type()?.is_dir() && entry.path().join(BACKUP_MARKER).is_file() {
            own.push(entry.path());
        }
    }
    // The names start with a UTC timestamp.
    own.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    let old = own.split_off(own.len().min(keep));
    for path in &old {
        fs::remove_dir_all(path).with_context(|| format!("removing {}", path.display()))?;
    }
    Ok(old)
}

/// Bring the profile's skills and the Grok rule to this binary's version.
/// Runs in the replacement process, like the hook refresh, and like it
/// reports a failure without failing the upgrade.
pub(super) fn refresh_profile_files(config: &Config) {
    let Some(profile) = config.skills_profile else {
        return;
    };
    let home = home_dir();
    let env = |name: &str| config.runtime_env.var_os(name);
    let under_home = |dir: &str| home.as_deref().map(|home| home.join(dir));
    let roots = [
        (
            claude_config_dir(env("CLAUDE_CONFIG_DIR")).or_else(|| under_home(".claude")),
            SkillFamily::Claude,
        ),
        (
            agent_config_home(env("CODEX_HOME")).or_else(|| under_home(".codex")),
            SkillFamily::Codex,
        ),
        (under_home(".agents"), SkillFamily::Codex),
    ];
    for (root, family) in roots {
        let Some(root) = root.map(|root| root.join("skills")) else {
            continue;
        };
        if !holds_profile_skills(&root, profile, family) {
            continue;
        }
        println!("→ refreshing the skills in {}", display(&root));
        if let Err(error) = install_skills::run(config, skills_args(root, family)) {
            println!("    (skipped — {error:#})");
        }
    }
    match install_mcp::grok_home_in(env("GROK_HOME")) {
        Ok(grok_home) => install_skills::refresh_grok_rule(config, &grok_home),
        Err(error) => tracing::debug!(error = %format!("{error:#}"), "no Grok home"),
    }
}

/// Whether `root` holds a copy of `family` that `profile` installed. An
/// upgrade updates what the operator installed and adds no new root.
fn holds_profile_skills(root: &Path, profile: SkillsProfile, family: SkillFamily) -> bool {
    profile.skills(family).iter().any(|skill| {
        fs::read_to_string(root.join(skill.relative_path))
            .is_ok_and(|content| profile_marker_in(&content) == Some(profile.name()))
    })
}

fn skills_args(root: PathBuf, family: SkillFamily) -> InstallSkillsArgs {
    InstallSkillsArgs {
        scope: InstallSkillsScope::Global,
        agent: match family {
            SkillFamily::Claude => InstallSkillsAgent::ClaudeCode,
            SkillFamily::Codex => InstallSkillsAgent::Agents,
        },
        target_dir: Some(root),
        print: false,
        force: false,
    }
}

/// What `upgrade --check` prints: the installed release, the fork's published
/// one, and the newest upstream one against the version this build is based
/// on. A failed upstream lookup is one line, not an error: it does not say
/// anything about this install.
pub(super) fn check_report(
    release: Option<&str>,
    base: &str,
    published: &str,
    up_to_date: bool,
    upstream: Result<String>,
) -> String {
    let installed = release.unwrap_or("unreleased build");
    let fork = if up_to_date {
        "up to date".to_owned()
    } else {
        "run `ai-memory upgrade` to install it".to_owned()
    };
    let upstream = match upstream {
        Ok(tag) => {
            let state = match (version_triple(&tag), version_triple(base)) {
                (Some(tag), Some(base)) if tag > base => "newer than the base; not merged yet",
                (Some(_), Some(_)) => "already in the base",
                _ => "cannot be compared with the base",
            };
            format!("{tag} ({state})")
        }
        Err(error) => format!("unknown ({error:#})"),
    };
    format!(
        "installed: {installed} (base {base})\npublished: {published} ({fork})\nupstream:  {upstream}"
    )
}

/// `v3.8.3` or `3.8.3` as numbers; `None` for anything else, a pre-release
/// included.
fn version_triple(version: &str) -> Option<[u64; 3]> {
    let version = version.trim();
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.');
    let triple = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(triple)
}

/// `--check` compares against the fork's own release address.
///
/// # Errors
/// No skills profile is set.
pub(super) fn ensure_check_supported(config: &Config) -> Result<()> {
    if config.skills_profile.is_none() {
        bail!("upgrade --check needs a skills_profile in config.toml");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn exe_in(dir: &Path) -> PathBuf {
        let exe = dir.join("ai-memory.exe");
        fs::write(&exe, "old binary").unwrap();
        exe
    }

    fn names(root: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn backups_sit_next_to_the_data_dir() {
        assert_eq!(
            backups_root(Path::new("/home/me/.local/ai-memory")).unwrap(),
            Path::new("/home/me/.local/ai-memory-backups")
        );
        assert!(backups_root(Path::new("/")).is_err());
    }

    #[tokio::test]
    async fn a_finished_backup_holds_the_data_the_executable_and_the_marker() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("ai-memory-backups");
        let exe = exe_in(tmp.path());
        write_backup(
            &root,
            "2026-01-01-000000-upgrade-from-x",
            &exe,
            async |dest| fs::write(dest, "data").map_err(Into::into),
        )
        .await
        .unwrap();
        assert_eq!(
            names(&root.join("2026-01-01-000000-upgrade-from-x")),
            [BACKUP_MARKER, "ai-memory.exe", DATA_ARCHIVE]
        );
    }

    /// The caller replaces nothing after an error, and the leftovers must not
    /// count as a backup later.
    #[tokio::test]
    async fn a_failed_backup_is_an_error_and_leaves_nothing() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("ai-memory-backups");
        let exe = exe_in(tmp.path());
        let failed = write_backup(&root, "b", &exe, async |dest| {
            fs::write(dest, "half")?;
            bail!("connection lost")
        })
        .await;
        assert!(failed.unwrap_err().to_string().contains("connection lost"));
        assert!(names(&root).is_empty());
    }

    /// A directory that already exists belongs to someone else: it is refused
    /// and survives the failure.
    #[tokio::test]
    async fn an_existing_directory_is_refused_and_kept() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("ai-memory-backups");
        let exe = exe_in(tmp.path());
        fs::create_dir_all(root.join("b")).unwrap();
        fs::write(root.join("b").join("mine"), "").unwrap();
        assert!(
            write_backup(&root, "b", &exe, async |_| Ok(()))
                .await
                .is_err()
        );
        assert_eq!(names(&root.join("b")), ["mine"]);
    }

    #[test]
    fn pruning_keeps_the_newest_and_every_backup_it_did_not_make() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        assert!(prune_in(&root.join("missing"), 3).unwrap().is_empty());
        for day in 1..=5 {
            let dir = root.join(format!("2026-01-0{day}-000000-upgrade-from-x"));
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join(BACKUP_MARKER), "").unwrap();
            fs::write(dir.join(DATA_ARCHIVE), "data").unwrap();
        }
        // Made by hand, older than all of them, one named like an own backup.
        for by_hand in ["2025-01-01-pre-x", "2025-01-02-000000-upgrade-from-x"] {
            fs::create_dir(root.join(by_hand)).unwrap();
            fs::write(root.join(by_hand).join(DATA_ARCHIVE), "data").unwrap();
        }
        fs::write(root.join("notes.md"), "").unwrap();

        let removed = prune_in(root, 3).unwrap();
        assert_eq!(removed.len(), 2);
        assert_eq!(
            names(root),
            [
                "2025-01-01-pre-x",
                "2025-01-02-000000-upgrade-from-x",
                "2026-01-03-000000-upgrade-from-x",
                "2026-01-04-000000-upgrade-from-x",
                "2026-01-05-000000-upgrade-from-x",
                "notes.md",
            ]
        );
        assert!(prune_in(root, 3).unwrap().is_empty());
    }

    /// Only a root where this profile already put a skill is refreshed: not an
    /// empty one, nor one with the upstream copies.
    #[test]
    fn only_a_root_with_this_profiles_skills_is_refreshed() {
        let profile = SkillsProfile::Ownercode;
        for family in [SkillFamily::Claude, SkillFamily::Codex] {
            let tmp = TempDir::new().unwrap();
            assert!(!holds_profile_skills(tmp.path(), profile, family));
            let skill = &profile.skills(family)[0];
            let path = tmp.path().join(skill.relative_path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "<!-- upstream copy -->").unwrap();
            assert!(!holds_profile_skills(tmp.path(), profile, family));
            fs::write(&path, skill.content).unwrap();
            assert!(holds_profile_skills(tmp.path(), profile, family));
        }
    }

    #[test]
    fn check_reports_the_three_versions() {
        let report = check_report(
            Some("oc-v1.3.1"),
            "3.7.5",
            "oc-v1.4.0",
            false,
            Ok("v3.10.0".to_owned()),
        );
        assert_eq!(
            report,
            "installed: oc-v1.3.1 (base 3.7.5)\n\
             published: oc-v1.4.0 (run `ai-memory upgrade` to install it)\n\
             upstream:  v3.10.0 (newer than the base; not merged yet)"
        );
        let report = check_report(
            Some("oc-v1.4.0"),
            "3.10.0",
            "oc-v1.4.0",
            true,
            Ok("v3.9.9".to_owned()),
        );
        assert!(report.contains("oc-v1.4.0 (up to date)"), "{report}");
        assert!(report.contains("v3.9.9 (already in the base)"), "{report}");
    }

    #[test]
    fn check_survives_an_upstream_it_cannot_read() {
        let offline = check_report(
            None,
            "3.7.5",
            "oc-v1.4.0",
            false,
            Err(anyhow::anyhow!("offline")),
        );
        assert!(offline.starts_with("installed: unreleased build (base 3.7.5)"));
        assert!(
            offline.ends_with("upstream:  unknown (offline)"),
            "{offline}"
        );
        let odd = check_report(None, "3.7.5", "x", false, Ok("v4.0.0-rc.1".to_owned()));
        assert!(odd.contains("cannot be compared"), "{odd}");
    }
}
