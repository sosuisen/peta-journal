//! The name of this device (ADR 113): made once, the first time it is asked for, and kept in
//! the table `this_device` of the database. It is never made again and never synced.

use std::sync::Arc;

use parking_lot::Mutex;

use super::db::Db;

/// Gives the name of this device, and makes it the first time.
pub struct ThisDevice {
    db: Arc<Db>,
    /// The id a shell gave, from which the name is made instead of from the id the OS gives
    given_id: Mutex<Option<String>>,
    /// Reads the id the OS gives this device
    read_id: fn() -> Option<String>,
}

impl ThisDevice {
    fn reading(db: Arc<Db>, read_id: fn() -> Option<String>) -> ThisDevice {
        ThisDevice {
            db,
            given_id: Mutex::new(None),
            read_id,
        }
    }

    /// Gives the id from which the name of this device is made, for a device whose OS id the
    /// core cannot read: `identifierForVendor` on iOS, `ANDROID_ID` on Android (ADR 113). A
    /// shell gives it before the first sync; once a name is kept, the id changes nothing.
    pub fn give_id(&self, id: &str) {
        let _ = id;
    }

    /// The name of this device. The first time, it is made from the id of the device and
    /// kept; from then on the kept name is given.
    pub fn name(&self) -> anyhow::Result<String> {
        Ok(String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::SystemClock;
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
        let device = ThisDevice::reading(database(&dir), no_id);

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
