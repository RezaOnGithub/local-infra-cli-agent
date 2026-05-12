//! Generate SSH keys for mounted development-container home volumes, merge them
//! with injected keys, and publish the resulting authorized_keys for the local
//! Git SSH service.

use duct::cmd;
use fixer_upper::*;
use jiff::Timestamp;
use rand::distr::{Alphanumeric, SampleString};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env::{self, VarError};
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::thread::sleep;
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

fn random_key_name() -> String {
    let s = Alphanumeric.sample_string(&mut rand::rng(), 5);
    "forge_key_".to_string() + s.as_str()
}

// NOTE contains XXX that should be filled in with the actual key name.
const SSH_CONFIG: &str = r#"
Host forge.local
    HostName forge.local
    User git
    IdentityFile ~/.ssh/XXX
    StrictHostKeyChecking accept-new
"#;

const DEFAULT_CONTAINER_HOMES_PATH: &str = "/volumes";
const CONTAINER_HOMES_PATH_ENVVAR: &str = "CONTAINER_HOMES_PATH";
const INJECTED_KEYS_ENVVAR: &str = "INJECTED_KEYS";
const DEFAULT_PERSIST_PATH: &str = "/home/git/.ssh/MyConfig.json";
const PERSIST_PATH_ENVVAR: &str = "PERSIST_PATH";
const DEFAULT_VOLUME_LOG_PATH_SUFFIX: &str = ".ssh/MyVolLog.json";
const VOLUME_LOG_PATH_SUFFIX_ENVVAR: &str = "VOLUME_LOG_PATH_SUFFIX";
const DEFAULT_AUTHORIZED_KEYS_PATH: &str = "/home/git/.ssh/authorized_keys";
const AUTHORIZED_KEYS_PATH_ENVVAR: &str = "AUTHORIZED_KEYS_PATH";

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
enum CompletionStatus {
    GeneratedAndExported { when: Timestamp, new_key: Key },
    ReusedAndExported { when: Timestamp, old_key: Key },
}

impl CompletionStatus {
    fn get_when(&self) -> Timestamp {
        match self {
            CompletionStatus::GeneratedAndExported { when, .. } => *when,
            CompletionStatus::ReusedAndExported { when, .. } => *when,
        }
    }

