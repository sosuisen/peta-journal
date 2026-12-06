//! The name of a device, which the conflict backups it writes hold (ADR 113): six hex digits
//! of an HMAC-SHA256 of the id the OS gives the device. The id itself never goes to a file,
//! as a file goes to the cloud storage.

use sha2::{Digest, Sha256};

/// The key of the HMAC, the same on every OS. It is no secret: it only makes the hash of an
/// id one of this app, as machine-id(5) asks of a program that uses the id.
const KEY: [u8; 16] = [
    0x6b, 0x0c, 0x8c, 0x77, 0xaa, 0x10, 0x4b, 0xad, 0xc9, 0x88, 0xa0, 0x63, 0x9e, 0xa7, 0xaf, 0x04,
];

/// How many hex digits of the hash the name has
const LENGTH: usize = 6;

/// The name of a device made from the id the OS gives it. The same id gives the same name.
pub fn from_device_id(id: &str) -> String {
    let hash = hmac_sha256(&KEY, id.as_bytes());
    let mut name = hex::encode(hash);
    name.truncate(LENGTH);
    name
}

/// HMAC-SHA256 (RFC 2104) for a key no longer than a block, as the key of this app is.
fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut padded = [0u8; BLOCK];
    padded[..key.len()].copy_from_slice(key);
    let inner = Sha256::new()
        .chain_update(padded.map(|b| b ^ 0x36))
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(padded.map(|b| b ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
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
