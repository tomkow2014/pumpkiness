use pumpkin_plugin_api::{Player, common::NamedColor, text::TextComponent};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct ChatConfig {
    pub enabled: bool,
    pub format: String,
}

impl Default for ChatConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            format: "&b{player} &7» &f{message}".into(),
        }
    }
}

impl ChatConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        let format = self.format.to_ascii_lowercase();
        if !format.contains("{player}") && !format.contains("{displayname}") {
            return Err("chat.format must include {player} or {displayname}".into());
        }
        if format.matches("{message}").count() != 1 {
            return Err("chat.format must include {message} exactly once".into());
        }
        Ok(())
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Announcements {
    pub enabled: bool,
    #[serde(skip)]
    pub join: String,
    #[serde(skip)]
    pub leave: String,
    #[serde(skip)]
    pub first_join: String,
}

impl Announcements {
    pub fn join_template(&self, first: bool) -> &str {
        if first && !self.first_join.trim().is_empty() {
            &self.first_join
        } else {
            &self.join
        }
    }
}

// Change Pumpkin's own announcement, retaining its audience and cancellation rules.
pub fn announce(
    template: &str,
    player: &Player,
    message: &mut TextComponent,
    cancelled: &mut bool,
) {
    if !*cancelled {
        if let Some(custom) = announcement(template, player) {
            *message = custom;
        } else {
            *cancelled = true;
        }
    }
}

fn announcement(template: &str, player: &Player) -> Option<TextComponent> {
    (!template.trim().is_empty())
        .then(|| TextComponent::from_legacy_string(&format(template, player, "")))
}

pub fn broadcast_presence(
    shared: &crate::Shared,
    player: &Player,
    joining: bool,
) -> Result<(), String> {
    let template = {
        let state = shared.lock().unwrap();
        let config = &state.config.announcements;
        config.enabled.then(|| {
            if joining {
                config.join.clone()
            } else {
                config.leave.clone()
            }
        })
    };
    let message = if let Some(template) = template {
        announcement(&template, player).ok_or_else(|| tr!("chat.blank_announcement"))?
    } else {
        let key = if joining {
            "multiplayer.player.joined"
        } else {
            "multiplayer.player.left"
        };
        TextComponent::translate(key, vec![TextComponent::text(&player.get_name())])
            .color_named(NamedColor::Yellow)
    };
    // Match Pumpkin's normal audience without firing a real join or leave event.
    player.get_world().broadcast_system_message(message, false);
    Ok(())
}

pub fn format(template: &str, player: &Player, message: &str) -> String {
    render(template, message, |key| match key {
        "player" | "displayname" => Some(player.get_name()),
        "world" => Some(player.get_world().get_id()),
        "dimension" => Some(player.get_world().get_dimension()),
        "ping" => Some(player.get_ping().to_string()),
        _ => None,
    })
}

// Only scan the template. Substituted text cannot introduce codes or placeholders.
fn render(template: &str, message: &str, field: impl Fn(&str) -> Option<String>) -> String {
    let mut output = String::with_capacity(template.len() + message.len());
    let styled = crate::locale::styled(template);
    let mut rest = styled.as_str();
    while let Some(ch) = rest.chars().next() {
        rest = &rest[ch.len_utf8()..];
        if ch == '{'
            && let Some((key, tail)) = rest.split_once('}')
        {
            let key = key.to_ascii_lowercase();
            if key == "message" {
                output.extend(message.chars().filter(|&c| c != '§'));
                rest = tail;
                continue;
            }
            if let Some(value) = field(&key) {
                output.push_str(&value);
                rest = tail;
                continue;
            }
        }
        output.push(ch);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_join_replaces_or_falls_back_to_regular_join() {
        let mut config = Announcements {
            join: "joined".into(),
            first_join: "welcome".into(),
            ..Default::default()
        };
        assert!(!config.enabled);
        assert_eq!(config.join_template(true), config.first_join);
        assert_eq!(config.join_template(false), config.join);
        config.first_join.clear();
        assert_eq!(config.join_template(true), config.join);
    }

    #[test]
    fn only_template_text_is_formatted() {
        let line = render(
            "&B&l{PLAYER}&r && {world} » {message}",
            "Hi &c{player} §4🙂",
            |key| {
                Some(
                    match key {
                        "player" => "Alex",
                        "world" => "world",
                        _ => return None,
                    }
                    .into(),
                )
            },
        );
        assert_eq!(line, "§b§lAlex§r & world » Hi &c{player} 4🙂");
    }

    #[test]
    fn require_attribution_and_one_message_when_enabled() {
        let mut config = ChatConfig::default();
        assert!(!config.enabled);
        config.enabled = true;
        assert!(config.validate().is_ok());
        for format in ["{message}", "{player}", "{player} {MESSAGE}{message}"] {
            config.format = format.into();
            assert!(config.validate().is_err());
        }
    }
}
