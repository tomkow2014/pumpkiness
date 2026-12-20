use super::{identity, unique};
use crate::{Shared, player_id, teleport::online, timezone::format_timestamp};
use jiff::{Timestamp, tz::TimeZone};
use pumpkin_plugin_api::{Server, command::CommandSender};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Mute {
    name: String,
    reason: String,
    staff: String,
    expires: Option<i64>,
}

impl Mute {
    pub fn active(&self, now: i64) -> bool {
        self.expires.is_none_or(|end| end > now)
    }
    fn message(&self, key: &str) -> String {
        let expires = self
            .expires
            .and_then(|s| Timestamp::from_second(s).ok())
            .map(|stamp| {
                format_timestamp(stamp, crate::locale::timezone().unwrap_or(TimeZone::UTC))
            })
            .unwrap_or_else(|| tr!("moderation.permanent"));
        tr!(
            key,
            player = self.name,
            reason = self.reason,
            staff = self.staff,
            expires = expires
        )
    }
}

pub fn message(shared: &Shared, id: &str, key: &str) -> Option<String> {
    let state = shared.lock().unwrap();
    state
        .saved
        .mutes
        .get(id)
        .filter(|m| m.active(Timestamp::now().as_second()))
        .map(|m| m.message(key))
}

pub fn names(shared: &Shared) -> Vec<String> {
    let now = Timestamp::now().as_second();
    shared
        .lock()
        .unwrap()
        .saved
        .mutes
        .values()
        .filter(|m| m.active(now))
        .map(|m| m.name.clone())
        .collect()
}

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivateMessages {
    #[default]
    Blocked,
    RepliesOnly,
    Allowed,
}

fn private_mode(state: &crate::State, id: &str) -> PrivateMessages {
    if state
        .saved
        .mutes
        .get(id)
        .is_some_and(|m| m.active(Timestamp::now().as_second()))
    {
        state.config.messages.muted_private_messages
    } else {
        PrivateMessages::Allowed
    }
}

pub fn check_direct(shared: &Shared, id: &str) -> Result<(), String> {
    let state = shared.lock().unwrap();
    match private_mode(&state, id) {
        PrivateMessages::Allowed => Ok(()),
        PrivateMessages::RepliesOnly => Err(tr!("mute.replies_only")),
        PrivateMessages::Blocked => Err(state.saved.mutes[id].message("mute.blocked")),
    }
}

pub fn reply_target(shared: &Shared, id: &str) -> Result<String, String> {
    let state = shared.lock().unwrap();
    let targets = match private_mode(&state, id) {
        PrivateMessages::Allowed if state.config.messages.reply_to_outgoing => &state.replies,
        PrivateMessages::Allowed | PrivateMessages::RepliesOnly => &state.last_senders,
        PrivateMessages::Blocked => return Err(state.saved.mutes[id].message("mute.blocked")),
    };
    targets
        .get(id)
        .cloned()
        .ok_or_else(|| tr!("chat.no_conversation"))
}

pub fn command_denial(
    shared: &Shared,
    player: &pumpkin_plugin_api::Player,
    command: &str,
) -> Option<String> {
    let command = command
        .rsplit(':')
        .next()
        .unwrap_or(command)
        .to_ascii_lowercase();
    match command.as_str() {
        "msg" | "tell" | "w" => check_direct(shared, &player_id(player)).err(),
        "me" | "teammsg" | "tm" | "say" | "tellraw" => {
            message(shared, &player_id(player), "mute.blocked")
        }
        _ => None,
    }
}

pub fn apply(
    shared: &Shared,
    server: &Server,
    sender: &CommandSender,
    target: &str,
    seconds: Option<u64>,
    reason: String,
    staff: String,
) -> Result<(), String> {
    let (id, name) = identity(shared, server, target)?;
    let now = Timestamp::now().as_second();
    let mute = Mute {
        name,
        staff,
        reason,
        expires: seconds.map(|s| now + s as i64),
    };
    {
        let mut state = shared.lock().unwrap();
        if state.saved.mutes.get(&id).is_some_and(|m| m.active(now)) {
            return Err(tr!("mute.already", player = mute.name));
        }
        state.update(|saved| {
            saved.mutes.retain(|_, m| m.active(now));
            saved.mutes.insert(id.clone(), mute.clone());
            Ok(())
        })?;
    }
    if let Some(player) = online(server, &id) {
        crate::warn(&player, mute.message("mute.blocked"));
    }
    sender.send_system_message(crate::notice(&mute.message("mute.applied")));
    Ok(())
}

