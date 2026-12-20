//! One server-wide locale per plugin instance. Never hold the catalog lock across host calls.
use crate::state::{Config, read_bytes, write_atomic};
use jiff::tz::TimeZone;
use pumpkin_plugin_api::{common::RgbColor, text::TextComponent};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{LazyLock, RwLock},
};
use toml::{Table, Value};

macro_rules! tr {
    ($key:expr $(, $name:ident = $value:expr)* $(,)?) => {
        crate::locale::translate($key, &[$((stringify!($name), &($value).to_string())),*])
    };
}

macro_rules! msg {
    ($($args:tt)*) => { crate::notice(&tr!($($args)*)) };
}

pub type Colors = BTreeMap<String, String>;
pub fn colors() -> Colors {
    [
        ("primary", "#AAAAAA"),
        ("highlight", "#D8C092"),
        ("success", "#97C19E"),
        ("error", "#D98B8B"),
        ("home", "#94BDDE"),
        ("warp", "#B8A6DB"),
        ("teleport", "#85C7C1"),
        ("economy", "#97C19E"),
        ("message", "#D59EBA"),
    ]
    .into_iter()
    .map(|(k, v)| (k.into(), v.into()))
    .collect()
}

fn rgb(hex: &str) -> Option<RgbColor> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(digits, 16).ok()?;
    Some(RgbColor {
        r: (n >> 16) as u8,
        g: (n >> 8) as u8,
        b: n as u8,
    })
}

fn push_hex(out: &mut String, hex: &str) {
    out.push_str("§x");
    for c in hex[1..].chars() {
        out.push('§');
        out.push(c);
    }
}

// Compile trusted template styling before substituting any player-provided text.
fn style(input: &str, colors: &Colors) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(ch) = rest.chars().next() {
        rest = &rest[ch.len_utf8()..];
        if ch == '<'
            && let Some((tag, tail)) = rest.split_once('>')
        {
            if let Some(hex) = colors.get(tag) {
                push_hex(&mut out, hex);
                rest = tail;
                continue;
            }
            let code = match tag {
                "bold" => Some('l'),
                "italic" => Some('o'),
                "underline" => Some('n'),
                "strikethrough" => Some('m'),
                "reset" => Some('r'),
                "obfuscated" => Some('k'),
                _ => None,
            };
            if let Some(code) = code {
                out.push('§');
                out.push(code);
                rest = tail;
                continue;
            }
        }
        if ch == '&' {
            if let Some(hex) = rest.get(..7).filter(|s| rgb(s).is_some()) {
                push_hex(&mut out, hex);
                rest = &rest[7..];
                continue;
            }
            if let Some(code) = rest.chars().next().map(|c| c.to_ascii_lowercase()) {
                match code {
                    '&' => out.push('&'),
                    '0'..='9' | 'a'..='f' | 'k'..='o' | 'r' => {
                        out.push('§');
                        out.push(code);
                    }
                    _ => {
                        out.push('&');
                        continue;
                    }
                }
                rest = &rest[1..];
                continue;
            }
        }
        out.push(ch);
    }
    out
}

pub fn styled(input: &str) -> String {
    style(input, &ACTIVE.read().unwrap().colors)
}

pub fn component(color: &str, value: &str) -> TextComponent {
    let hex = ACTIVE.read().unwrap().colors[color].clone();
    if !value.contains('§') {
        return TextComponent::text(value).color_rgb(rgb(&hex).unwrap());
    }
    let mut line = String::new();
    push_hex(&mut line, &hex);
    line.push_str(value);
    TextComponent::from_legacy_string(&line)
}

#[derive(serde::Deserialize, serde::Serialize)]
struct File {
    motd: Vec<String>,
    rules: Vec<String>,
    #[serde(flatten)]
    groups: BTreeMap<String, BTreeMap<String, String>>,
}

const ENGLISH: &str = include_str!("../locales/en_US.toml");

