use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use wasmtime::{Caller, Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

use crate::db::Database;
use crate::error::{NexoraError, Result};
use crate::models::rfc3339;

const SCHEMA_VERSION: &str = "1.0";
const API_VERSION: &str = "1";
const MAX_PACKAGE_BYTES: usize = 4 * 1024 * 1024;
const MAX_INPUT_BYTES: usize = 64 * 1024;
const MAX_OUTPUT_BYTES: usize = 64 * 1024;
const MIN_FUEL: u64 = 10_000;
const MAX_FUEL: u64 = 50_000_000;
const MIN_MEMORY_MB: u32 = 1;
const MAX_MEMORY_MB: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionKind {
    Theme,
    Ui,
    Core,
    Platform,
}

impl ExtensionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Theme => "theme",
            Self::Ui => "ui",
            Self::Core => "core",
            Self::Platform => "platform",
        }
    }
}

impl std::str::FromStr for ExtensionKind {
    type Err = NexoraError;
    fn from_str(value: &str) -> Result<Self> {
        match value {
            "theme" => Ok(Self::Theme),
            "ui" => Ok(Self::Ui),
            "core" => Ok(Self::Core),
            "platform" => Ok(Self::Platform),
            other => Err(NexoraError::Validation(format!("unknown extension kind: {other}"))),
        }
    }
}

/// Capability names are part of the extension ABI. A declared permission is not a grant:
/// users grant each capability explicitly, and revocation takes effect on the next invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Capability {
    #[serde(rename = "library.read")]
    LibraryRead,
    #[serde(rename = "stats.read")]
    StatsRead,
    #[serde(rename = "events.read")]
    EventsRead,
    #[serde(rename = "network")]
    Network,
    #[serde(rename = "filesystem.read")]
    FilesystemRead,
    #[serde(rename = "filesystem.write")]
    FilesystemWrite,
}

impl Capability {
    pub const ALL: [Capability; 6] = [
        Capability::LibraryRead,
        Capability::StatsRead,
        Capability::EventsRead,
        Capability::Network,
        Capability::FilesystemRead,
        Capability::FilesystemWrite,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LibraryRead => "library.read",
            Self::StatsRead => "stats.read",
            Self::EventsRead => "events.read",
            Self::Network => "network",
            Self::FilesystemRead => "filesystem.read",
            Self::FilesystemWrite => "filesystem.write",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::LibraryRead => "Read the number of games in your library.",
            Self::StatsRead => "Read your total play time on this PC.",
            Self::EventsRead => "Receive game start and close events. Not available yet.",
            Self::Network => "Use the internet. Not available yet.",
            Self::FilesystemRead => "Read files you select. Not available yet.",
            Self::FilesystemWrite => "Write files you select. Not available yet.",
        }
    }
}

