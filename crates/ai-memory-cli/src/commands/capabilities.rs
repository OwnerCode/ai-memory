//! `ai-memory capabilities`: the optional launcher features this binary
//! supports. An orchestrator reads it once to decide whether to warn that a
//! worker's injection level or role will be ignored; it sets the variables
//! either way, since an older binary simply ignores them.

use crate::cli::CapabilitiesArgs;
use crate::commands::hook::InjectLevel;

/// Names this build apart from upstream's, which keeps the same version
/// number.
const BUILD: &str = "ownercode";
/// Where this build's source lives.
const REPOSITORY: &str = "https://github.com/OwnerCode/ai-memory";
/// Upstream's version number, which every fork release keeps.
const BASE_VERSION: &str = env!("CARGO_PKG_VERSION");
/// The fork release this binary was built for (`oc-v1.2.0`). The release
/// workflow sets it at compile time; a local build has none.
const RELEASE: Option<&str> = option_env!("AI_MEMORY_FORK_RELEASE");

/// The fork release this binary was built for, when it is one.
pub(crate) fn release() -> Option<&'static str> {
    RELEASE.map(str::trim).filter(|tag| !tag.is_empty())
}

/// What `--version` prints after the name: upstream's number first, where a
/// script expects a version, then the build and its release.
pub(crate) fn version() -> String {
    describe_version(BASE_VERSION, release())
}

fn describe_version(base: &str, release: Option<&str>) -> String {
    match release {
        Some(tag) => format!("{base} ({BUILD} {tag})"),
        None => format!("{base} ({BUILD}, unreleased build)"),
    }
}

/// The report, as one JSON object.
#[must_use]
pub fn report() -> serde_json::Value {
    report_for(release())
}

fn report_for(release: Option<&str>) -> serde_json::Value {
    let roles: Vec<&str> = ai_memory_core::SessionOrigin::ALL
        .iter()
        .map(|origin| origin.as_str())
        .collect();
    serde_json::json!({
        "build": BUILD,
        "repository": REPOSITORY,
        "release": release,
        "base_version": BASE_VERSION,
        "hook_inject_env": InjectLevel::TOKENS,
        "session_role_env": roles,
        "session_label_env": true,
        "service_control": cfg!(windows),
    })
}

/// Print the report.
///
/// # Errors
///
/// Returns an error only when stdout cannot be written.
pub fn run(args: &CapabilitiesArgs) -> anyhow::Result<()> {
    use std::io::Write as _;
    let report = report();
    let mut stdout = std::io::stdout().lock();
    if args.json {
        writeln!(stdout, "{report}")?;
    } else {
        writeln!(stdout, "build: {BUILD}")?;
        writeln!(stdout, "repository: {REPOSITORY}")?;
        writeln!(stdout, "release: {}", release().unwrap_or("none"))?;
        writeln!(stdout, "base_version: {BASE_VERSION}")?;
        writeln!(
            stdout,
            "hook_inject_env: {}",
            InjectLevel::TOKENS.join(", ")
        )?;
        let roles: Vec<&str> = ai_memory_core::SessionOrigin::ALL
            .iter()
            .map(|origin| origin.as_str())
            .collect();
        writeln!(stdout, "session_role_env: {}", roles.join(", "))?;
        writeln!(stdout, "session_label_env: true")?;
        writeln!(stdout, "service_control: {}", cfg!(windows))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{describe_version, report_for};

    #[test]
    fn the_report_names_the_build_and_every_level_role_and_the_label() {
        assert_eq!(
            report_for(Some("oc-v1.2.0")),
            serde_json::json!({
                "build": "ownercode",
                "repository": "https://github.com/OwnerCode/ai-memory",
                "release": "oc-v1.2.0",
                "base_version": env!("CARGO_PKG_VERSION"),
                "hook_inject_env": ["all", "no-handoff", "none"],
                "session_role_env": ["automation", "builder", "reviewer", "qa"],
                "session_label_env": true,
                "service_control": cfg!(windows),
            })
        );
        assert_eq!(report_for(None)["release"], serde_json::Value::Null);
    }

    #[test]
    fn the_version_starts_with_the_base_and_names_the_release() {
        assert_eq!(
            describe_version("3.7.4", Some("oc-v1.2.0")),
            "3.7.4 (ownercode oc-v1.2.0)"
        );
        assert_eq!(
            describe_version("3.7.4", None),
            "3.7.4 (ownercode, unreleased build)"
        );
    }
}
