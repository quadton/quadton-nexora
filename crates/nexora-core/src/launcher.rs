use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::db::Database;
use crate::error::{NexoraError, Result};
use crate::library::{load_installations, load_launch_profiles};
use crate::models::{rfc3339, Installation, LaunchMethod, LaunchOutcome, LaunchProfile};

const ALLOWED_URI_SCHEMES: [&str; 5] = ["steam", "com.epicgames.launcher", "goggalaxy", "uplay", "battlenet"];

pub fn validate_launch_uri(uri: &str) -> Result<()> {
    let parsed = Url::parse(uri.trim()).map_err(|_| NexoraError::Validation("Enter a valid launch link".into()))?;
    if !ALLOWED_URI_SCHEMES.contains(&parsed.scheme()) {
        return Err(NexoraError::Validation(format!(
            "Launch links must start with steam:, com.epicgames.launcher:, goggalaxy:, uplay:, or battlenet:. Found '{}'",
            parsed.scheme()
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchTarget {
    Uri(String),
    Executable { program: PathBuf, args: Vec<String>, working_dir: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchCommand {
    pub target: LaunchTarget,
    pub display: String,
}

/// The only seam that touches operating-system process creation. Tests replace it with a recorder.
pub trait CommandRunner: Send + Sync {
    fn run(&self, command: &LaunchCommand) -> Result<()>;
}

pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(&self, command: &LaunchCommand) -> Result<()> {
        match &command.target {
            LaunchTarget::Uri(uri) => open::that(uri).map_err(|e| NexoraError::Launch(format!("Could not open the launch link. {e}"))),
            LaunchTarget::Executable { program, args, working_dir } => {
                // Arguments are passed directly as an argv array. No shell is involved, so quoting
                // characters supplied by a profile cannot be interpreted as commands.
                Command::new(program)
                    .args(args)
                    .current_dir(working_dir)
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| NexoraError::Launch(format!("Could not start {}. {e}", program.display())))
            }
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRequest {
    pub game_id: String,
    pub installation_id: Option<String>,
    pub profile_id: Option<String>,
    pub extra_arguments: Option<Vec<String>>,
}

#[derive(Clone)]
pub struct Launcher {
    db: Database,
    runner: Arc<dyn CommandRunner>,
}

impl Launcher {
    pub fn new(db: Database) -> Self {
        Self { db, runner: Arc::new(SystemCommandRunner) }
    }

    pub fn with_runner(db: Database, runner: Arc<dyn CommandRunner>) -> Self {
        Self { db, runner }
    }

    pub fn launch(&self, request: &LaunchRequest, now: DateTime<Utc>) -> Result<LaunchOutcome> {
        if request.game_id.trim().is_empty() {
            return Err(NexoraError::Validation("Choose a game to launch".into()));
        }
        let extra = request.extra_arguments.as_deref().unwrap_or(&[]);
        if extra.len() > 32 || extra.iter().any(|a| a.len() > 2048 || a.contains('\0')) {
            return Err(NexoraError::Validation("Too many launch options".into()));
        }

        let (installation, command, profile_id, method) = {
            let conn = self.db.lock()?;
            let installations = load_installations(&conn, &request.game_id)?;
            let installation = select_installation(&installations, request.installation_id.as_deref())?;
            let profiles = load_launch_profiles(&conn, &request.game_id)?;
            let profile = select_profile(&profiles, request.profile_id.as_deref(), &installation.id)?;
            let (method, command) = build_command(installation, profile, extra)?;
            (installation.clone(), command, profile.map(|p| p.id.clone()), method)
        };
        self.runner.run(&command)?;
        self.db.record_activity(
            "game_launched",
            &serde_json::json!({
                "gameId": request.game_id,
                "installationId": installation.id,
                "method": method.as_str(),
            }),
        )?;
        Ok(LaunchOutcome {
            game_id: request.game_id.clone(),
            installation_id: installation.id.clone(),
            profile_id,
            method,
            display_command: command.display,
            launched_at: rfc3339(now),
        })
    }
}

fn select_installation<'a>(installations: &'a [Installation], requested: Option<&str>) -> Result<&'a Installation> {
    if let Some(id) = requested {
        return installations
            .iter()
            .find(|i| i.id == id && i.status == "installed")
            .ok_or_else(|| NexoraError::Launch("That install is not available".into()));
    }
    installations
        .iter()
        .find(|i| i.status == "installed" && i.is_primary)
        .or_else(|| installations.iter().find(|i| i.status == "installed"))
        .ok_or_else(|| NexoraError::Launch("No installed copy was found for this game".into()))
}

fn select_profile<'a>(profiles: &'a [LaunchProfile], requested: Option<&str>, installation_id: &str) -> Result<Option<&'a LaunchProfile>> {
    if let Some(id) = requested {
        let profile = profiles
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| NexoraError::Launch("That launch profile does not exist".into()))?;
        if profile.installation_id.as_deref().is_some_and(|id| id != installation_id) {
            return Err(NexoraError::Launch("That launch profile belongs to a different install".into()));
        }
        return Ok(Some(profile));
    }
    Ok(profiles
        .iter()
        .find(|p| p.is_default && p.installation_id.as_deref().map(|id| id == installation_id).unwrap_or(true))
        .or_else(|| profiles.iter().find(|p| p.is_default && p.installation_id.is_none())))
}

fn build_command(
    installation: &Installation,
    profile: Option<&LaunchProfile>,
    extra: &[String],
) -> Result<(LaunchMethod, LaunchCommand)> {
    let method = match profile {
        Some(profile) => profile.launch_method,
        None if installation.launch_uri.is_some() => LaunchMethod::PlatformUri,
        None => LaunchMethod::DirectExecutable,
    };
    let profile_args = profile.map(|p| p.arguments.as_slice()).unwrap_or(&[]);
    let display_args = profile_args
        .iter()
        .chain(extra.iter())
        .map(|a| shell_display(a))
        .collect::<Vec<_>>();
    match method {
        LaunchMethod::PlatformUri => {
            let uri = installation
                .launch_uri
                .as_deref()
                .ok_or_else(|| NexoraError::Launch("This install has no launch link".into()))?;
            validate_launch_uri(uri)?;
            // Platform URIs are the supported hand-off. Extra arguments cannot be forwarded safely.
            Ok((
                method,
                LaunchCommand { target: LaunchTarget::Uri(uri.to_string()), display: format!("open {uri}") },
            ))
        }
        LaunchMethod::DirectExecutable => {
            let executable = installation
                .executable_path
                .as_deref()
                .ok_or_else(|| NexoraError::Launch("This install has no game file".into()))?;
            let program = PathBuf::from(executable);
            if !program.is_file() {
                return Err(NexoraError::Launch(format!("Game file not found: {}", program.display())));
            }
            let working_dir = {
                let install_path = Path::new(&installation.install_path);
                if install_path.is_dir() {
                    install_path.to_path_buf()
                } else {
                    program.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
                }
            };
            let mut args = profile_args.to_vec();
            args.extend(extra.iter().cloned());
            let display = format!(
                "{}{}",
                shell_display(executable),
                if display_args.is_empty() { String::new() } else { format!(" {}", display_args.join(" ")) }
            );
            Ok((
                method,
                LaunchCommand { target: LaunchTarget::Executable { program, args, working_dir }, display },
            ))
        }
    }
}

fn shell_display(value: &str) -> String {
    if value.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:=+".contains(c)) {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

/// Returns process names worth watching for a newly launched installation.
pub fn watch_process_names(executable_path: Option<&str>) -> Vec<String> {
    let Some(path) = executable_path else { return Vec::new() };
    let Some(file_name) = Path::new(path).file_name().and_then(|n| n.to_str()) else { return Vec::new() };
    let lower = file_name.to_lowercase();
    let mut names = vec![lower.clone()];
    if let Some(stem) = lower.strip_suffix(".exe") {
        names.push(stem.to_string());
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DiscoveredGame, Platform};
    use crate::library::Library;
    use std::sync::Mutex;

    #[derive(Default)]
    struct RecordingRunner {
        commands: Mutex<Vec<LaunchCommand>>,
    }

    impl CommandRunner for RecordingRunner {
        fn run(&self, command: &LaunchCommand) -> Result<()> {
            self.commands.lock().unwrap().push(command.clone());
            Ok(())
        }
    }

    struct Fixture {
        db: Database,
        launcher: Launcher,
        runner: Arc<RecordingRunner>,
        game_id: String,
        install_id: String,
        now: DateTime<Utc>,
        dir: tempfile::TempDir,
    }

    fn setup(with_exe: bool) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("aurora.exe");
        if with_exe {
            std::fs::write(&exe, "fake").unwrap();
        }
        let db = Database::open_in_memory().unwrap();
        let library = Library::new(db.clone());
        let now = DateTime::parse_from_rfc3339("2026-03-01T12:00:00Z").unwrap().with_timezone(&Utc);
        library
            .import_discovery(
                &[DiscoveredGame {
                    platform: Platform::Steam,
                    platform_game_id: "77".into(),
                    title: "Aurora Drift".into(),
                    description: None,
                    developer: None,
                    publisher: None,
                    release_date: None,
                    genres: vec![],
                    cover_url: None,
                    hero_url: None,
                    accent_color: None,
                    installation: Some(crate::models::DetectedInstallation {
                        platform: Platform::Steam,
                        install_path: dir.path().to_string_lossy().to_string(),
                        executable_path: with_exe.then(|| exe.to_string_lossy().to_string()),
                        launch_uri: Some("steam://rungameid/77".into()),
                        label: "Steam".into(),
                    }),
                }],
                now,
            )
            .unwrap();
        let detail = library.get_game(&library.list_games(&Default::default()).unwrap()[0].id).unwrap();
        let runner = Arc::new(RecordingRunner::default());
        Fixture {
            launcher: Launcher::with_runner(db.clone(), runner.clone()),
            db,
            runner,
            game_id: detail.game.id,
            install_id: detail.installations[0].id.clone(),
            now,
            dir,
        }
    }

    #[test]
    fn default_launch_prefers_platform_uri() {
        let f = setup(true);
        let outcome = f.launcher.launch(&LaunchRequest { game_id: f.game_id.clone(), ..Default::default() }, f.now).unwrap();
        assert_eq!(outcome.method, LaunchMethod::PlatformUri);
        assert_eq!(outcome.profile_id, None);
        let commands = f.runner.commands.lock().unwrap();
        assert_eq!(commands[0].target, LaunchTarget::Uri("steam://rungameid/77".into()));
        drop(commands);
        // Activity was recorded.
        let conn = f.db.lock().unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM activity_events WHERE kind='game_launched'", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn direct_profile_appends_arguments_without_a_shell() {
        let f = setup(true);
        let args = vec!["--windowed".to_string(), "name; rm -rf /".to_string()];
        let profile = Library::new(f.db.clone())
            .save_launch_profile(&f.game_id, Some(&f.install_id), "Windowed", LaunchMethod::DirectExecutable, &args, true, f.now)
            .unwrap();
        let outcome = f
            .launcher
            .launch(
                &LaunchRequest { game_id: f.game_id.clone(), profile_id: Some(profile.id.clone()), extra_arguments: Some(vec!["--safe".into()]), ..Default::default() },
                f.now,
            )
            .unwrap();
        assert_eq!(outcome.method, LaunchMethod::DirectExecutable);
        let commands = f.runner.commands.lock().unwrap();
        match &commands[0].target {
            LaunchTarget::Executable { program, args: passed, working_dir } => {
                assert!(program.ends_with("aurora.exe"));
                assert_eq!(passed, &vec!["--windowed".to_string(), "name; rm -rf /".to_string(), "--safe".to_string()]);
                assert_eq!(working_dir, f.dir.path());
            }
            other => panic!("unexpected target: {other:?}"),
        }
        assert!(commands[0].display.contains("Windowed").eq(&false)); // display is the command, not the profile name
    }

    #[test]
    fn direct_launch_without_exe_fails_clearly_before_running() {
        let f = setup(false);
        // Without a profile the platform URI is still available even when no executable was found.
        let uri_outcome = f
            .launcher
            .launch(&LaunchRequest { game_id: f.game_id.clone(), installation_id: Some(f.install_id.clone()), ..Default::default() }, f.now)
            .unwrap();
        assert_eq!(uri_outcome.method, LaunchMethod::PlatformUri);
        // A direct profile cannot be used when no executable was detected.
        Library::new(f.db.clone())
            .save_launch_profile(&f.game_id, Some(&f.install_id), "Direct", LaunchMethod::DirectExecutable, &[], true, f.now)
            .unwrap();
        let err = f
            .launcher
            .launch(&LaunchRequest { game_id: f.game_id.clone(), installation_id: Some(f.install_id.clone()), ..Default::default() }, f.now)
            .unwrap_err();
        assert!(matches!(err, NexoraError::Launch(_)));
        assert_eq!(f.runner.commands.lock().unwrap().len(), 1, "failed direct launch must not reach the runner");
    }

    #[test]
    fn unknown_installation_or_profile_is_rejected() {
        let f = setup(true);
        let err = f
            .launcher
            .launch(&LaunchRequest { game_id: f.game_id.clone(), installation_id: Some("missing".into()), ..Default::default() }, f.now)
            .unwrap_err();
        assert!(matches!(err, NexoraError::Launch(_)));
        let err = f
            .launcher
            .launch(&LaunchRequest { game_id: f.game_id.clone(), profile_id: Some("missing".into()), ..Default::default() }, f.now)
            .unwrap_err();
        assert!(matches!(err, NexoraError::Launch(_)));
    }

    #[test]
    fn uri_scheme_allowlist_blocks_other_protocols() {
        assert!(validate_launch_uri("steam://rungameid/1").is_ok());
        assert!(validate_launch_uri("uplay://launch/274/0").is_ok());
        assert!(validate_launch_uri("battlenet://wow").is_ok());
        assert!(validate_launch_uri("file:///etc/passwd").is_err());
        assert!(validate_launch_uri("javascript:alert(1)").is_err());
        assert!(validate_launch_uri("not a uri").is_err());
    }

    #[test]
    fn process_names_include_exe_stem() {
        assert_eq!(watch_process_names(Some("/games/Aurora.EXE")), vec!["aurora.exe", "aurora"]);
        assert!(watch_process_names(None).is_empty());
    }
}