pub fn remove(
    shared: &Shared,
    server: &Server,
    sender: &CommandSender,
    target: &str,
) -> Result<(), String> {
    let now = Timestamp::now().as_second();
    let current = super::online(server, target).map(|p| player_id(&p));
    let (id, name) = {
        let mut state = shared.lock().unwrap();
        let id = unique(
            state
                .saved
                .mutes
                .iter()
                .filter(|(id, m)| {
                    m.active(now)
                        && current
                            .as_ref()
                            .map_or_else(|| m.name == target || *id == target, |uuid| uuid == *id)
                })
                .map(|(id, _)| id.clone()),
        )?
        .ok_or_else(|| tr!("mute.missing", player = target))?;
        let name = state.update(|saved| {
            saved
                .mutes
                .remove(&id)
                .map(|m| m.name)
                .ok_or_else(|| tr!("mute.missing", player = target))
        })?;
        (id, name)
    };
    if let Some(player) = online(server, &id) {
        crate::tell(&player, tr!("mute.restored"));
    }
    sender.send_system_message(msg!("mute.removed", player = name));
    Ok(())
}

#[test]
fn expiry() {
    let mut m = Mute {
        name: "Alex".into(),
        reason: "Spam".into(),
        staff: "Server".into(),
        expires: Some(100),
    };
    assert!(m.active(99));
    assert!(!m.active(100));
    m.expires = None;
    assert!(m.active(101));
}

#[test]
fn muted_private_message_modes() {
    let dir = std::env::temp_dir().join(format!("pess-muted-pm-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut state = crate::State::load(&dir).unwrap();
    state.saved.mutes.insert(
        "alex".into(),
        Mute {
            name: "Alex".into(),
            reason: "Spam".into(),
            staff: "Server".into(),
            expires: None,
        },
    );
    state.replies.insert("alex".into(), "outgoing".into());
    let shared = std::sync::Arc::new(std::sync::Mutex::new(state));
    assert!(check_direct(&shared, "alex").is_err());
    assert!(reply_target(&shared, "alex").is_err());
    shared
        .lock()
        .unwrap()
        .config
        .messages
        .muted_private_messages = PrivateMessages::RepliesOnly;
    assert!(check_direct(&shared, "alex").is_err());
    assert!(check_direct(&shared, "other").is_ok());
    shared.lock().unwrap().config.messages.reply_to_outgoing = true;
    assert!(reply_target(&shared, "alex").is_err());
    shared
        .lock()
        .unwrap()
        .last_senders
        .insert("alex".into(), "incoming".into());
    assert_eq!(reply_target(&shared, "alex").unwrap(), "incoming");
    shared.lock().unwrap().disconnect("incoming");
    assert!(reply_target(&shared, "alex").is_err());
    shared
        .lock()
        .unwrap()
        .config
        .messages
        .muted_private_messages = PrivateMessages::Allowed;
    assert!(check_direct(&shared, "alex").is_ok());
    assert_eq!(reply_target(&shared, "alex").unwrap(), "outgoing");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reply_defaults_to_incoming_and_tracks_both_modes_across_reload() {
    let dir = std::env::temp_dir().join(format!("pess-reply-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut state = crate::State::load(&dir).unwrap();
    state.replies.insert("alex".into(), "sent".into());
    let shared = std::sync::Arc::new(std::sync::Mutex::new(state));
    assert!(reply_target(&shared, "alex").is_err());
    shared
        .lock()
        .unwrap()
        .last_senders
        .insert("alex".into(), "received".into());
    assert_eq!(reply_target(&shared, "alex").unwrap(), "received");
    for (enabled, expected) in [(true, "sent"), (false, "received")] {
        std::fs::write(
            dir.join("config.toml"),
            format!("[messages]\nreply_to_outgoing = {enabled}"),
        )
        .unwrap();
        shared.lock().unwrap().reload_config().unwrap();
        assert_eq!(reply_target(&shared, "alex").unwrap(), expected);
    }
    std::fs::remove_dir_all(dir).unwrap();
}
