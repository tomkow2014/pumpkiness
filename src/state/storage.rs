use super::*;
use std::io::{Seek, SeekFrom};

// Store final values, never increments or toggles. Replaying the whole journal
// twice is safe if shutdown interrupted a snapshot before journal rotation.
#[derive(Serialize, Deserialize)]
pub(crate) enum Change {
    Accounts(Vec<(String, Account)>),
    Logout(String, LastSeen),
    Homes(String, BTreeMap<String, Location>),
    Warp(String, Option<Location>),
    Spawn(Location),
    Ignore(String, String, bool),
    Mute(String, Option<crate::moderation::mute::Mute>),
}

impl Change {
    fn apply(self, saved: &mut Saved) {
        match self {
            Self::Accounts(accounts) => saved.accounts.extend(accounts),
            Self::Logout(id, record) => {
                saved.last_seen.insert(id, record);
            }
            Self::Homes(id, homes) => {
                if homes.is_empty() {
                    saved.homes.remove(&id);
                } else {
                    saved.homes.insert(id, homes);
                }
            }
            Self::Warp(name, Some(location)) => {
                saved.warps.insert(name, location);
            }
            Self::Warp(name, None) => {
                saved.warps.remove(&name);
            }
            Self::Spawn(location) => saved.spawn = Some(location),
            Self::Ignore(id, target, true) => {
                saved.ignored.entry(id).or_default().insert(target);
            }
            Self::Ignore(id, target, false) => {
                if let Some(set) = saved.ignored.get_mut(&id) {
                    set.remove(&target);
                    if set.is_empty() {
                        saved.ignored.remove(&id);
                    }
                }
            }
            Self::Mute(id, Some(mute)) => {
                saved.mutes.insert(id, mute);
            }
            Self::Mute(id, None) => {
                saved.mutes.remove(&id);
            }
        }
    }
}

pub(super) fn report(error: &str) {
    #[cfg(not(test))]
    pumpkin_plugin_api::logging::log(pumpkin_plugin_api::logging::LogLevel::Error, error);
    #[cfg(test)]
    eprintln!("{error}");
}

pub(super) fn recover<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>, String> {
    let backup = path.with_extension("bak");
    let original = read_bytes(path)?;
    if let Some(bytes) = &original {
        match serde_json::from_slice::<T>(bytes) {
            Ok(value) => {
                if read_bytes(&backup)?.as_deref() != Some(bytes) {
                    write_atomic(&backup, bytes)?;
                }
                return Ok(Some(value));
            }
            Err(error) => report(&format!("Invalid {}: {error}", path.display())),
        }
    }
    let Some(bytes) = read_bytes(&backup)? else {
        if original.is_none() {
            return Ok(None);
        }
        return Err(format!("No valid backup for {}", path.display()));
    };
    let value =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid {}: {e}", backup.display()))?;
    if let Some(original) = original {
        write_atomic(&path.with_extension("corrupt"), &original)?;
    }
    write_atomic(path, &bytes)?;
    report(&format!(
        "Restored {} from {}",
        path.display(),
        backup.display()
    ));
    Ok(Some(value))
}

pub(super) fn snapshot(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    write_atomic(path, &bytes)?;
    let backup = path.with_extension("bak");
    // Keep one older generation for manual rollback. The primary is already
    // durable and the journal remains intact until the new backup succeeds.
    if backup.is_file() {
        fs::rename(&backup, path.with_extension("previous"))
            .map_err(|e| format!("Cannot rotate {}: {e}", backup.display()))?;
    }
    write_atomic(&backup, &bytes)
}

pub(super) struct Journal {
    path: PathBuf,
    len: u64,
    unsynced: bool,
}

impl Journal {
    pub(super) fn open(path: &Path) -> Result<(Saved, Self), String> {
        let journal = path.with_extension("jsonl");
        let bytes = read_bytes(&journal)?;
        let mut saved = match recover(path)? {
            Some(saved) => saved,
            None if bytes.is_none() => {
                let saved = Saved::default();
                snapshot(path, &saved)?;
                saved
            }
            None => return Err("Missing player database and backup, refusing to reset".into()),
        };
        let bytes = bytes.unwrap_or_default();
        let mut len = 0;
        for (index, line) in bytes.split_inclusive(|b| *b == b'\n').enumerate() {
            if !line.ends_with(b"\n") {
                write_atomic(&journal.with_extension("partial"), line)?;
                report(
                    "Interrupted player journal write. Saved incomplete tail in locations-and-players.partial",
                );
                break;
            }
            let change: Change = serde_json::from_slice(line)
                .map_err(|e| format!("Invalid {} line {}: {e}", journal.display(), index + 1))?;
            change.apply(&mut saved);
            len += line.len();
        }
        if len != bytes.len() {
            write_atomic(&journal, &bytes[..len])?;
        }
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&journal)
            .map_err(|e| format!("Cannot open {}: {e}", journal.display()))?;
        Ok((
            saved,
            Self {
                path: journal,
                len: len as u64,
                unsynced: len > 0,
            },
        ))
    }

    fn append(&mut self, change: &Change) -> io::Result<()> {
        let mut bytes = serde_json::to_vec(change)?;
        bytes.push(b'\n');
        let mut file = fs::OpenOptions::new().write(true).open(&self.path)?;
        if file.seek(SeekFrom::End(0))? != self.len {
            return Err(io::Error::other(
                "Player journal size changed. Restart to recover",
            ));
        }
        if let Err(e) = file.write_all(&bytes) {
            // A failed truncate leaves a length mismatch, blocking later appends.
            file.set_len(self.len)?;
            return Err(e);
        }
        self.len += bytes.len() as u64;
        self.unsynced = true;
        Ok(())
    }
}