impl std::str::FromStr for Capability {
    type Err = NexoraError;
    fn from_str(value: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|c| c.as_str() == value)
            .ok_or_else(|| NexoraError::Validation(format!("unknown extension capability: {value}")))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionLimits {
    #[serde(default = "default_fuel")]
    pub fuel: u64,
    #[serde(default = "default_memory_mb")]
    pub memory_mb: u32,
}

fn default_fuel() -> u64 {
    2_000_000
}
fn default_memory_mb() -> u32 {
    16
}

impl Default for ExtensionLimits {
    fn default() -> Self {
        Self { fuel: default_fuel(), memory_mb: default_memory_mb() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionManifest {
    pub schema_version: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: ExtensionKind,
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub api_version: String,
    pub entrypoint: String,
    #[serde(default)]
    pub permissions: Vec<Capability>,
    #[serde(default)]
    pub limits: ExtensionLimits,
    #[serde(default)]
    pub homepage: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionView {
    #[serde(flatten)]
    pub manifest: ExtensionManifest,
    pub enabled: bool,
    pub granted_permissions: Vec<Capability>,
    pub revoked_permissions: Vec<Capability>,
    pub package_path: String,
    pub installed_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionRunResult {
    pub extension_id: String,
    pub output: Value,
    pub fuel_limit: u64,
    pub fuel_used: u64,
}

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else { return false };
    (2..=64).contains(&id.len())
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn valid_entrypoint(entry: &str) -> bool {
    !entry.is_empty()
        && entry.len() <= 120
        && !entry.starts_with('/')
        && !entry.starts_with('\\')
        && !entry.contains("..")
        && !entry.contains(['\\', '\0'])
        && entry.ends_with(".wasm")
}

pub fn validate_manifest(manifest: &ExtensionManifest) -> Result<()> {
    if manifest.schema_version != SCHEMA_VERSION {
        return Err(NexoraError::Validation("Extension file version must be 1.0".into()));
    }
    if manifest.api_version != API_VERSION {
        return Err(NexoraError::Validation(format!(
            "Extension version '{}' is not supported. This app needs version {API_VERSION}.",
            manifest.api_version
        )));
    }
    if !valid_id(&manifest.id) {
        return Err(NexoraError::Validation("Extension ID must be 2-64 lowercase letters, numbers, '-' or '_'".into()));
    }
    if manifest.name.trim().is_empty() || manifest.name.chars().count() > 60 {
        return Err(NexoraError::Validation("Extension name must contain 1 to 60 characters".into()));
    }
    let version_ok = manifest.version.split(['-', '+']).next().map(|core| {
        let mut parts = core.split('.');
        parts.next().is_some_and(|p| p.parse::<u64>().is_ok())
            && parts.next().is_some_and(|p| p.parse::<u64>().is_ok())
            && parts.next().is_some_and(|p| p.parse::<u64>().is_ok())
            && parts.next().is_none()
    }).unwrap_or(false);
    if !version_ok {
        return Err(NexoraError::Validation("Extension version must be a number like 1.0.0".into()));
    }
    if manifest.author.trim().is_empty() || manifest.author.chars().count() > 60 {
        return Err(NexoraError::Validation("Extension author must contain 1 to 60 characters".into()));
    }
    if !valid_entrypoint(&manifest.entrypoint) {
        return Err(NexoraError::Validation("The start file must be a relative .wasm file name".into()));
    }
    if !(MIN_FUEL..=MAX_FUEL).contains(&manifest.limits.fuel) {
        return Err(NexoraError::Validation(format!(
            "The work limit must be between {MIN_FUEL} and {MAX_FUEL}"
        )));
    }
    if !(MIN_MEMORY_MB..=MAX_MEMORY_MB).contains(&manifest.limits.memory_mb) {
        return Err(NexoraError::Validation(format!(
            "The memory limit must be between {MIN_MEMORY_MB} and {MAX_MEMORY_MB} MB"
        )));
    }
    let mut seen = HashSet::new();
    for permission in &manifest.permissions {
        if !seen.insert(*permission) {
            return Err(NexoraError::Validation(format!("The permission '{}' is listed twice", permission.as_str())));
        }
    }
    if let Some(homepage) = &manifest.homepage {
        let lower = homepage.to_lowercase();
        if !(lower.starts_with("https://") || lower.starts_with("http://")) || homepage.len() > 300 {
            return Err(NexoraError::Validation("The web link must start with http:// or https://".into()));
        }
    }
    Ok(())
}

pub fn parse_manifest(json: &str) -> Result<ExtensionManifest> {
    let manifest: ExtensionManifest = serde_json::from_str(json)
        .map_err(|e| NexoraError::Validation(format!("Extension file could not be read. {e}")))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

struct HostState {
    permissions: HashSet<Capability>,
    output: String,
    limits: StoreLimits,
    library_count: i32,
    playtime_seconds: i64,
}

fn read_guest(caller: &mut Caller<'_, HostState>, ptr: i32, len: i32) -> wasmtime::Result<String> {
    if ptr < 0 || len < 0 || len as usize > MAX_OUTPUT_BYTES {
        return Err(wasmtime::Error::msg("guest attempted an invalid memory read"));
    }
    let memory = caller
        .get_export("memory")
        .and_then(|e| e.into_memory())
        .ok_or_else(|| wasmtime::Error::msg("guest does not export a linear memory"))?;
    let data = memory.data(caller);
    let start = ptr as usize;
    let end = start.checked_add(len as usize).ok_or_else(|| wasmtime::Error::msg("guest pointer overflow"))?;
    let bytes = data.get(start..end).ok_or_else(|| wasmtime::Error::msg("guest pointer is outside linear memory"))?;
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| wasmtime::Error::msg("guest output is not valid UTF-8"))
}

fn require(state: &HostState, capability: Capability) -> wasmtime::Result<()> {
    if state.permissions.contains(&capability) {
        Ok(())
    } else {
        Err(wasmtime::Error::msg(format!("permission denied: {}", capability.as_str())))
    }
}

fn build_engine() -> Result<Engine> {
    let mut config = Config::new();
    config.consume_fuel(true);
    config.wasm_backtrace(false);
    // WASI, threads, and the component model stay off: only explicitly linked host functions
    // are reachable from the module.
    Engine::new(&config).map_err(|e| NexoraError::Extension(format!("cannot start extension runtime: {e}")))
}

#[derive(Clone)]
pub struct ExtensionService {
    db: Database,
}

impl ExtensionService {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn list(&self) -> Result<Vec<ExtensionView>> {
        let conn = self.db.lock()?;
        let mut stmt = conn.prepare("SELECT id, manifest_json, package_path, enabled, installed_at, updated_at FROM extensions ORDER BY lower(name)")?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?, row.get::<_, String>(4)?, row.get::<_, String>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut extensions = Vec::with_capacity(rows.len());
        for (id, manifest_json, package_path, enabled, installed_at, updated_at) in rows {
            let manifest: ExtensionManifest = serde_json::from_str(&manifest_json)?;
            let (granted, revoked) = permissions_for(&conn, &id)?;
            extensions.push(ExtensionView {
                manifest,
                enabled: enabled != 0,
                granted_permissions: granted,
                revoked_permissions: revoked,
                package_path,
                installed_at,
                updated_at,
            });
        }
        Ok(extensions)
    }

    pub fn get(&self, id: &str) -> Result<ExtensionView> {
        self.list()?
            .into_iter()
            .find(|e| e.manifest.id == id)
            .ok_or_else(|| NexoraError::NotFound(format!("extension {id}")))
    }

    /// Installs or updates an extension. Updating always resets permissions and disables the
    /// extension until the user reviews the new manifest and grants capabilities again.
    pub fn install(&self, manifest_json: &str, package_path: &Path, now: DateTime<Utc>) -> Result<ExtensionView> {
        let manifest = parse_manifest(manifest_json)?;
        if !package_path.is_file() {
            return Err(NexoraError::Validation("The extension file was not found".into()));
        }
        let metadata = std::fs::metadata(package_path)?;
        if metadata.len() as usize > MAX_PACKAGE_BYTES {
            return Err(NexoraError::Validation("The extension file is larger than 4 MB".into()));
        }
        let bytes = std::fs::read(package_path)?;
        // Validate that the package is WebAssembly before it enters the store. WAT text is accepted
        // only for bundled development samples; it is compiled once here and never on every run.
        let wasm = wasm_bytes(&bytes, package_path)?;
        let engine = build_engine()?;
        Module::new(&engine, &wasm).map_err(|e| NexoraError::Validation(format!("The extension file is not valid. {e}")))?;

        let existing: Option<String> = {
            let conn = self.db.lock()?;
            conn.query_row("SELECT version FROM extensions WHERE id = ?1", [&manifest.id], |r| r.get(0)).optional()?
        };
        let timestamp = rfc3339(now);
        let package = package_path.to_string_lossy().to_string();
        let enabled = existing.is_none(); // new installs start enabled with zero permissions; updates require review
        let conn = self.db.lock()?;
        conn.execute(
            "INSERT INTO extensions (id, name, version, kind, manifest_json, package_path, enabled, installed_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, version = excluded.version, kind = excluded.kind,
               manifest_json = excluded.manifest_json, package_path = excluded.package_path, enabled = 0,
               updated_at = excluded.updated_at",
            params![manifest.id, manifest.name, manifest.version, manifest.kind.as_str(), manifest_json, package, enabled as i64, timestamp],
        )?;
        if existing.is_some() {
            conn.execute("DELETE FROM extension_permissions WHERE extension_id = ?1", [&manifest.id])?;
        }
        drop(conn);
        self.get(&manifest.id)
    }

    pub fn set_enabled(&self, id: &str, enabled: bool, now: DateTime<Utc>) -> Result<()> {
        let conn = self.db.lock()?;
        let changed = conn.execute(
            "UPDATE extensions SET enabled = ?1, updated_at = ?2 WHERE id = ?3",
            params![enabled as i64, rfc3339(now), id],
        )?;
        if changed == 0 {
            return Err(NexoraError::NotFound(format!("extension {id}")));
        }
        Ok(())
    }

    /// Grants one declared capability. Undeclared capabilities are rejected.
    pub fn grant_permission(&self, id: &str, capability: Capability, now: DateTime<Utc>) -> Result<()> {
        let conn = self.db.lock()?;
        let manifest_json: Option<String> = conn
            .query_row("SELECT manifest_json FROM extensions WHERE id = ?1", [id], |row| row.get(0))
            .optional()?;
        let Some(manifest_json) = manifest_json else {
            return Err(NexoraError::NotFound(format!("extension {id}")));
        };
        let manifest: ExtensionManifest = serde_json::from_str(&manifest_json)?;
        if !manifest.permissions.contains(&capability) {
            return Err(NexoraError::PermissionDenied(format!(
                "This extension does not ask for '{}'",
                capability.description()
            )));
        }
        conn.execute(
            "INSERT INTO extension_permissions (extension_id, capability, granted_at, revoked_at) VALUES (?1, ?2, ?3, NULL)
             ON CONFLICT(extension_id, capability) DO UPDATE SET granted_at = excluded.granted_at, revoked_at = NULL",
            params![id, capability.as_str(), rfc3339(now)],
        )?;
        Ok(())
    }

    pub fn revoke_permission(&self, id: &str, capability: Capability, now: DateTime<Utc>) -> Result<()> {
        let conn = self.db.lock()?;
        let changed = conn.execute(
            "UPDATE extension_permissions SET revoked_at = ?1 WHERE extension_id = ?2 AND capability = ?3 AND revoked_at IS NULL",
            params![rfc3339(now), id, capability.as_str()],
        )?;
        if changed == 0 {
            return Err(NexoraError::NotFound("That permission is not on".into()));
        }
        Ok(())
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let conn = self.db.lock()?;
        let changed = conn.execute("DELETE FROM extensions WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(NexoraError::NotFound(format!("extension {id}")));
        }
        Ok(())
    }

    /// Executes an extension in a fresh Wasmtime store. No instance state survives between runs.
    pub fn run(&self, id: &str, input_json: &str) -> Result<ExtensionRunResult> {
        if input_json.len() > MAX_INPUT_BYTES {
            return Err(NexoraError::Validation("The extension input is larger than 64 KB".into()));
        }
        let view = self.get(id)?;
        if !view.enabled {
            return Err(NexoraError::Extension("This extension is disabled".into()));
        }
        validate_manifest(&view.manifest)?;
        let bytes = std::fs::read(&view.package_path)
            .map_err(|e| NexoraError::Extension(format!("Could not read the extension file. {e}")))?;
        if bytes.len() > MAX_PACKAGE_BYTES {
            return Err(NexoraError::Extension("The extension file is larger than 4 MB".into()));
        }
        let wasm = wasm_bytes(&bytes, Path::new(&view.package_path))?;

        let (library_count, playtime_seconds) = {
            let conn = self.db.lock()?;
            let library_count: i64 = conn.query_row("SELECT COUNT(*) FROM games", [], |r| r.get(0))?;
            let playtime: i64 = conn.query_row(
                "SELECT COALESCE(SUM(duration_seconds), 0) FROM play_sessions WHERE status = 'completed'",
                [],
                |r| r.get(0),
            )?;
            (library_count.min(i32::MAX as i64) as i32, playtime)
        };

        let engine = build_engine()?;
        let module = Module::new(&engine, &wasm)
            .map_err(|e| NexoraError::Extension(format!("Could not start the extension. {e}")))?;
        let mut linker: Linker<HostState> = Linker::new(&engine);

        linker
            .func_wrap("env", "nexora_emit", |mut caller: Caller<'_, HostState>, ptr: i32, len: i32| -> wasmtime::Result<()> {
                let chunk = read_guest(&mut caller, ptr, len)?;
                if caller.data().output.len() + chunk.len() > MAX_OUTPUT_BYTES {
                    return Err(wasmtime::Error::msg("The extension output is larger than 64 KB"));
                }
                caller.data_mut().output.push_str(&chunk);
                Ok(())
            })
            .map_err(extension_error)?;
        linker
            .func_wrap("env", "nexora_library_count", |caller: Caller<'_, HostState>| -> wasmtime::Result<i32> {
                require(caller.data(), Capability::LibraryRead)?;
                Ok(caller.data().library_count)
            })
            .map_err(extension_error)?;
        linker
            .func_wrap("env", "nexora_stats_playtime_seconds", |caller: Caller<'_, HostState>| -> wasmtime::Result<i64> {
                require(caller.data(), Capability::StatsRead)?;
                Ok(caller.data().playtime_seconds)
            })
            .map_err(extension_error)?;
        linker
            .func_wrap("env", "nexora_log", |mut caller: Caller<'_, HostState>, level: i32, ptr: i32, len: i32| -> wasmtime::Result<()> {
                let message = read_guest(&mut caller, ptr, len)?;
                match level {
                    0 => tracing::debug!(extension = %caller.data().output.len(), "extension trace: {message}"),
                    1 => tracing::info!("extension: {message}"),
                    _ => tracing::warn!("extension: {message}"),
                }
                Ok(())
            })
            .map_err(extension_error)?;

        let limits = StoreLimitsBuilder::new()
            .memory_size(view.manifest.limits.memory_mb as usize * 1024 * 1024)
            .instances(1)
            .memories(1)
            .tables(4)
            .build();
        let state = HostState {
            permissions: view.granted_permissions.iter().copied().collect(),
            output: String::new(),
            limits,
            library_count,
            playtime_seconds,
        };
        let mut store = Store::new(&engine, state);
        store.limiter(|state| &mut state.limits);
        store
            .set_fuel(view.manifest.limits.fuel)
            .map_err(|e| NexoraError::Extension(format!("Could not set the extension work limit. {e}")))?;

        let outcome: wasmtime::Result<Value> = (|| {
            let instance = linker.instantiate(&mut store, &module)?;
            let memory = instance
                .get_memory(&mut store, "memory")
                .ok_or_else(|| wasmtime::Error::msg("The extension is not valid"))?;
            let alloc = instance.get_typed_func::<i32, i32>(&mut store, "nexora_alloc")?;
            let run = instance.get_typed_func::<(i32, i32), i32>(&mut store, "nexora_run")?;

            let input_bytes = input_json.as_bytes();
            let input_ptr = alloc.call(&mut store, input_bytes.len() as i32)?;
            if input_ptr < 0 || (input_ptr as usize) + input_bytes.len() > memory.data_size(&store) {
                return Err(wasmtime::Error::msg("The extension is not valid"));
            }
            memory.write(&mut store, input_ptr as usize, input_bytes)?;
            let status = run.call(&mut store, (input_ptr, input_bytes.len() as i32))?;
            if status != 0 {
                return Err(wasmtime::Error::msg(format!("The extension stopped with error code {status}")));
            }
            let output = store.data().output.clone();
            if output.trim().is_empty() {
                return Err(wasmtime::Error::msg("The extension did not return a result"));
            }
            serde_json::from_str(&output).map_err(|e| wasmtime::Error::msg(format!("The extension result could not be read. {e}")))
        })();

        let remaining = store.get_fuel().unwrap_or(0);
        let fuel_used = view.manifest.limits.fuel.saturating_sub(remaining);
        match outcome {
            Ok(output) => Ok(ExtensionRunResult {
                extension_id: id.to_string(),
                output,
                fuel_limit: view.manifest.limits.fuel,
                fuel_used,
            }),
            Err(error) => {
                let message = error.to_string();
                if message.contains("permission denied:") {
                    Err(NexoraError::PermissionDenied("This extension does not have permission for that action.".into()))
                } else if message.contains("fuel") || message.contains("interrupt") {
                    Err(NexoraError::Extension("The extension reached its work limit and was stopped.".into()))
                } else {
                    Err(NexoraError::Extension(message))
                }
            }
        }
    }

    pub fn runtime_info() -> serde_json::Value {
        json!({
            "runtime": "wasmtime",
            "apiVersion": API_VERSION,
            "capabilities": Capability::ALL.iter().map(|c| json!({
                "id": c.as_str(), "description": c.description(), "hostFunction": matches!(c, Capability::LibraryRead | Capability::StatsRead)
            })).collect::<Vec<_>>()
        })
    }
}

fn extension_error(error: wasmtime::Error) -> NexoraError {
    NexoraError::Extension(format!("Could not start the extension. {error}"))
}

fn wasm_bytes(bytes: &[u8], path: &Path) -> Result<Vec<u8>> {
    let looks_like_wat = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("wat"))
        || bytes.iter().position(|b| !b.is_ascii_whitespace()).is_some_and(|i| bytes[i] == b'(');
    if looks_like_wat {
        wat::parse_bytes(bytes)
            .map(|cow| cow.into_owned())
            .map_err(|e| NexoraError::Validation(format!("The extension file is not valid. {e}")))
    } else {
        Ok(bytes.to_vec())
    }
}

fn permissions_for(conn: &rusqlite::Connection, id: &str) -> Result<(Vec<Capability>, Vec<Capability>)> {
    let mut stmt = conn.prepare("SELECT capability, revoked_at FROM extension_permissions WHERE extension_id = ?1 ORDER BY capability")?;
    let rows = stmt
        .query_map([id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut granted = Vec::new();
    let mut revoked = Vec::new();
    for (raw, revoked_at) in rows {
        let Ok(capability) = raw.parse::<Capability>() else { continue };
        if revoked_at.is_none() {
            granted.push(capability);
        } else {
            revoked.push(capability);
        }
    }
    Ok((granted, revoked))
}

/// Non-sensitive counters for the extension builder. Exposed as a plain map for IPC responses.
pub fn capability_catalog() -> BTreeMap<&'static str, &'static str> {
    Capability::ALL.into_iter().map(|c| (c.as_str(), c.description())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const ECHO_WAT: &str = r#"(module
      (import "env" "nexora_emit" (func $emit (param i32 i32)))
      (memory (export "memory") 1)
      (data (i32.const 16) "{\"hello\":\"world\"}")
      (func (export "nexora_alloc") (param i32) (result i32) (i32.const 512))
      (func (export "nexora_run") (param i32 i32) (result i32) (call $emit (i32.const 16) (i32.const 17)) (i32.const 0)))"#;

    const LIBRARY_WAT: &str = r#"(module
      (import "env" "nexora_emit" (func $emit (param i32 i32)))
      (import "env" "nexora_library_count" (func $count (result i32)))
      (memory (export "memory") 1)
      (data (i32.const 16) "{\"library\":\"available\"}")
      (data (i32.const 64) "{\"library\":\"empty\"}")
      (func (export "nexora_alloc") (param i32) (result i32) (i32.const 512))
      (func (export "nexora_run") (param i32 i32) (result i32)
        (if (i32.gt_s (call $count) (i32.const 0))
          (then (call $emit (i32.const 16) (i32.const 23)))
          (else (call $emit (i32.const 64) (i32.const 19))))
        (i32.const 0)))"#;

    const SPIN_WAT: &str = r#"(module
      (memory (export "memory") 1)
      (func (export "nexora_alloc") (param i32) (result i32) (i32.const 512))
      (func (export "nexora_run") (param i32 i32) (result i32) (loop $forever (br $forever)) (i32.const 0)))"#;

    const MEMORY_BOMB_WAT: &str = r#"(module
      (memory (export "memory") 500)
      (func (export "nexora_alloc") (param i32) (result i32) (i32.const 512))
      (func (export "nexora_run") (param i32 i32) (result i32) (i32.const 0)))"#;

