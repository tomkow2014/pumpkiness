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
    #[serde(default = "default_locale")]
    pub locale: String,
    #[serde(default = "default_timezone")]
    pub timezone: String,
    pub economy: EconomyConfig,
    pub teleports: TeleportConfig,
    pub activity: ActivityConfig,
    pub messages: MessageConfig,
    pub vanish: VanishConfig,
    pub announcements: crate::chat::Announcements,
    pub chat: crate::chat::ChatConfig,
    #[serde(default = "crate::locale::colors")]
    pub colors: crate::locale::Colors,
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
    pub reply_to_outgoing: bool,
    pub muted_private_messages: crate::moderation::mute::PrivateMessages,
    pub private_message_action_bar: bool,
    pub private_message_sound: bool,
    #[serde(skip)]
    pub motd: Vec<String>,
    #[serde(skip)]
    pub rules: Vec<String>,
}

impl Default for MessageConfig {
    fn default() -> Self {
        Self {
            route_private_message_aliases: true,
            reply_to_outgoing: false,
            muted_private_messages: Default::default(),
            private_message_action_bar: true,
            private_message_sound: true,
            motd: Vec::new(),
            rules: Vec::new(),
        }
    }
}

fn default_timezone() -> String {
    "auto".into()
}

fn default_locale() -> String {
    "en_US".into()
}

impl Config {
    fn load(path: &Path) -> Result<Self, String> {
        Self::parse(path, read_bytes(path)?)
    }

    fn import_yaml(yaml_path: &Path, bytes: &[u8]) -> Result<(Self, toml::Value), String> {
        use serde_yaml_ng::{Mapping, Value};
        let mut legacy = Value::Mapping(Mapping::new());
        let parse_error = |error| format!("Could not parse {}: {error}", yaml_path.display());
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
            }
        }
        for (group, keys) in [
            ("messages", &["motd", "rules"][..]),
            ("announcements", &["join", "leave", "first_join"][..]),
        ] {
            if let Some(fields) = yaml.get_mut(group).and_then(Value::as_mapping_mut) {
                for &key in keys {
                    if let Some(value) = fields.remove(key) {
                        if group == "messages" {
                            legacy[key] = value;
                        } else {
                            legacy[group][key] = value;
                        }
                    }
                }
            }
        }
        let config = serde_yaml_ng::from_value(Value::Mapping(yaml)).map_err(parse_error)?;
        let legacy = toml::Value::try_from(legacy).map_err(|e| e.to_string())?;
        Ok((config, legacy))
    }

    fn parse(path: &Path, original: Option<Vec<u8>>) -> Result<Self, String> {
        let yaml_path = path.with_extension("yml");
        let (mut config, legacy) = if let Some(bytes) = &original {
            if bytes.iter().all(u8::is_ascii_whitespace) {
                return Err("config.toml is empty".into());
            }
            let config = toml::from_slice(bytes)
                .map_err(|e| format!("Could not parse {}: {e}", path.display()))?;
            (config, toml::Value::Table(Default::default()))
        } else if let Some(bytes) = read_bytes(&yaml_path)? {
            Self::import_yaml(&yaml_path, &bytes)?
        } else {
            (
                Self {
                    locale: default_locale(),
                    timezone: default_timezone(),
                    colors: crate::locale::colors(),
                    ..Self::default()
                },
                toml::Value::Table(Default::default()),
            )
        };
        config.chat.validate()?;
        if config.economy.starting_balance > u64::MAX / 100 {
            return Err("economy.starting_balance is too large to store in cents".into());
        }
        if config.teleports.request_timeout_seconds == 0 {
            return Err("teleports.request_timeout_seconds must be greater than zero".into());
        }
        let catalog =
            crate::locale::load(path.parent().unwrap_or(Path::new(".")), &mut config, legacy)?;
        if original.is_none() {
            let encoded = toml::to_string_pretty(&config)
                .map_err(|error| format!("Could not encode {}: {error}", path.display()))?;
            let encoded = format!(
                "# Edit locales/<locale>.toml for messages, rules, MOTD and announcements.\n# Use /pess reload after editing.\n{encoded}"
            );
            let encoded = encoded.replacen(
                "\ntimezone = ",
                "\n# Set the time zone here (e.g. \"Europe/Warsaw\" or \"UTC+1\") or use /timezone.\ntimezone = ",
                1,
            );
            let encoded = encoded.replacen(
                "\n[chat]\n",
                concat!(
                    "\n# Before enabling, set format = \"{MESSAGE}\" under [chat] in pumpkin.toml to avoid duplicate names.\n",
                    "# Restore Pumpkin's original format when disabling this or removing PumpkinEss.\n",
                    "[chat]\n",
                ),
                1,
            );
            let encoded = encoded.replacen(
                "\n[messages]\n",
                concat!(
                    "\n",
                    "[messages]\n",
                    "# true: Send players' /msg, /tell and /w through PumpkinEss /emsg.\n",
                    "# This enables /reply, /ignore and Social Spy for those messages.\n",
                    "# false: Let Pumpkin handle those commands. /emsg still works.\n",
                ),
                1,
            );
            let encoded = encoded.replacen(
                "\nreply_to_outgoing = ",
                "\n# /reply and /r target the last person who messaged you. Set to true to include messages you send.\nreply_to_outgoing = ",
                1,
            );
            let encoded = encoded.replacen(
                "\nmuted_private_messages = ",
                "\n# Private messages while muted: blocked, replies_only (/reply and /r), or allowed.\nmuted_private_messages = ",
                1,
            );
            let encoded = encoded.replacen("\n[announcements]\n",concat!(
                "\n",
                "[announcements]\n",
                "# true: Use the join, leave and first_join messages from the active locale file.\n",
                "# false: Keep Pumpkin's normal join and leave messages, with no first-join welcome.\n",
            ),1);
            let encoded = encoded.replacen(
                "\n[colors]\n",
                concat!(
                    "\n",
                    "# Each color name is a tag in the locale file. For example, <teleport> uses\n",
                    "# the teleport color below. Quote hex values such as '#85C7C1'.\n",
                    "[colors]\n",
                ),
                1,
            );
            write_atomic(path, encoded.as_bytes())?;
        }
        catalog.activate();
        Ok(config)
    }
}