impl State {
    pub(crate) fn commit(&mut self, change: Change) -> Result<(), String> {
        self.journal.append(&change).map_err(|e| {
            report(&format!(
                "Cannot append {}: {e}",
                self.journal.path.display()
            ));
            tr!("general.save_failed")
        })?;
        change.apply(&mut self.saved);
        Ok(())
    }

    pub(crate) fn sync_journal(&mut self) -> Result<(), String> {
        if self.journal.unsynced {
            fs::OpenOptions::new()
                .write(true)
                .open(&self.journal.path)
                .and_then(|file| file.sync_all())
                .map_err(|e| format!("Cannot sync player journal: {e}"))?;
            self.journal.unsynced = false;
        }
        Ok(())
    }

    pub(crate) fn checkpoint(&mut self) -> Result<(), String> {
        if self.journal.len == 0 {
            return Ok(());
        }
        self.sync_journal()?;
        snapshot(&self.path, &self.saved)?;
        write_atomic(&self.journal.path, &[])?;
        self.journal.len = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> (PathBuf, State) {
        let dir = std::env::temp_dir().join(format!("pess-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let state = State::load(&dir).unwrap();
        (dir, state)
    }

    fn ignore(name: &str) -> Change {
        Change::Ignore("player".into(), name.into(), true)
    }

    #[test]
    fn recover_snapshot_then_replay_complete_records_only() {
        let (dir, mut state) = fixture("recover");
        state.commit(ignore("one")).unwrap();
        state.checkpoint().unwrap();
        assert_eq!(fs::metadata(&state.journal.path).unwrap().len(), 0);
        state.commit(ignore("two")).unwrap();
        let journal = &state.journal.path;

        fs::OpenOptions::new()
            .append(true)
            .open(journal)
            .unwrap()
            .write_all(b"{broken")
            .unwrap();
        fs::write(&state.path, b"damaged").unwrap();
        let recovered = State::load(&dir).unwrap();
        assert_eq!(recovered.saved.ignored["player"].len(), 2);
        assert!(fs::read(journal).unwrap().is_empty());
        let previous: Saved =
            serde_json::from_slice(&fs::read(state.path.with_extension("previous")).unwrap())
                .unwrap();
        assert_eq!(previous.ignored["player"].len(), 1);
        assert_eq!(
            fs::read(journal.with_extension("partial")).unwrap(),
            b"{broken"
        );
        assert_eq!(
            fs::read(state.path.with_extension("corrupt")).unwrap(),
            b"damaged"
        );
        fs::remove_file(&state.path).unwrap();
        assert_eq!(State::load(&dir).unwrap().saved.ignored["player"].len(), 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn never_reset_on_corrupt_database_or_skip_corrupt_transactions() {
        let (dir, state) = fixture("corrupt");
        fs::write(&state.journal.path, b"invalid\n").unwrap();
        assert!(State::load(&dir).is_err());
        assert_eq!(fs::read(&state.journal.path).unwrap(), b"invalid\n");
        fs::write(&state.journal.path, b"").unwrap();
        fs::write(&state.path, b"broken").unwrap();
        let backup = state.path.with_extension("bak");
        fs::write(&backup, b"also broken").unwrap();
        assert!(State::load(&dir).is_err());
        assert_eq!(fs::read(&state.path).unwrap(), b"broken");
        fs::remove_file(&state.path).unwrap();
        fs::remove_file(backup).unwrap();
        assert!(State::load(&dir).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_checkpoint_preserves_journal_and_replay_is_idempotent() {
        let (dir, mut state) = fixture("checkpoint");
        state.commit(ignore("one")).unwrap();
        state.commit(ignore("two")).unwrap();
        state
            .commit(Change::Ignore("player".into(), "one".into(), false))
            .unwrap();
        let journal = fs::read(&state.journal.path).unwrap();
        let backup = state.path.with_extension("bak");
        fs::remove_file(&backup).unwrap();
        fs::create_dir(&backup).unwrap();
        assert!(state.checkpoint().is_err());
        assert_eq!(fs::read(&state.journal.path).unwrap(), journal);
        fs::remove_dir(backup).unwrap();
        let recovered = State::load(&dir).unwrap();
        assert_eq!(
            recovered.saved.ignored["player"],
            BTreeSet::from(["two".into()])
        );
        assert!(fs::read(&state.journal.path).unwrap().is_empty());
        assert_eq!(
            State::load(&dir).unwrap().saved.ignored["player"],
            recovered.saved.ignored["player"]
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn small_changes_do_not_rewrite_a_large_snapshot() {
        let (dir, mut state) = fixture("large");
        for id in 0..10000 {
            state
                .saved
                .ignored
                .insert(id.to_string(), BTreeSet::from(["target".into()]));
        }
        state.commit(ignore("initial")).unwrap();
        state.checkpoint().unwrap();
        let snapshot = fs::read(&state.path).unwrap();
        state.commit(ignore("new")).unwrap();
        state.sync_journal().unwrap();
        assert!(state.journal.len < 100);
        assert_eq!(fs::read(&state.path).unwrap(), snapshot);
        assert_eq!(
            fs::read(state.path.with_extension("bak")).unwrap(),
            snapshot
        );
        assert_eq!(State::load(&dir).unwrap().saved.ignored.len(), 10001);
        fs::remove_dir_all(dir).unwrap();
    }
}