    fn manifest(id: &str, permissions: &[Capability], fuel: u64, memory_mb: u32) -> String {
        json!({
            "schemaVersion": "1.0", "id": id, "name": "Test Extension", "version": "1.0.0", "kind": "ui",
            "author": "Tests", "description": "fixture", "apiVersion": "1", "entrypoint": "extension.wasm",
            "permissions": permissions.iter().map(|p| p.as_str()).collect::<Vec<_>>(),
            "limits": { "fuel": fuel, "memoryMb": memory_mb }
        })
        .to_string()
    }

    fn setup() -> (ExtensionService, tempfile::TempDir, DateTime<Utc>) {
        let db = Database::open_in_memory().unwrap();
        let now = DateTime::parse_from_rfc3339("2026-07-01T10:00:00Z").unwrap().with_timezone(&Utc);
        (ExtensionService::new(db), tempfile::tempdir().unwrap(), now)
    }

    fn install(service: &ExtensionService, dir: &Path, id: &str, wat: &str, permissions: &[Capability], fuel: u64, memory_mb: u32, now: DateTime<Utc>) -> ExtensionView {
        assert_eq!(manifest(id, permissions, fuel, memory_mb).matches(id).count(), 1);
        let path = dir.join(format!("{id}.wat"));
        std::fs::write(&path, wat).unwrap();
        service.install(&manifest(id, permissions, fuel, memory_mb), &path, now).unwrap()
    }

