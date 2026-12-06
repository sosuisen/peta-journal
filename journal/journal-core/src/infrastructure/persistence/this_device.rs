//! The name of this device (ADR 113): made once, the first time it is asked for, and kept in
//! the table `this_device` of the database. It is never made again and never synced.

use std::hash::{BuildHasher, Hasher};
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use rusqlite::OptionalExtension;

use super::db::Db;
use crate::domain::device_name;
use crate::infrastructure::os_device_id;

/// Gives the name of this device, and makes it the first time.
pub struct ThisDevice {
    db: Arc<Db>,
    /// The id a shell gave, from which the name is made instead of from the id the OS gives
    given_id: Mutex<Option<String>>,
    /// Reads the id the OS gives this device
    read_id: fn() -> Option<String>,
    /// The name, once read or made: a sync asks for it inside a write transaction
    name: OnceLock<String>,
}

impl ThisDevice {
    /// This device, whose name is made from the id the OS gives it, unless a shell gives one.
    pub fn new(db: Arc<Db>) -> ThisDevice {
        ThisDevice::reading(db, os_device_id::read)
    }

    fn reading(db: Arc<Db>, read_id: fn() -> Option<String>) -> ThisDevice {
        ThisDevice {
            db,
            given_id: Mutex::new(None),
            read_id,
            name: OnceLock::new(),
        }
    }

    /// Gives the id from which the name of this device is made, for a device whose OS id the
    /// core cannot read: `identifierForVendor` on iOS, `ANDROID_ID` on Android (ADR 113). A
    /// shell gives it before the start; once a name is kept, the id changes nothing.
    pub fn give_id(&self, id: &str) {
        *self.given_id.lock() = Some(id.to_string());
    }

    /// The name of this device. The first time, it is made from the id of the device and
    /// kept; from then on the kept name is given. Making it writes to the database, so it is
    /// to be asked for first outside a write transaction, as `JournalCore::start_up` does.
    pub fn name(&self) -> anyhow::Result<String> {
        if let Some(name) = self.name.get() {
            return Ok(name.clone());
        }
        let name = self.kept_or_made()?;
        Ok(self.name.get_or_init(|| name).clone())
    }

    fn kept_or_made(&self) -> anyhow::Result<String> {
        let conn = self.db.conn()?;
        let kept = conn
            .query_row(KEPT, [], |r| r.get::<_, String>(0))
            .optional()?;
        if let Some(name) = kept {
            return Ok(name);
        }
        // Another thread may keep its name first; the name kept is then the one given
        conn.execute(
            "INSERT OR IGNORE INTO this_device (id, device_name) VALUES (1, ?)",
            [self.make()],
        )?;
        Ok(conn.query_row(KEPT, [], |r| r.get(0))?)
    }

    /// A new name: of the id a shell gave, else of the id the OS gives, else of the time and
    /// chance. A blank id is none: every device would have the same name of it.
    fn make(&self) -> String {
        let usable = |id: Option<String>| id.filter(|id| !id.trim().is_empty());
        let id = usable(self.given_id.lock().clone()).or_else(|| usable((self.read_id)()));
        match id {
            Some(id) => device_name::from_device_id(&id),
            None => device_name::from_time_and_chance(self.db.device_now_millis(), chance()),
        }
    }
}

/// The name kept in the database
const KEPT: &str = "SELECT device_name FROM this_device WHERE id = 1";

/// Random bits, from the keys the standard library seeds for each hash map, so that no crate
/// of random numbers is needed for a name made once.
fn chance() -> u64 {
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{SteppedClock, SystemClock};
    use crate::domain::device_name;
    use crate::domain::id_generator::IdGenerator;
    use crate::infrastructure::persistence::database_initializer::initialize;

    fn database(dir: &tempfile::TempDir) -> Arc<Db> {
        let db = Arc::new(Db::open(&dir.path().join("journal.db"), Arc::new(SystemClock)).unwrap());
        initialize(&db, &IdGenerator::default()).unwrap();
        db
    }

    fn an_id() -> Option<String> {
        Some("0123456789abcdef0123456789abcdef".to_string())
    }

    fn another_id() -> Option<String> {
        Some("fedcba9876543210fedcba9876543210".to_string())
    }

    // 端末名は、OSが渡すidから作られる。
    #[test]
    fn the_name_is_made_from_the_id_the_os_gives() {
        let dir = tempfile::TempDir::new().unwrap();
        let device = ThisDevice::reading(database(&dir), an_id);

        assert_eq!(
            device.name().unwrap(),
            device_name::from_device_id(&an_id().unwrap())
        );
    }

    fn no_id() -> Option<String> {
        None
    }

    fn is_a_name(name: &str) -> bool {
        name.len() == 6
            && name
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    }

    // idの無い2台の端末は、同じ時刻に端末名を作っても、乱数で違う名前になる。
    #[test]
    fn two_devices_without_an_id_get_other_names_at_the_same_time() {
        let at = 1_700_000_000_000;
        let names = [0, 1].map(|_| {
            let dir = tempfile::TempDir::new().unwrap();
            let clock = Arc::new(SteppedClock::stopped_at(at));
            let db = Arc::new(Db::open(&dir.path().join("journal.db"), clock).unwrap());
            initialize(&db, &IdGenerator::default()).unwrap();
            ThisDevice::reading(db, no_id).name().unwrap()
        });

        assert_ne!(names[0], names[1]);
    }

    // 置いた端末名は、そのあとidが変わっても作り直されない。
    #[test]
    fn a_kept_name_is_not_made_again_when_the_id_changes() {
        let dir = tempfile::TempDir::new().unwrap();
        let db = database(&dir);
        let first = ThisDevice::reading(Arc::clone(&db), an_id).name().unwrap();

        let later = ThisDevice::reading(db, another_id);

        assert_eq!(later.name().unwrap(), first);
    }

    // シェルがidを渡したときは、OSのidではなく、渡したidから端末名が作られる。
    #[test]
    fn the_name_is_made_from_the_id_a_shell_gives() {
        let dir = tempfile::TempDir::new().unwrap();
        let device = ThisDevice::reading(database(&dir), an_id);

        device.give_id("fedcba9876543210fedcba9876543210");

        assert_eq!(
            device.name().unwrap(),
            device_name::from_device_id("fedcba9876543210fedcba9876543210")
        );
    }

    // idを読めないとき、空のidを渡されたときは、時刻と乱数から端末名が作られ、次からはその名前が返る。
    #[test]
    fn a_device_without_an_id_gets_a_name_of_the_time_and_chance_and_keeps_it() {
        for give in [None, Some(""), Some("  ")] {
            let dir = tempfile::TempDir::new().unwrap();
            let device = ThisDevice::reading(database(&dir), no_id);
            if let Some(id) = give {
                device.give_id(id);
            }

            let name = device.name().unwrap();

            assert!(is_a_name(&name), "{name}");
            assert_ne!(name, device_name::from_device_id(""));
            assert_eq!(device.name().unwrap(), name);
        }
    }
}
