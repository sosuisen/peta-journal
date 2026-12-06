//! The id the OS gives this device, from which its name is made (ADR 113). A phone gives none
//! here: its shell reads the id and gives it to the core.
//!
//! - Linux: `/etc/machine-id`, else `/var/lib/dbus/machine-id`, read here in the order of
//!   ADR 113 (the crate `machine-uid` reads them the other way round).
//! - Windows: `MachineGuid` of the key Cryptography in the registry, by `machine-uid`.
//! - macOS: `IOPlatformUUID`, by `gethostuuid(3)` of `machine-uid`.

#[cfg(any(target_os = "linux", test))]
use std::path::Path;

/// The id the OS gives this device, or None when it cannot be read.
#[cfg(target_os = "linux")]
pub fn read() -> Option<String> {
    first_id_in(&[
        Path::new("/etc/machine-id"),
        Path::new("/var/lib/dbus/machine-id"),
    ])
}

/// The id the OS gives this device, or None when it cannot be read.
#[cfg(any(windows, target_os = "macos"))]
pub fn read() -> Option<String> {
    machine_uid::get()
        .ok()
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
}

/// None: on a phone, the shell gives the id ([`super::persistence::ThisDevice::give_id`]).
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub fn read() -> Option<String> {
    None
}

/// The id in the first of the files that holds one, trimmed.
#[cfg(any(target_os = "linux", test))]
fn first_id_in(files: &[&Path]) -> Option<String> {
    files.iter().find_map(|file| {
        let id = std::fs::read_to_string(file).ok()?;
        let id = id.trim();
        (!id.is_empty()).then(|| id.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // idは、idを持つ最初のファイルから読まれ、前後の空白と改行は除かれる。無いファイルと空のファイルは飛ばされる。
    #[test]
    fn the_id_is_read_from_the_first_file_that_holds_one() {
        let dir = tempfile::TempDir::new().unwrap();
        let missing = dir.path().join("missing");
        let empty = dir.path().join("empty");
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        std::fs::write(&empty, "\n").unwrap();
        std::fs::write(&first, "0123456789abcdef0123456789abcdef\n").unwrap();
        std::fs::write(&second, "fedcba9876543210fedcba9876543210\n").unwrap();

        let id = first_id_in(&[&missing, &empty, &first, &second]);

        assert_eq!(id.as_deref(), Some("0123456789abcdef0123456789abcdef"));
    }

    // Linuxでは、/etc/machine-idにidがあれば、そのidを読む。
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_reads_the_id_in_etc_machine_id() {
        let in_file = std::fs::read_to_string("/etc/machine-id").unwrap_or_default();
        let in_file = in_file.trim();
        if in_file.is_empty() {
            // A container may have none; the order of the files is tested above
            return;
        }

        assert_eq!(read().as_deref(), Some(in_file));
    }

    // idを持つファイルが無ければ、idは無い。
    #[test]
    fn there_is_no_id_without_a_file_that_holds_one() {
        let dir = tempfile::TempDir::new().unwrap();

        assert_eq!(first_id_in(&[&dir.path().join("missing")]), None);
    }
}