    #[test]
    fn manifest_catalog_is_complete_and_unique() {
        let catalog: BTreeMap<&str, &str> = capability_catalog();
        assert_eq!(catalog.len(), 6);
        assert!(catalog.contains_key("library.read"));
        assert_eq!(ExtensionKind::Core.as_str(), "core");
    }

    #[test]
    fn install_runs_enabled_with_zero_permissions_and_denies_ungranted_capability() {
        let (service, dir, now) = setup();
        let view = install(&service, dir.path(), "reader", LIBRARY_WAT, &[Capability::LibraryRead], 500_000, 8, now);
        assert!(view.enabled);
        assert!(view.granted_permissions.is_empty());
        let denied = service.run("reader", "{}").unwrap_err();
        assert!(matches!(denied, NexoraError::PermissionDenied(_)), "got {denied:?}");
        assert!(denied.to_string().contains("does not have permission"));
    }

    #[test]
    fn granting_capability_allows_run_and_revocation_stops_it() {
        let (service, dir, now) = setup();
        install(&service, dir.path(), "reader", LIBRARY_WAT, &[Capability::LibraryRead], 500_000, 8, now);
        service.grant_permission("reader", Capability::LibraryRead, now).unwrap();
        let result = service.run("reader", "{}").unwrap();
        assert_eq!(result.output["library"], "empty");
        assert!(result.fuel_used > 0 && result.fuel_used < result.fuel_limit);

        service.revoke_permission("reader", Capability::LibraryRead, now).unwrap();
        let denied = service.run("reader", "{}").unwrap_err();
        assert!(matches!(denied, NexoraError::PermissionDenied(_)));
        assert_eq!(service.get("reader").unwrap().revoked_permissions, vec![Capability::LibraryRead]);
    }