fn english() -> File {
    let mut file: File = toml::from_str(ENGLISH).expect("built-in locale");
    file.groups
        .insert("help".into(), crate::commands::descriptions());
    file.groups
        .insert("syntax".into(), crate::commands::syntax());
    file
}

pub struct Catalog {
    timezone: Option<TimeZone>,
    colors: Colors,
    messages: BTreeMap<String, String>,
}

static ACTIVE: LazyLock<RwLock<Catalog>> =
    LazyLock::new(|| RwLock::new(Catalog::new(english(), colors(), None)));

impl Catalog {
    fn new(file: File, colors: Colors, timezone: Option<TimeZone>) -> Self {
        let mut messages = BTreeMap::new();
        for (group, entries) in file.groups {
            for (key, value) in entries {
                // Usage strings contain literal placeholders such as <message>.
                let text = if group == "syntax" {
                    value
                } else {
                    style(&value, &colors)
                };
                messages.insert(format!("{group}.{key}"), text);
            }
        }
        Self {
            messages,
            colors,
            timezone,
        }
    }

    pub fn activate(self) {
        *ACTIVE.write().unwrap() = self;
    }
}

pub fn translate(key: &str, args: &[(&str, &str)]) -> String {
    let catalog = ACTIVE.read().unwrap();
    let Some(template) = catalog.messages.get(key) else {
        return key.into();
    };
    substitute(template, args)
}

fn substitute(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        if let Some((key, tail)) = after.split_once('}')
            && let Some((_, value)) = args.iter().find(|(name, _)| *name == key)
        {
            out.push_str(value);
            rest = tail;
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn merge(current: &mut Value, defaults: &Value) -> bool {
    let (Some(map), Some(base)) = (current.as_table_mut(), defaults.as_table()) else {
        return false;
    };
    let mut changed = false;
    for (key, value) in base {
        if let Some(entry) = map.get_mut(key) {
            changed |= merge(entry, value);
        } else {
            map.insert(key.clone(), value.clone());
            changed = true;
        }
    }
    changed
}

pub fn timezone() -> Option<TimeZone> {
    ACTIVE.read().unwrap().timezone.clone()
}

pub fn set_timezone(zone: TimeZone) {
    ACTIVE.write().unwrap().timezone = Some(zone);
}

fn resolve_timezone(name: &str) -> Result<Option<TimeZone>, String> {
    if name == "auto" || name.is_empty() {
        return Ok(std::env::var("TZ")
            .ok()
            .and_then(|zone| TimeZone::get(&zone).ok()));
    }
    if let Some(zone) = crate::timezone::fixed(name) {
        return Ok(Some(zone));
    }
    TimeZone::get(name).map(Some).map_err(|_| {
        format!("Unknown timezone {name:?}. Use UTC+4, an IANA name like Europe/Warsaw, or auto.")
    })
}

pub fn load(dir: &Path, config: &mut Config, legacy: Value) -> Result<Catalog, String> {
    let timezone = resolve_timezone(&config.timezone)?;
    let name = &config.locale;
    if name.is_empty()
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err("Use a locale name like en_US".into());
    }
    for (key, value) in colors() {
        config.colors.entry(key).or_insert(value);
    }
    for (key, value) in &config.colors {
        if rgb(value).is_none() {
            return Err(format!("colors.{key} must be a quoted #RRGGBB color"));
        }
    }
    let folder = dir.join("locales");
    fs::create_dir_all(&folder).map_err(|e| format!("Cannot create locales directory: {e}"))?;
    let base = Value::try_from(english()).unwrap();
    let english_path = folder.join("en_US.toml");
    if name != "en_US" && !english_path.try_exists().map_err(|e| e.to_string())? {
        load_file(&english_path, &base, &Value::Table(Table::new()))?;
    }
    let mut file = load_file(&folder.join(format!("{name}.toml")), &base, &legacy)?;
    config.messages.motd = file
        .motd
        .iter()
        .map(|line| style(line, &config.colors))
        .collect();
    config.messages.rules = file
        .rules
        .iter()
        .map(|line| style(line, &config.colors))
        .collect();
    let events = file.groups.remove("announcements").unwrap();
    config.announcements.join = events["join"].clone();
    config.announcements.leave = events["leave"].clone();
    config.announcements.first_join = events["first_join"].clone();
    Ok(Catalog::new(file, config.colors.clone(), timezone))
}

pub fn mode(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "creative" => tr!("world.creative"),
        "survival" => tr!("world.survival"),
        "adventure" => tr!("world.adventure"),
        "spectator" => tr!("world.spectator"),
        _ => name.into(),
    }
}