    fn get_key(&self) -> Key {
        match self {
            CompletionStatus::GeneratedAndExported { new_key, .. } => new_key.clone(),
            CompletionStatus::ReusedAndExported { old_key, .. } => old_key.clone(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
struct PerVolumeLog(Vec<CompletionStatus>);

impl PerVolumeLog {
    fn validate(&self) {
        if !self.0.iter().is_sorted_by_key(CompletionStatus::get_when) {
            panic!("Timestamp sequence not monotonic");
        }
    }

    fn add_new_key(&mut self, key: Key) {
        self.0.push(CompletionStatus::GeneratedAndExported {
            when: Timestamp::now(),
            new_key: key,
        });
        sleep(Duration::from_millis(16));
    }

    fn add_old_key(&mut self, key: Key) {
        self.0.push(CompletionStatus::ReusedAndExported {
            when: Timestamp::now(),
            old_key: key,
        });
        sleep(Duration::from_millis(16));
    }
}

// Resident on the Git volume to track what has ever been authorized. Previously persisted keys
// remain authorized even when they are not supplied on the current run.
#[derive(Serialize, Deserialize, PartialEq, Clone)]
struct PersistentConfig(Vec<Key>);

impl PersistentConfig {
    fn from_keys(keys: HashSet<Key>) -> Self {
        PersistentConfig(sorted_keys(keys))
    }

    fn merge_preserving_stale(&self, current: &HashSet<Key>) -> PersistentConfig {
        for key in self.0.iter().filter(|k| !current.contains(k)) {
            eprintln!("Warning: Unsupplied But Previously Persisted Key {}", key);
        }

        let mut merged = current.clone();
        for key in &self.0 {
            merged.insert(key.clone());
        }

        PersistentConfig::from_keys(merged)
    }
}

fn main() {
    let scan_path = path_from_env(CONTAINER_HOMES_PATH_ENVVAR, DEFAULT_CONTAINER_HOMES_PATH);
    if !scan_path.is_dir() {
        panic!("{} is invalid.", CONTAINER_HOMES_PATH_ENVVAR);
    }

    let injected_keys = read_injected_keys();
    let persist_path = path_from_env(PERSIST_PATH_ENVVAR, DEFAULT_PERSIST_PATH);
    warn_if_default_persist_also_exists(&persist_path);

    let existing_persisted_config = fs::read(&persist_path).ok().map(|bs| {
        serde_json::from_slice::<PersistentConfig>(&bs).expect("Persisted file is invalid")
    });

    let mut current_keys: HashSet<Key> = HashSet::new();

    for item in scan_path
        .read_dir()
        .expect("Could not read contents of the scan directory")
    {
        let item = item.expect("Could not read scan directory item");
        if !item.path().is_dir() {
            eprintln!("Non-Directory Item in Scan Directory. Ignoring.");
            continue;
        }

        let potential_log_path = log_path_for_home(item.path().as_path());
        if !log_path_is_usable(&potential_log_path) {
            continue;
        }

        let key = if potential_log_path.is_file() {
            reuse_logged_key(&potential_log_path)
        } else {
            generate_key_for_home(item.path().as_path(), &potential_log_path)
        };

        insert_or_warn(&mut current_keys, key.clone(), "Duplicate Generated Key");
        write_ssh_client_config(item.path().as_path(), &key);
    }

    for key in injected_keys.0.iter() {
        println!("Injected Key {}", key);
        insert_or_warn(&mut current_keys, key.clone(), "Duplicate Injected Key");
    }

    let final_persist = if let Some(persist) = existing_persisted_config {
        persist.merge_preserving_stale(&current_keys)
    } else {
        PersistentConfig::from_keys(current_keys)
    };

    write_json_pretty(&persist_path, &final_persist, "final persist config");

    let authorized_keys_path =
        path_from_env(AUTHORIZED_KEYS_PATH_ENVVAR, DEFAULT_AUTHORIZED_KEYS_PATH);
    write_authorized_keys(&authorized_keys_path, &final_persist.0);
}

fn path_from_env(name: &str, default: &str) -> PathBuf {
    match env::var(name) {
        Ok(path) => PathBuf::from(path),
        Err(VarError::NotPresent) => PathBuf::from(default),
        Err(VarError::NotUnicode(_)) => {
            eprintln!(
                "Warning: {} envvar is not valid unicode, falling back to default path ({})",
                name, default
            );
            PathBuf::from(default)
        }
    }
}

fn read_injected_keys() -> InjectedKeys {
    match env::var(INJECTED_KEYS_ENVVAR) {
        Ok(s) if s.trim().is_empty() => InjectedKeys(HashSet::new()),
        Ok(s) => match serde_json::from_str::<Vec<Key>>(s.as_str()) {
            Ok(v) => InjectedKeys::from_vec(v),
            Err(err) => {
                eprintln!(
                    "Warning: {} was set but could not be parsed as JSON key list: {}",
                    INJECTED_KEYS_ENVVAR, err
                );
                InjectedKeys(HashSet::new())
            }
        },
        Err(VarError::NotPresent) => InjectedKeys(HashSet::new()),
        Err(VarError::NotUnicode(_)) => {
            eprintln!(
                "Warning: {} envvar is not valid unicode; ignoring injected keys",
                INJECTED_KEYS_ENVVAR
            );
            InjectedKeys(HashSet::new())
        }
    }
}

fn warn_if_default_persist_also_exists(persist_path: &Path) {
    let default_path = PathBuf::from(DEFAULT_PERSIST_PATH);
    if persist_path != default_path && default_path.is_file() {
        eprintln!(
            "Warning: Existing persisted config on its default path {}",
            DEFAULT_PERSIST_PATH
        );
    }
}

fn log_path_for_home(base: &Path) -> PathBuf {
    let suffix = env::var(VOLUME_LOG_PATH_SUFFIX_ENVVAR)
        .unwrap_or_else(|_| DEFAULT_VOLUME_LOG_PATH_SUFFIX.to_string());
    base.join(suffix)
}

fn log_path_is_usable(log_path: &Path) -> bool {
    match log_path.try_exists() {
        Ok(true) if !log_path.is_file() => {
            eprintln!(
                "{:?} should've been a file but it isn't. Ignoring.",
                log_path
            );
            false
        }
        Ok(_) => true,
        Err(_) => {
            eprintln!("Could not read {:?}. Ignoring.", log_path);
            false
        }
    }
}

fn reuse_logged_key(log_path: &Path) -> Key {
    let mut log = serde_json::from_slice::<PerVolumeLog>(
        fs::read(log_path)
            .expect("Unexpected error reading log file")
            .as_slice(),
    )
    .expect("Log file exists but is malformed.");
    log.validate();

    let latest_key = log
        .0
        .last()
        .expect("Log file exists but it shouldn't have been empty")
        .get_key();

    log.add_old_key(latest_key.clone());
    write_json(log_path, &log, "volume log");
    latest_key
}

fn generate_key_for_home(home: &Path, log_path: &Path) -> Key {
    let name = random_key_name();
    let metadata = [
        "key_fixer_upper".to_string(),
        "local_git_forge".to_string(),
        home.file_name().unwrap().to_string_lossy().to_string(),
        // TODO due to how the code got refactored, there is no easy way to know the name we generated now
        // For now we rely on this metadata field, and rely on the fact that metadata is space-separated.
        // When making changes, be ware of the client SSH config that keeps getting overwritten
        name.clone(),
    ];
    let metadata_comment = metadata.join(" ");
    let key_path = home.join(".ssh").join(name.as_str());

    ensure_parent_dir(&key_path, "private key");
    set_private_ssh_dir_mode(key_path.parent().unwrap());

    cmd!(
        "ssh-keygen",
        "-C",
        metadata_comment.as_str(),
        "-f",
        key_path.to_str().unwrap(),
        "-N",
        ""
    )
    .run()
    .unwrap();

    let pubkey_path =
        PathBuf::from_str((key_path.to_string_lossy().to_string() + ".pub").as_str()).unwrap();
    if !pubkey_path.is_file() {
        panic!("I generated the public key but I seem to have lost it!");
    }

    let new_key = Key::from(fs::read_to_string(pubkey_path).unwrap().as_str());
    let mut new_log = PerVolumeLog(vec![]);
    new_log.add_new_key(new_key.clone());
    write_json(log_path, &new_log, "new volume log");
    new_key
}

fn write_ssh_client_config(home: &Path, key: &Key) {
    let Some(key_name) = key.metadata.last() else {
        eprintln!(
            "Unable to infer key filename for SSH client config from {}",
            key
        );
        return;
    };

    let ssh_config_path = home.join(".ssh").join("config");
    if ssh_config_path.is_file() {
        eprintln!(
            "SSH Client Config for {} already exists so it remains untouched (but may need manual intervention)",
            home.to_string_lossy().to_string().as_str()
        );
        return;
    }
    ensure_parent_dir(&ssh_config_path, "SSH client config");
    set_private_ssh_dir_mode(ssh_config_path.parent().unwrap());

    fs::write(
        ssh_config_path.as_path(),
        SSH_CONFIG.replace("XXX", key_name).as_str(),
    )
    .unwrap_or_else(|_| eprintln!("Unable to modify SSH client config"));
}

fn write_authorized_keys(path: &Path, keys: &[Key]) {
    ensure_parent_dir(path, "authorized_keys");
    fs::write(path, authorized_keys_content(keys)).expect("Unable to write authorized_keys");
    set_file_mode(path, 0o600);
}

fn authorized_keys_content(keys: &[Key]) -> String {
    keys.iter()
        .map(|k| format!("{} {}\n", k.algo.as_str(), k.bin.as_str()))
        .collect::<String>()
}

fn write_json_pretty<T: Serialize>(path: &Path, value: &T, description: &str) {
    ensure_parent_dir(path, description);
    fs::write(
        path,
        serde_json::to_string_pretty(value)
            .expect("Unable to serialize JSON")
            .as_str(),
    )
    .unwrap_or_else(|_| panic!("Unable to write {}", description));
}

fn write_json<T: Serialize>(path: &Path, value: &T, description: &str) {
    ensure_parent_dir(path, description);
    fs::write(
        path,
        serde_json::to_string(value)
            .expect("Unable to serialize JSON")
            .as_str(),
    )
    .unwrap_or_else(|_| panic!("Unable to write {}", description));
}

fn ensure_parent_dir(path: &Path, description: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .unwrap_or_else(|_| panic!("Unable to create parent directory for {}", description));
    }
}

fn insert_or_warn(keys: &mut HashSet<Key>, key: Key, warning: &str) {
    if !keys.insert(key.clone()) {
        eprintln!("Warning: {} {}", warning, key);
    }
}

fn sorted_keys(keys: HashSet<Key>) -> Vec<Key> {
    let mut keys = keys.into_iter().collect::<Vec<_>>();
    keys.sort_by(|a, b| {
        a.algo
            .cmp(&b.algo)
            .then_with(|| a.bin.cmp(&b.bin))
            .then_with(|| a.metadata.cmp(&b.metadata))
    });
    keys
}

fn set_private_ssh_dir_mode(path: &Path) {
    set_file_mode(path, 0o700);
}

#[cfg(unix)]
fn set_file_mode(path: &Path, mode: u32) {
    let mut permissions = fs::metadata(path)
        .unwrap_or_else(|_| panic!("Unable to inspect permissions for {:?}", path))
        .permissions();
    permissions.set_mode(mode);
    fs::set_permissions(path, permissions)
        .unwrap_or_else(|_| panic!("Unable to set permissions for {:?}", path));
}

#[cfg(not(unix))]
fn set_file_mode(_path: &Path, _mode: u32) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistent_config_preserves_stale_keys() {
        let stale = Key::from("ssh-rsa AAAA stale");
        let current = Key::from("ssh-ed25519 BBBB current");
        let persisted = PersistentConfig(vec![stale.clone()]);
        let current_set = HashSet::from([current.clone()]);

        let merged = persisted.merge_preserving_stale(&current_set);

        assert_eq!(merged.0.len(), 2);
        assert!(merged.0.contains(&stale));
        assert!(merged.0.contains(&current));
    }

    #[test]
    fn authorized_keys_content_omits_metadata() {
        let keys = vec![Key::from("ssh-rsa AAAA descriptive metadata")];

        assert_eq!(authorized_keys_content(&keys), "ssh-rsa AAAA\n");
    }
}
