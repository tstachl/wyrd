//! First-launch installation of the per-user File Provider domain
//! registrar.
//!
//! The launcher agent is what makes a drive appear in Finder Locations:
//! it reconciles domains from the group socket aliases the owners
//! publish. `install-dev.sh` installs it for developer installs, but a
//! `.dmg` drag-install has no script. The app therefore installs the
//! same agent itself on launch, from the bundle it is running in.
//!
//! The agent is add-only and per-user. Nothing here removes domains or
//! edits the system plist by hand; the template is the single source
//! of the launchd shape.

const TEMPLATE: &str =
    include_str!("../../../packaging/macos/launchd/md.enesis.wyrd.domain-registrar.plist");
const LABEL: &str = "md.enesis.wyrd.domain-registrar";
const TOKEN_PATH: &str = "@WYRD_REGISTRAR_PATH@";
const TOKEN_GROUP: &str = "@WYRD_APP_GROUP@";

/// Render the launchd plist for this installed bundle and App Group.
pub fn render(registrar_path: &str, group: &str) -> String {
    TEMPLATE
        .replace(TOKEN_PATH, registrar_path)
        .replace(TOKEN_GROUP, group)
}

/// Resolve the registrar helper beside the running app binary and the
/// agent destination in the user's LaunchAgents directory.
fn paths() -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let exe =
        std::env::current_exe().map_err(|error| format!("cannot locate app binary: {error}"))?;
    let contents = exe
        .parent()
        .and_then(|macos| macos.parent())
        .ok_or_else(|| "app binary is not inside Contents/MacOS".to_string())?;
    let registrar = contents.join("MacOS").join("WyrdDomainRegistrar");
    if !registrar.is_file() {
        return Err(format!(
            "bundled registrar is missing: {}",
            registrar.display()
        ));
    }
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "HOME is unset; cannot install the registrar agent".to_string())?;
    let agents = home.join("Library").join("LaunchAgents");
    Ok((registrar, agents.join(format!("{LABEL}.plist"))))
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let status = std::process::Command::new(program)
        .args(args)
        .status()
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} {} failed: {status}", args.join(" ")))
    }
}

/// Whether the installed job needs a reload. Launchd exit codes lie:
/// an unchanged, loaded job must not be churned on every app launch.
fn needs_reload(installed: Option<&str>, rendered: &str, loaded: bool) -> bool {
    !loaded || installed != Some(rendered)
}

/// Install and load the agent, replacing an older copy from a previous
/// bundle. Idempotent: an unchanged loaded job is left running.
pub fn ensure_agent() -> Result<(), String> {
    let (registrar, destination) = paths()?;
    let group = wyrd_settings::app_group_identifier();
    let rendered = render(&registrar.to_string_lossy(), &group);
    if rendered.contains(TOKEN_PATH) || rendered.contains(TOKEN_GROUP) {
        return Err("registrar template has an unresolved token".to_string());
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let installed = std::fs::read_to_string(&destination).ok();
    let loaded = run("launchctl", &["list", LABEL]).is_ok();
    if !needs_reload(installed.as_deref(), &rendered, loaded) {
        return Ok(());
    }
    let staged = destination.with_extension(format!("plist.new.{}", std::process::id()));
    std::fs::write(&staged, rendered.as_bytes())
        .map_err(|error| format!("cannot stage registrar agent: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o644))
            .map_err(|error| format!("cannot set registrar agent permissions: {error}"))?;
    }
    // An existing job may still point at the previous bundle. Unload it
    // before replacing the plist, but do not fail when it is not loaded.
    if loaded {
        run(
            "launchctl",
            &["unload", "-w", &destination.to_string_lossy()],
        )?;
    }
    std::fs::rename(&staged, &destination)
        .map_err(|error| format!("cannot install registrar agent: {error}"))?;
    run("launchctl", &["load", "-w", &destination.to_string_lossy()])?;
    // The contract requires observed state after a launchd mutation:
    // `load` can exit 0 without loading a disabled job.
    if run("launchctl", &["list", LABEL]).is_err() {
        return Err(format!(
            "registrar agent {LABEL} is not loaded after install"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_fills_both_tokens() {
        let plist = render(
            "/Applications/Wyrd.app/Contents/MacOS/WyrdDomainRegistrar",
            "TEAM.g",
        );
        assert!(plist.contains("/Applications/Wyrd.app/Contents/MacOS/WyrdDomainRegistrar"));
        assert!(plist.contains("TEAM.g"));
        assert!(!plist.contains(TOKEN_PATH));
        assert!(!plist.contains(TOKEN_GROUP));
        // The group id must land in exactly two places: the argv group
        // the reconciler reads and the env stanza the status writer
        // resolves. One of the two regresses silently to the default
        // container if a render drops either.
        assert_eq!(plist.matches("TEAM.g").count(), 2);
    }

    #[test]
    fn unchanged_loaded_job_is_not_reloaded() {
        assert!(!needs_reload(Some("same"), "same", true));
        assert!(needs_reload(Some("old"), "same", true));
        assert!(needs_reload(Some("same"), "same", false));
        assert!(needs_reload(None, "same", true));
    }

    #[test]
    fn template_keeps_the_add_only_agent_shape() {
        assert!(TEMPLATE.contains("<string>--watch</string>"));
        assert!(TEMPLATE.contains("<key>RunAtLoad</key>"));
        assert!(TEMPLATE.contains("<key>KeepAlive</key>"));
        assert!(TEMPLATE.contains("<key>EnvironmentVariables</key>"));
        assert!(!TEMPLATE.contains("remove"));
    }
}
