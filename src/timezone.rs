use crate::{Shared, locale, notice};
use jiff::{
    Timestamp,
    tz::{Offset, TimeZone},
};
use pumpkin_plugin_api::command::CommandSender;

pub fn format_timestamp(stamp: Timestamp, zone: TimeZone) -> String {
    let fixed = zone.to_fixed_offset().ok();
    let local = stamp.to_zoned(zone);
    match fixed {
        Some(offset) => format!(
            "{} {}",
            local.strftime("%Y-%m-%d %H:%M:%S"),
            label(offset.seconds() / 60)
        ),
        None => local.strftime("%Y-%m-%d %H:%M:%S %Z").to_string(),
    }
}

pub fn label(minutes: i32) -> String {
    if minutes == 0 {
        return "UTC".into();
    }
    let sign = if minutes < 0 { '-' } else { '+' };
    let minutes = minutes.abs();
    let mut name = format!("UTC{sign}{}", minutes / 60);
    if minutes % 60 != 0 {
        name.push_str(&format!(":{:02}", minutes % 60));
    }
    name
}

fn number(s: &str) -> Option<i32> {
    if s.len() > 2 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn clock(s: &str) -> Option<i32> {
    let (h, m) = s.split_once(':')?;
    let hours = number(h)?;
    let minutes = number(m)?;
    (hours < 24 && m.len() == 2 && minutes < 60).then_some(hours * 60 + minutes)
}

fn explicit(s: &str) -> Option<i32> {
    let tail = s.strip_prefix("UTC")?;
    if tail.is_empty() {
        return Some(0);
    }
    let sign = match tail.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let raw = &tail[1..];
    let minutes = sign
        * if raw.contains(':') {
            clock(raw)?
        } else {
            number(raw)? * 60
        };
    (-720..=840).contains(&minutes).then_some(minutes)
}

pub fn fixed(s: &str) -> Option<TimeZone> {
    let minutes = explicit(&s.to_ascii_uppercase())?;
    Some(TimeZone::fixed(Offset::from_seconds(minutes * 60).ok()?))
}

// Allow a few minutes for typing. Across the date line two offsets can
// produce the same clock time but different calendar dates.
fn infer(local: i32, utc: i32) -> Vec<i32> {
    let difference = (local - utc).rem_euclid(1440);
    let rounded = (difference + 7) / 15 * 15;
    if (rounded - difference).abs() > 3 {
        return vec![];
    }
    [rounded, rounded - 1440]
        .into_iter()
        .filter(|n| (-720..=840).contains(n))
        .collect()
}

// Put recognizable cities first, including places with different summer
// rules. The bundled database supplies the actual offset at selection time.
const CITIES: &str = "
Europe/Warsaw Europe/Berlin Europe/Paris Africa/Lagos Europe/Rome Europe/Madrid
Europe/London Europe/Dublin Europe/Lisbon Africa/Accra Atlantic/Reykjavik
Europe/Kyiv Europe/Helsinki Europe/Athens Africa/Cairo Africa/Johannesburg
Europe/Istanbul Europe/Moscow Asia/Riyadh Africa/Nairobi Asia/Jerusalem
Asia/Tehran Asia/Dubai Asia/Tbilisi Asia/Baku Asia/Yerevan Asia/Kabul
Asia/Karachi Asia/Tashkent Asia/Kolkata Asia/Colombo Asia/Kathmandu
Asia/Dhaka Asia/Almaty Asia/Yangon Asia/Bangkok Asia/Jakarta Asia/Ho_Chi_Minh
Asia/Shanghai Asia/Singapore Asia/Manila Asia/Hong_Kong Australia/Perth
Australia/Eucla Asia/Tokyo Asia/Seoul Australia/Darwin Australia/Adelaide
Australia/Sydney Australia/Brisbane Australia/Melbourne Pacific/Guam
Australia/Lord_Howe Pacific/Noumea Pacific/Auckland Pacific/Fiji Pacific/Chatham
Pacific/Apia Pacific/Tongatapu Pacific/Kiritimati Pacific/Pago_Pago
Pacific/Honolulu Pacific/Tahiti Pacific/Marquesas America/Anchorage
America/Los_Angeles America/Vancouver America/Tijuana America/Phoenix
America/Denver America/Edmonton America/Chicago America/Mexico_City
America/Winnipeg America/New_York America/Toronto America/Lima America/Bogota
America/Halifax America/Caracas America/Santiago America/Santo_Domingo
America/St_Johns America/Sao_Paulo America/Argentina/Buenos_Aires America/Montevideo
America/Noronha Atlantic/Azores Atlantic/Cape_Verde";

fn cities(now: Timestamp, minutes: i32) -> impl Iterator<Item = &'static str> {
    CITIES
        .split_whitespace()
        .filter(move |name| {
            TimeZone::get(name).is_ok_and(|zone| zone.to_offset(now).seconds() == minutes * 60)
        })
        .take(6)
}

