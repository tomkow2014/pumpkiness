use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    time::Instant,
};

use serde::{Deserialize, Serialize};

use crate::{economy::Account, location::Location, teleport::Teleports};

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub economy: EconomyConfig,
    pub teleports: TeleportConfig,
    pub activity: ActivityConfig,
    pub messages: MessageConfig,
    pub vanish: VanishConfig,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(default)]
pub struct VanishConfig {
    pub join_vanished: bool,
    pub chat: bool,
    pub interactions: bool,
    pub silent_chests: bool,
}

impl Default for VanishConfig {
    fn default() -> Self {
        Self {
            join_vanished: false,
            chat: false,
            interactions: false,
            silent_chests: true,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct EconomyConfig {
    pub starting_balance: u64,
}

impl Default for EconomyConfig {
    fn default() -> Self {
        Self {
            starting_balance: 100,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct TeleportConfig {
    pub home_limit: usize,
    pub request_timeout_seconds: u32,
    pub warmup_seconds: u32,
    pub cooldown_seconds: u32,
    pub darkness: bool,
    pub particles: bool,
    pub sound: bool,
}

impl Default for TeleportConfig {
    fn default() -> Self {
        Self {
            home_limit: 3,
            request_timeout_seconds: 60,
            warmup_seconds: 5,
            cooldown_seconds: 5,
            darkness: true,
            particles: true,
            sound: true,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct ActivityConfig {
    pub afk_timeout_seconds: u32,
}

impl Default for ActivityConfig {
    fn default() -> Self {
        Self {
            afk_timeout_seconds: 300,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct MessageConfig {
    pub route_private_message_aliases: bool,
    pub private_message_action_bar: bool,
    pub private_message_sound: bool,
    pub motd: Vec<String>,
    pub rules: Vec<String>,
}

impl Default for MessageConfig {
    fn default() -> Self {
        Self {
            route_private_message_aliases: true,
            private_message_action_bar: true,
            private_message_sound: true,
            motd: vec!["Welcome! Use /rules to see the server rules.".into()],
            rules: vec!["Respect other players and their builds.".into()],
        }
    }
}

impl Config {
    fn load(path: &Path) -> Result<Self, String> {
        use serde_yaml_ng::{Mapping, Value};

        let original = read_bytes(path)?;
        let mut migrate = false;
        let config = if let Some(bytes) = &original {
            let parse_error = |error| format!("Could not parse {}: {error}", path.display());
            let mut yaml: Mapping = serde_yaml_ng::from_slice(bytes).map_err(parse_error)?;
            for (section, legacy) in [
                ("economy", "starting_balance"),
                ("teleports", "home_limit"),
                ("teleports", "request_timeout_seconds"),
                ("teleports", "teleport_warmup_seconds"),
                ("teleports", "teleport_cooldown_seconds"),
                ("activity", "afk_timeout_seconds"),
                ("messages", "route_private_message_aliases"),
                ("messages", "motd"),
                ("messages", "rules"),
            ] {
                if let Some(value) = yaml.remove(legacy) {
                    let group = yaml
                        .entry(section.into())
                        .or_insert_with(|| Value::Mapping(Mapping::new()));
                    let fields = group
                        .as_mapping_mut()
                        .ok_or_else(|| format!("{section} must be a settings group"))?;
                    let key = legacy.strip_prefix("teleport_").unwrap_or(legacy);
                    fields.entry(key.into()).or_insert(value);
                    migrate = true;
                }
            }
            serde_yaml_ng::from_value(Value::Mapping(yaml)).map_err(parse_error)?
        } else {
            Self::default()
        };
        if config.economy.starting_balance > u64::MAX / 100 {
            return Err("economy.starting_balance is too large to store in cents".into());
        }
        if config.teleports.request_timeout_seconds == 0 {
            return Err("teleports.request_timeout_seconds must be greater than zero".into());
        }
        if original.is_none() || migrate {
            let encoded = serde_yaml_ng::to_string(&config)
                .map_err(|error| format!("Could not encode {}: {error}", path.display()))?;
            if let Some(bytes) = original {
                let backup = path.with_extension("yml.bak");
                if read_bytes(&backup)?.is_none() {
                    write_atomic(&backup, &bytes)?;
                }
            }
            write_atomic(path, encoded.as_bytes())?;
        }
        Ok(config)
    }
}

#[test]
fn migrate_flat_settings_once_after_validation() {
    let dir = std::env::temp_dir().join(format!("pumpkiness-config-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("config.yml");
    let backup = dir.join("config.yml.bak");
    let invalid = "request_timeout_seconds: 0\n";
    fs::write(&path, invalid).unwrap();
    assert!(Config::load(&path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
    assert!(!backup.exists());

    let old = "\
# custom settings
starting_balance: 7
home_limit: 4
teleport_warmup_seconds: 5
teleport_cooldown_seconds: 12
teleports: {home_limit: 8}
afk_timeout_seconds: 0
route_private_message_aliases: false
motd: []
rules: [Welcome]
";
    fs::write(&path, old).unwrap();
    Config::load(&path).unwrap();
    let grouped = fs::read_to_string(&path).unwrap();
    assert!(grouped.contains("teleports:\n  home_limit: 8"));
    let config = Config::load(&path).unwrap();
    assert_eq!(config.economy.starting_balance, 7);
    assert_eq!(config.teleports.request_timeout_seconds, 60);
    assert_eq!(config.teleports.warmup_seconds, 5);
    assert_eq!(config.teleports.cooldown_seconds, 12);
    assert_eq!(config.activity.afk_timeout_seconds, 0);
    assert!(!config.messages.route_private_message_aliases);
    assert!(config.messages.motd.is_empty());
    assert_eq!(config.messages.rules, ["Welcome"]);
    assert_eq!(fs::read_to_string(&backup).unwrap(), old);
    assert_eq!(fs::read_to_string(&path).unwrap(), grouped);
    fs::remove_dir_all(dir).unwrap();
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Saved {
    pub last_seen: BTreeMap<String, LastSeen>,
    pub accounts: BTreeMap<String, Account>,
    pub homes: BTreeMap<String, BTreeMap<String, Location>>,
    pub warps: BTreeMap<String, Location>,
    pub spawn: Option<Location>,
    pub ignored: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct LastSeen {
    pub name: String,
    pub logout: u64,
}

pub struct Request {
    pub bring_here: bool,
    pub expires_at: Instant,
}

pub struct State {
    pub config: Config,
    pub saved: Saved,
    pub back: BTreeMap<String, Location>,
    pub replies: BTreeMap<String, String>,
    pub requests: BTreeMap<(String, String), Request>,
    pub vanished: BTreeMap<String, crate::extras::BeforeVanish>,
    pub spies: BTreeSet<String>,
    pub activity: BTreeMap<String, crate::tools::Activity>,
    pub inspections: BTreeMap<String, crate::inspect::View>,
    pub teleports: Teleports,
    path: PathBuf,
}

impl State {
    pub fn load(directory: &Path) -> Result<Self, String> {
        let config = Config::load(&directory.join("config.yml"))?;
        let path = directory.join("locations-and-players.json");
        let saved = read_json(&path)?.unwrap_or_default();
        // Verify write access before registering commands, even with an existing config.
        write_json(&path, &saved)?;

        Ok(Self {
            config,
            saved,
            back: BTreeMap::new(),
            replies: BTreeMap::new(),
            requests: BTreeMap::new(),
            vanished: BTreeMap::new(),
            spies: BTreeSet::new(),
            activity: BTreeMap::new(),
            inspections: BTreeMap::new(),
            teleports: Teleports::default(),
            path,
        })
    }

    pub fn update<T>(
        &mut self,
        change: impl FnOnce(&mut Saved) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut saved = self.saved.clone();
        let result = change(&mut saved)?;
        write_json(&self.path, &saved).map_err(|error| {
            #[cfg(not(test))]
            pumpkin_plugin_api::logging::log(pumpkin_plugin_api::logging::LogLevel::Error, &error);
            #[cfg(test)]
            eprintln!("{error}");
            "Could not save changes. Please ask an operator for help.".to_string()
        })?;
        self.saved = saved;
        Ok(result)
    }

    pub fn expire_requests(&mut self) {
        let now = Instant::now();
        self.requests.retain(|_, request| request.expires_at > now);
    }

    pub fn cancel_requests(&mut self, id: &str) -> Vec<String> {
        let mut targets = Vec::new();
        self.requests.retain(|(from, to), _| {
            if from == id {
                targets.push(to.clone());
            }
            from != id
        });
        targets
    }

    pub fn disconnect(&mut self, id: &str) {
        self.vanished.remove(id);
        self.spies.remove(id);
        self.activity.remove(id);
        self.inspections
            .retain(|viewer, view| viewer != id && view.target != id);
        self.requests.retain(|(from, to), _| from != id && to != id);
        self.replies.remove(id);
        self.replies.retain(|_, target| target != id);
        self.back.remove(id);
    }
}

fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Could not read {}: {error}", path.display())),
    }
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>, String> {
    read_bytes(path)?
        .map(|bytes| {
            serde_json::from_slice(&bytes)
                .map_err(|error| format!("Could not parse {}: {error}", path.display()))
        })
        .transpose()
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let mut encoded = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("Could not encode {}: {error}", path.display()))?;
    encoded.push(b'\n');
    write_atomic(path, &encoded)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let temporary = path.with_extension("tmp");
    let save = || -> io::Result<()> {
        let mut file = File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    };
    save().map_err(|error| format!("Could not save {}: {error}", path.display()))
}