fn load_file(path: &Path, base: &Value, legacy: &Value) -> Result<File, String> {
    let original = read_bytes(path)?;
    let yaml_path = path.with_extension("yml");
    let mut data: Value = match &original {
        Some(bytes) => toml::from_slice(bytes)
            .map_err(|e| format!("Invalid locale {}: {e}", path.display()))?,
        None => match read_bytes(&yaml_path)? {
            Some(bytes) => serde_yaml_ng::from_slice(&bytes)
                .map_err(|e| format!("Invalid locale {}: {e}", yaml_path.display()))?,
            None => Value::Table(Table::new()),
        },
    };
    let migrated = merge(&mut data, legacy);
    // Only replace the previous built-in usage, preserving translated syntax.
    let mut added = merge(&mut data, base);
    if data["syntax"].get("unbanip").and_then(Value::as_str) == Some("/unbanip <ip>") {
        data["syntax"]["unbanip"] = base["syntax"]["unbanip"].clone();
        added = true;
    }
    let file: File = data
        .try_into()
        .map_err(|e| format!("Invalid locale {}: {e}", path.display()))?;
    if original.is_none() || migrated || added {
        if let Some(bytes) = original {
            write_atomic(&path.with_extension("toml.bak"), &bytes)?;
        }
        let text = documented(&toml::to_string_pretty(&file).map_err(|e| e.to_string())?);
        write_atomic(path, text.as_bytes())?;
    }
    Ok(file)
}

