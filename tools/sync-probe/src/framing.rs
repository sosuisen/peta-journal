//! The content of a file that sync-probe writes. The head holds the length of the body and the
//! tail its hash, so that a reader can tell a file that arrived in part (premise 1).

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
        assert_eq!(hash(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