    #[test]
    fn undeclared_capability_cannot_be_granted() {
        let (service, dir, now) = setup();
        install(&service, dir.path(), "echo", ECHO_WAT, &[], 100_000, 4, now);
        let err = service.grant_permission("echo", Capability::Network, now).unwrap_err();
        assert!(matches!(err, NexoraError::PermissionDenied(_)));
    }

    #[test]
    fn infinite_loop_is_stopped_by_fuel() {
        let (service, dir, now) = setup();
        install(&service, dir.path(), "spinner", SPIN_WAT, &[], 20_000, 4, now);
        let err = service.run("spinner", "{}").unwrap_err();
        assert!(matches!(err, NexoraError::Extension(_)), "got {err:?}");
        let message = err.to_string().to_lowercase();
        assert!(message.contains("fuel") || message.contains("limit"), "message was: {message}");
    }

    #[test]
    fn memory_bomb_is_rejected_by_the_limiter() {
        let (service, dir, now) = setup();
        install(&service, dir.path(), "bomb", MEMORY_BOMB_WAT, &[], 100_000, 1, now);
        let err = service.run("bomb", "{}").unwrap_err();
        assert!(matches!(err, NexoraError::Extension(_)));
    }

    #[test]
    fn disabled_extension_does_not_execute() {
        let (service, dir, now) = setup();
        install(&service, dir.path(), "echo", ECHO_WAT, &[], 100_000, 4, now);
        service.set_enabled("echo", false, now).unwrap();
        let err = service.run("echo", "{}").unwrap_err();
        assert!(err.to_string().contains("disabled"));
    }