#[test]
fn reload_preserves_sessions_and_last_valid_settings() {
    let dir = std::env::temp_dir().join(format!("pumpkiness-reload-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("config.toml");
    let mut state = State::load(&dir).unwrap();
    let start = Instant::now();
    state.sessions.insert("alex".into(), start);
    fs::write(&path, "teleports.warmup_seconds = 0").unwrap();
    state.reload_config().unwrap();
    for bad in [
        "",
        "timezone = 'Unknown/Nowhere'",
        "messages.muted_private_messages = 'invalid'",
        "chat = [",
        "teleports.request_timeout_seconds = 0",
    ] {
        fs::write(&path, bad).unwrap();
        assert!(state.reload_config().is_err());
        assert_eq!(state.config.teleports.warmup_seconds, 0);
    }
    fs::remove_file(&path).unwrap();
    assert!(state.reload_config().is_err());
    assert_eq!(state.config.teleports.warmup_seconds, 0);
    assert_eq!(state.sessions["alex"], start);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn generated_config_explains_routing_and_announcements_and_ends_with_colors() {
    let dir = std::env::temp_dir().join(format!("pumpkiness-chat-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("config.toml");
    Config::load(&path).unwrap();
    let generated = fs::read_to_string(&path).unwrap();
    let (before, chat) = generated.split_once("\n[chat]\n").unwrap();
    assert!(before.contains(
        r#"# Set the time zone here (e.g. "Europe/Warsaw" or "UTC+1") or use /timezone."#
    ));
    assert!(before.contains("timezone = \"auto\""));
    assert!(before.contains("\n[vanish]\n"));
    assert!(before.contains("format = \"{MESSAGE}\" under [chat] in pumpkin.toml"));
    assert!(before.contains("/msg, /tell and /w through PumpkinEss /emsg"));
    assert!(before.contains("# false: Let Pumpkin handle those commands. /emsg still works.\nroute_private_message_aliases = true"));
    assert!(before.contains("reply_to_outgoing = false"));
    assert!(before.contains("muted_private_messages = \"blocked\""));
    assert!(before.contains("join, leave and first_join messages from the active locale file"));
    assert!(before.contains("no first-join welcome.\nenabled = false"));
    let (_, colors) = chat.split_once("\n[colors]\n").unwrap();
    assert!(colors.contains("highlight ="));
    assert!(colors.lines().all(|line| !line.starts_with('[')));
    assert!(!Config::load(&path).unwrap().chat.enabled);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn migrate_flat_settings_once_after_validation() {
    let dir = std::env::temp_dir().join(format!("pumpkiness-config-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("config.toml");
    let backup = dir.join("config.yml");
    let invalid = "request_timeout_seconds: 0\n";
    fs::write(&backup, invalid).unwrap();
    assert!(Config::load(&path).is_err());
    assert_eq!(fs::read_to_string(&backup).unwrap(), invalid);
    assert!(!path.exists());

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
    fs::write(&backup, old).unwrap();
    Config::load(&path).unwrap();
    let grouped = fs::read_to_string(&path).unwrap();
    assert!(grouped.contains("[teleports]\nhome_limit = 8"));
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
    #[serde(default)]
    pub mutes: BTreeMap<String, crate::moderation::mute::Mute>,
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
    pub playtime_seconds: Option<u64>,
    pub location: Option<String>,
    pub mode: Option<String>,
}

pub struct Request {
    pub bring_here: bool,
    pub expires_at: Instant,
}

pub struct State {
    pub config: Config,
    pub saved: Saved,
    pub ip_links: crate::moderation::IpLinks,
    pub back: BTreeMap<String, Location>,
    pub replies: BTreeMap<String, String>,
    pub last_senders: BTreeMap<String, String>,
    pub requests: BTreeMap<(String, String), Request>,
    pub vanished: BTreeMap<String, crate::extras::BeforeVanish>,
    pub spies: BTreeSet<String>,
    pub sessions: BTreeMap<String, Instant>,
    pub activity: BTreeMap<String, crate::tools::Activity>,
    pub inspections: BTreeMap<String, crate::inspect::View>,
    pub teleports: Teleports,
    path: PathBuf,
}

// Change only the value span so comments and unrelated edits survive.
fn edit_timezone(mut input: String, name: &str) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Settings {
        timezone: Option<toml::Spanned<String>>,
    }
    if input.trim().is_empty() {
        return Err("config.toml is empty".into());
    }
    let settings: Settings = toml::from_str(&input).map_err(|e| e.to_string())?;
    let quoted = toml::Value::String(name.into()).to_string();
    if let Some(value) = settings.timezone {
        input.replace_range(value.span(), &quoted);
    } else {
        input.insert_str(0, &format!("timezone = {quoted}\n"));
    }
    Ok(input)
}

#[test]
fn timezone_edit_preserves_comments() {
    let original = "# custom\ntimezone = 'Europe/Warsaw' # note\n[chat]\nenabled = false\n";
    assert_eq!(
        edit_timezone(original.into(), "UTC+4").unwrap(),
        original.replace("'Europe/Warsaw'", "\"UTC+4\"")
    );
    assert_eq!(
        edit_timezone("[chat]\n".into(), "UTC").unwrap(),
        "timezone = \"UTC\"\n[chat]\n"
    );
    assert!(edit_timezone("[broken".into(), "UTC").is_err());
}

impl State {
    pub fn load(directory: &Path) -> Result<Self, String> {
        let config = Config::load(&directory.join("config.toml"))?;
        let path = directory.join("locations-and-players.json");
        let mut saved: Saved = read_json(&path)?.unwrap_or_default();
        let now = jiff::Timestamp::now().as_second();
        saved.mutes.retain(|_, mute| mute.active(now));
        // Verify write access before registering commands, even with an existing config.
        write_json(&path, &saved)?;

        Ok(Self {
            config,
            saved,
            ip_links: read_json(&directory.join("ip-ban-links.json"))?.unwrap_or_default(),
            back: BTreeMap::new(),
            replies: BTreeMap::new(),
            last_senders: BTreeMap::new(),
            requests: BTreeMap::new(),
            vanished: BTreeMap::new(),
            spies: BTreeSet::new(),
            sessions: BTreeMap::new(),
            activity: BTreeMap::new(),
            inspections: BTreeMap::new(),
            teleports: Teleports::default(),
            path,
        })
    }

    pub fn save_ip_links(&self) -> Result<(), String> {
        write_json(
            &self.path.with_file_name("ip-ban-links.json"),
            &self.ip_links,
        )
    }

    pub fn save_timezone(&mut self, name: &str, zone: jiff::tz::TimeZone) -> Result<(), String> {
        let path = self.path.with_file_name("config.toml");
        let input = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let updated = edit_timezone(input, name)?;
        write_atomic(&path, updated.as_bytes())?;
        self.config.timezone = name.into();
        crate::locale::set_timezone(zone);
        Ok(())
    }

    pub fn reload_config(&mut self) -> Result<(), String> {
        let path = self.path.with_file_name("config.toml");
        let bytes = read_bytes(&path)?.ok_or("config.toml is missing")?;
        self.config = Config::parse(&path, Some(bytes))?;
        Ok(())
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
            tr!("general.save_failed")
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
        self.last_senders.remove(id);
        self.last_senders.retain(|_, sender| sender != id);
        self.replies.remove(id);
        self.replies.retain(|_, target| target != id);
        self.back.remove(id);
    }
}

pub(crate) fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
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

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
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
