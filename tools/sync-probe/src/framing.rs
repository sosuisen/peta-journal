//! The content of a file that sync-probe writes. The head holds the length of the body and the
//! tail its hash, so that a reader can tell a file that arrived in part (premise 1).
//!
//! The form is `sync-probe <length of the body, 10 digits>\n<body>\n<SHA-256 of the body>\n`.

use sha2::{Digest, Sha256};

const HEAD: &str = "sync-probe ";
const HEAD_LEN: usize = HEAD.len() + 10 + 1;
const TAIL_LEN: usize = 1 + 64 + 1;
/// The size of a framed content with an empty body.
pub const MIN_SIZE: usize = HEAD_LEN + TAIL_LEN;

/// The SHA-256 of `bytes`, in lower-case hex. A version of a file is known by this hash.
pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The content of `size` bytes (at least [`MIN_SIZE`]) whose body repeats `label`. The same
/// label and size always give the same bytes, so the conductor knows the hash of what an agent
/// writes.
pub fn framed(label: &str, size: usize) -> Vec<u8> {
    let body_len = size.saturating_sub(MIN_SIZE);
    let mut body: Vec<u8> = label.bytes().cycle().take(body_len).collect();
    body.resize(body_len, b'.');
    let mut bytes = format!("{HEAD}{body_len:010}\n").into_bytes();
    bytes.extend_from_slice(&body);
    bytes.push(b'\n');
    bytes.extend_from_slice(hash(&body).as_bytes());
    bytes.push(b'\n');
    bytes
}

/// Whether the length in the head and the hash in the tail agree with the body.
pub fn is_intact(bytes: &[u8]) -> bool {
    let Some(len) = bytes
        .get(HEAD.len()..HEAD_LEN - 1)
        .filter(|_| bytes.starts_with(HEAD.as_bytes()))
        .and_then(|digits| std::str::from_utf8(digits).ok())
        .and_then(|digits| digits.parse::<usize>().ok())
    else {
        return false;
    };
    if bytes.len() != MIN_SIZE + len {
        return false;
    }
    let body = &bytes[HEAD_LEN..HEAD_LEN + len];
    let tail = &bytes[HEAD_LEN + len..];
    tail[0] == b'\n'
        && tail[TAIL_LEN - 1] == b'\n'
        && tail[1..TAIL_LEN - 1] == *hash(body).as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    // 書いた中身は、指定の大きさを持ち、照らし合わせると丸ごとである。
    #[test]
    fn framed_content_has_the_given_size_and_is_intact() {
        let bytes = framed("run-1:S1:A:0", 1000);
        assert_eq!(bytes.len(), 1000);
        assert!(is_intact(&bytes));
    }

    // 途中で切れた中身は、丸ごとではない。
    #[test]
    fn truncated_content_is_not_intact() {
        let bytes = framed("label", 500);
        assert!(!is_intact(&bytes[..499]));
        assert!(!is_intact(&bytes[..100]));
        assert!(!is_intact(b""));
    }

    // 本体の1バイトが変わった中身は、丸ごとではない。
    #[test]
    fn content_with_a_changed_byte_is_not_intact() {
        let mut bytes = framed("label", 500);
        bytes[200] ^= 1;
        assert!(!is_intact(&bytes));
    }

    // 違うラベルの中身は、ハッシュが違い、同じラベルと大きさなら同じである。
    #[test]
    fn different_labels_give_different_hashes() {
        assert_ne!(hash(&framed("a", 200)), hash(&framed("b", 200)));
        assert_eq!(hash(&framed("a", 200)), hash(&framed("a", 200)));
    }

    // 頭と終わりより小さい大きさを渡すと、最小の大きさの丸ごとの中身になる。
    #[test]
    fn a_size_below_the_frame_gives_the_smallest_intact_content() {
        let bytes = framed("label", 1);
        assert_eq!(bytes.len(), MIN_SIZE);
        assert!(is_intact(&bytes));
    }

    // ハッシュは、中身のSHA-256の16進である。
    #[test]
    fn hash_is_the_hex_sha256() {
        assert_eq!(
            hash(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