    #[test]
    fn unknown_import_is_not_linked_and_sandbox_has_no_ambient_imports() {
        let (service, dir, now) = setup();
        let wat = r#"(module
          (import "wasi_snapshot_preview1" "fd_write" (func $write (param i32 i32 i32 i32) (result i32)))
          (memory (export "memory") 1)
          (func (export "nexora_alloc") (param i32) (result i32) (i32.const 512))
          (func (export "nexora_run") (param i32 i32) (result i32) (i32.const 0)))"#;
        install(&service, dir.path(), "wasi-try", wat, &[], 100_000, 4, now);
        let err = service.run("wasi-try", "{}").unwrap_err();
        assert!(matches!(err, NexoraError::Extension(_)));
        assert!(err.to_string().to_lowercase().contains("import") || err.to_string().to_lowercase().contains("wasi"));
    }

    #[test]
    fn updating_an_extension_resets_permissions_and_disables_it() {
        let (service, dir, now) = setup();
        install(&service, dir.path(), "reader", LIBRARY_WAT, &[Capability::LibraryRead], 500_000, 8, now);
        service.grant_permission("reader", Capability::LibraryRead, now).unwrap();
        let updated_path = dir.path().join("reader-v2.wat");
        std::fs::write(&updated_path, LIBRARY_WAT).unwrap();
        let updated_manifest = manifest("reader", &[Capability::LibraryRead, Capability::StatsRead], 500_000, 8);
        let view = service.install(&updated_manifest, &updated_path, now).unwrap();
        assert!(!view.enabled);
        assert!(view.granted_permissions.is_empty());
    }

    #[test]
    fn malformed_manifest_and_package_are_rejected() {
        let (service, dir, now) = setup();
        let path = dir.path().join("bad.wasm");
        std::fs::write(&path, b"not wasm").unwrap();
        // Not valid WebAssembly.
        assert!(service.install(&manifest("bad-wasm", &[], 100_000, 4), &path, now).is_err());
        // Invalid limits and entrypoints fail at manifest validation.
        let mut value: Value = serde_json::from_str(&manifest("bad-limit", &[], 10, 4)).unwrap();
        assert!(parse_manifest(&value.to_string()).is_err());
        value = serde_json::from_str(&manifest("bad-entry", &[], 100_000, 4)).unwrap();
        value["entrypoint"] = json!("../escape.wasm");
        assert!(parse_manifest(&value.to_string()).is_err());
        value = serde_json::from_str(&manifest("bad-api", &[], 100_000, 4)).unwrap();
        value["apiVersion"] = json!("2");
        assert!(parse_manifest(&value.to_string()).is_err());
    }

    #[test]
    fn sample_bundled_extension_manifest_and_wat_compile_for_real() {
        let manifest_json = include_str!("../../../extensions/playtime-pulse/manifest.json");
        let wat_text = include_str!("../../../extensions/playtime-pulse/extension.wat");
        let parsed = parse_manifest(manifest_json).unwrap();
        assert_eq!(parsed.id, "playtime-pulse");
        assert_eq!(parsed.kind, ExtensionKind::Ui);
        let (service, dir, now) = setup();
        let path = dir.path().join("extension.wat");
        std::fs::write(&path, wat_text).unwrap();
        let view = service.install(manifest_json, &path, now).unwrap();
        service.grant_permission(&view.manifest.id, Capability::LibraryRead, now).unwrap();
        let result = service.run(&view.manifest.id, "{}").unwrap();
        assert_eq!(result.output["widget"], "playtime-pulse");
        assert_eq!(result.output["libraryLinked"], false);
    }
}
