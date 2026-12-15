use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    time::Instant,
};

use serde::{Deserialize, Serialize};

use crate::{economy::Account, location::Location, teleport::Teleports};

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub starting_balance: u64,
    pub home_limit: usize,
    pub request_timeout_seconds: u32,
    pub afk_timeout_seconds: u32,
    pub teleport_warmup_seconds: u32,
    pub teleport_cooldown_seconds: u32,
    pub route_private_message_aliases: bool,
    pub motd: Vec<String>,
    pub rules: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            starting_balance: 100,
            home_limit: 3,
            request_timeout_seconds: 60,
            afk_timeout_seconds: 300,
            teleport_warmup_seconds: 0,
            teleport_cooldown_seconds: 0,
            route_private_message_aliases: true,
            motd: vec!["Welcome! Use /rules to see the server rules.".into()],
            rules: vec!["Respect other players and their builds.".into()],
        }
    }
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
        let config_path = directory.join("config.yml");
        let config: Config = match read_bytes(&config_path)? {
            Some(bytes) => serde_yaml_ng::from_slice(&bytes)
                .map_err(|error| format!("Could not parse {}: {error}", config_path.display()))?,
            None => {
                let config = Config::default();
                let encoded = serde_yaml_ng::to_string(&config).map_err(|error| {
                    format!("Could not encode {}: {error}", config_path.display())
                })?;
                write_atomic(&config_path, encoded.as_bytes())?;
                config
            }
        };
        if config.starting_balance > u64::MAX / 100 {
            return Err("starting_balance is too large to store in cents".into());
        }
        if config.request_timeout_seconds == 0 {
            return Err("request_timeout_seconds must be greater than zero".into());
        }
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