fn suggest_cities(sender: &CommandSender, now: Timestamp, minutes: i32) {
    let mut matches = cities(now, minutes).peekable();
    if matches.peek().is_none() {
        return;
    }
    let mut message = msg!("timezone.cities");
    let console = sender.is_console();
    for (i, name) in matches.enumerate() {
        let command = format!("/timezone city {name}");
        let city = name.rsplit('/').next().unwrap().replace('_', " ");
        let label = if console { command.clone() } else { city };
        message = message
            .add_child(notice(if i == 0 || console { "\n" } else { " · " }))
            .add_child(locale::component("highlight", &label).click_run_command(&command));
    }
    sender.send_system_message(message);
}

fn confirm_city(
    shared: &Shared,
    sender: &CommandSender,
    name: &str,
    now: Timestamp,
) -> Result<(), String> {
    let zone = TimeZone::get(name).map_err(|_| tr!("timezone.invalid_city"))?;
    let canonical = zone
        .iana_name()
        .ok_or_else(|| tr!("timezone.invalid_city"))?;
    {
        let mut state = shared.lock().unwrap();
        // A previous chat message may still be clickable after another admin
        // changed the server offset or a city changed its clocks.
        let offset = explicit(&state.config.timezone.to_ascii_uppercase());
        if !canonical.contains('/') || offset.map(|m| m * 60) != Some(zone.to_offset(now).seconds())
        {
            return Err(tr!("timezone.invalid_city"));
        }
        state.save_timezone(canonical, zone.clone())?;
    }
    sender.send_system_message(msg!(
        "timezone.city_saved",
        zone = canonical,
        time = now.to_zoned(zone.clone()).strftime("%H:%M")
    ));
    Ok(())
}

pub fn run(shared: &Shared, sender: &CommandSender, input: Option<&str>) -> Result<(), String> {
    let now = Timestamp::now();
    let Some(input) = input else {
        let current = now.to_zoned(locale::timezone().unwrap_or(TimeZone::UTC));
        let zone = shared.lock().unwrap().config.timezone.clone();
        sender.send_system_message(
            notice(&tr!(
                "timezone.prompt",
                zone = zone,
                time = current.strftime("%H:%M")
            ))
            .click_suggest_command("/timezone "),
        );
        return Ok(());
    };
    if let Some(city) = input.trim().strip_prefix("city ") {
        return confirm_city(shared, sender, city.trim(), now);
    }
    let input = input.trim().to_ascii_uppercase();
    let minutes = if let Some(offset) = explicit(&input) {
        offset
    } else {
        let local = clock(&input).ok_or_else(|| tr!("timezone.invalid"))?;
        let utc = now.to_zoned(TimeZone::UTC);
        match infer(local, i32::from(utc.hour()) * 60 + i32::from(utc.minute())).as_slice() {
            [offset] => *offset,
            [a, b] => {
                let mut message = notice(&tr!("timezone.choose"));
                for offset in [*a, *b] {
                    let zone = label(offset);
                    let date = now
                        .to_zoned(fixed(&zone).unwrap())
                        .strftime("%Y-%m-%d")
                        .to_string();
                    let cmd = format!("/timezone {zone}");
                    message = message
                        .add_child(notice(&format!("\n{date}  {cmd}")).click_run_command(&cmd));
                }
                sender.send_system_message(message);
                return Ok(());
            }
            _ => return Err(tr!("timezone.invalid")),
        }
    };
    let zone = label(minutes);
    let timezone = fixed(&zone).unwrap();
    shared
        .lock()
        .unwrap()
        .save_timezone(&zone, timezone.clone())?;
    sender.send_system_message(msg!(
        "timezone.saved",
        zone = zone,
        time = now.to_zoned(timezone).strftime("%H:%M")
    ));
    suggest_cities(sender, now, minutes);
    Ok(())
}

#[test]
fn city_matches_follow_seasonal_offsets() {
    let winter = "2026-01-01T12:00:00Z".parse().unwrap();
    let summer = "2026-07-01T12:00:00Z".parse().unwrap();
    assert!(cities(winter, 60).any(|name| name == "Europe/Warsaw"));
    assert!(!cities(summer, 60).any(|name| name == "Europe/Warsaw"));
    assert!(cities(summer, 120).any(|name| name == "Europe/Warsaw"));
    assert!(cities(summer, 345).any(|name| name == "Asia/Kathmandu"));
    assert!(cities(winter, 240).any(|name| name == "Asia/Dubai"));
    assert_eq!(cities(winter, 1).count(), 0);
    for name in CITIES.split_whitespace() {
        assert!(TimeZone::get(name).is_ok(), "{name}");
    }
}

#[test]
fn clock_offsets() {
    assert_eq!(infer(2 * 60, 22 * 60), [240]);
    assert_eq!(infer(23 * 60, 4 * 60), [-300]);
    assert_eq!(infer(5 * 60 + 46, 0), [345]);
    assert_eq!(infer(13 * 60, 0), [780, -660]);
    assert!(infer(7, 0).is_empty());
    for value in ["24:00", "-1:23", "10:60", "3:4"] {
        assert!(clock(value).is_none());
    }
    for value in ["UTC+15", "UTC+14:30", "UTC-13", "UTC+2:70"] {
        assert!(fixed(value).is_none());
    }
    for value in ["UTC+4", "UTC-3:30", "UTC+5:45", "UTC", "UTC-0:30"] {
        assert_eq!(label(explicit(value).unwrap()), value);
    }
}