fn documented(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 1536);
    for line in ENGLISH.lines().take_while(|line| line.starts_with('#')) {
        out.push_str(line);
        out.push('\n');
    }
    out.push('\n');
    let mut section = "";
    for line in text.lines() {
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if line == "[syntax]" {
                out.push_str(
                    "# Usage strings are plain text; color tags and codes are not applied here.\n",
                );
            }
            section = name;
        } else if section == "moderation" {
            if line.starts_with("kick_screen =") {
                out.push_str("# Kick screen placeholders: {player}, {staff}, {reason}. Use \\n for a new line in double quotes.\n");
            } else if line.starts_with("ban_screen =") || line.starts_with("ip_screen =") {
                out.push_str("# Ban screen placeholders: {player}, {staff}, {reason}, {expires} (configured time zone or the permanent label).\n");
            }
        } else if section == "announcements" {
            if line.starts_with("join =") {
                out.push_str("# Blank silences join announcements.\n");
            } else if line.starts_with("leave =") {
                out.push_str("# Blank silences leave announcements.\n");
            } else if line.starts_with("first_join =") {
                out.push_str("# Blank uses join instead for first-time players.\n");
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_and_parameters_are_separate() {
        let mut theme = colors();
        theme.insert("highlight".into(), "#112233".into());
        let template = style(
            "<highlight>{amount}<reset> &a<bold>{player} && &#abc123✓",
            &theme,
        );
        assert_eq!(
            substitute(
                &template,
                &[("player", "&c<error>{amount}"), ("amount", "10")]
            ),
            "§x§1§1§2§2§3§310§r §a§l&c<error>{amount} & §x§a§b§c§1§2§3✓"
        );
        assert_eq!(
            style("<player> &#invalid &🙂", &theme),
            "<player> &#invalid &🙂"
        );
        assert_eq!(
            substitute("{b} / {a} / {b}", &[("a", "one"), ("b", "two")]),
            "two / one / two"
        );
    }

    #[test]
    fn partial_locale_preserves_custom_values_and_adds_defaults_once() {
        let dir = std::env::temp_dir().join(format!("pess-locale-{}", std::process::id()));
        let path = dir.join("locales/pl_PL.toml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = "general:\n  usage: 'Użycie: {usage}'\nrules: []\n";
        fs::write(path.with_extension("yml"), original).unwrap();
        let mut config = Config {
            locale: "pl_PL".into(),
            ..Config::default()
        };
        let legacy = serde_yaml_ng::from_str("announcements: {join: 'Witaj, {player}!'}").unwrap();
        let catalog = load(&dir, &mut config, legacy).unwrap();
        assert!(config.messages.rules.is_empty());
        assert_eq!(config.announcements.join, "Witaj, {player}!");
        assert_eq!(catalog.messages["general.usage"], "Użycie: {usage}");
        assert_eq!(catalog.messages["syntax.emsg"], "/emsg <player> <message>");
        assert!(catalog.messages.contains_key("help.seen"));
        assert!(catalog.messages.contains_key("history.seen_online"));
        let generated = fs::read(&path).unwrap();
        load(&dir, &mut config, Value::Table(Table::new())).unwrap();
        assert_eq!(fs::read(&path).unwrap(), generated);
        assert_eq!(
            fs::read_to_string(path.with_extension("yml")).unwrap(),
            original
        );
        let partial = "rules = []\n[general]\nusage = 'Nowe: {usage}'\n";
        fs::write(&path, partial).unwrap();
        let catalog = load(&dir, &mut config, Value::Table(Table::new())).unwrap();
        assert_eq!(catalog.messages["general.usage"], "Nowe: {usage}");
        assert_eq!(
            fs::read_to_string(path.with_extension("toml.bak")).unwrap(),
            partial
        );
        fs::write(&path, "rules = [").unwrap();
        assert!(load(&dir, &mut config, Value::Table(Table::new())).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "rules = [");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn generated_locale_explains_colors_and_inline_notes() {
        let dir = std::env::temp_dir().join(format!("pess-docs-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut config = Config {
            locale: "en_US".into(),
            ..Config::default()
        };
        load(&dir, &mut config, Value::Table(Table::new())).unwrap();
        let text = fs::read_to_string(dir.join("locales/en_US.toml")).unwrap();
        assert!(text.contains("<teleport> applies the teleport color"));
        assert!(text.contains("Use <primary> to switch back"));
        assert!(text.contains("custom = '#FF8800'"));
        assert!(text.contains("Then use <custom> in any message."));
        assert!(text.contains("Built-in tags:"));
        assert!(text.contains("Ban screen placeholders: {player}, {staff}, {reason}, {expires}"));
        assert!(text.contains("kick_screen ="));
        assert!(text.contains("# Blank silences join announcements.\njoin ="));
        assert!(text.contains("# Blank silences leave announcements.\nleave ="));
        assert!(text.contains("# Blank uses join instead for first-time players.\nfirst_join ="));
        assert!(text.contains(
            "# Usage strings are plain text; color tags and codes are not applied here.\n[syntax]"
        ));
        assert!(!text[..text.find("motd =").unwrap()].contains("first_join"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_locale_paths_and_colors_are_rejected() {
        let mut config = Config {
            locale: "../config".into(),
            ..Config::default()
        };
        assert!(load(Path::new("."), &mut config, Value::Table(Table::new())).is_err());
        config.locale = "en_US".into();
        config.colors.insert("highlight".into(), "blue".into());
        assert!(load(Path::new("."), &mut config, Value::Table(Table::new())).is_err());
    }
}
