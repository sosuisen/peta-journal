//! The name of a device, which the conflict backups it writes hold (ADR 113): six hex digits
//! of an HMAC-SHA256 of the id the OS gives the device. The id itself never goes to a file,
//! as a file goes to the cloud storage.

/// The name of a device made from the id the OS gives it. The same id gives the same name.
pub fn from_device_id(id: &str) -> String {
    let _ = id;
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    // 端末名は、端末のidをアプリ固有の鍵のHMAC-SHA256にした16進数の先頭6文字である。
    #[test]
    fn the_name_of_a_device_is_six_hex_digits_of_the_hmac_of_its_id() {
        assert_eq!(from_device_id("0123456789abcdef0123456789abcdef"), "deab9d");
        assert_eq!(from_device_id("another-id"), "5ebaa0");
    }
}
