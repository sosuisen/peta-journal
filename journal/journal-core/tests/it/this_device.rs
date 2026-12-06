//! The name of this device, which the conflict backups it writes hold (ADR 113).

use journal_core::domain::device_name;

use crate::common::devices::Device;

/// The name kept in the database of the device, read from the table itself
fn kept_name(device: &Device) -> Option<String> {
    let conn = device.core.db.conn().unwrap();
    conn.query_row("SELECT device_name FROM this_device", [], |r| r.get(0))
        .ok()
}

// 端末名は、起動のときに、同期より前に、シェルが渡したidから作られてDBに置かれる。
#[test]
fn the_name_is_made_from_the_id_a_shell_gives_and_kept_on_start() {
    let dir = tempfile::tempdir().unwrap();

    let device = Device::new(dir.path());

    let id = dir.path().to_string_lossy();
    assert_eq!(kept_name(&device), Some(device_name::from_device_id(&id)));
}
