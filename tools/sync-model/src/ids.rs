//! The names of the model, and the dots and version vectors of ADR 115.

use std::collections::BTreeMap;

/// A device name (ADR 113). It stays the same when the device loses its DB.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceName(pub char);

/// A page id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageId(pub char);

/// An item id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(pub char);

/// A user event. The value an event writes is its own id (ADR 116). The ids grow with time, so
/// the id is also the date of the write: the model's clocks agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventId(pub u32);

/// One export, as the device name and the export counter (ADR 115).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dot {
    pub device: DeviceName,
    pub counter: u64,
}

impl Dot {
    pub fn new(device: DeviceName, counter: u64) -> Self {
        Self { device, counter }
    }

    /// A dot is in a vector when the vector's number for its device is the dot's or higher.
    pub fn is_in(self, vector: &VersionVector) -> bool {
        vector.get(self.device) >= self.counter
    }
}

/// A version vector: per device, the export counter up to which it holds the changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersionVector(BTreeMap<DeviceName, u64>);

impl VersionVector {
    pub fn new() -> Self {
        Self::default()
    }

    /// A vector of the given pairs, such as `[(a, 3), (b, 1)]`.
    pub fn of(pairs: &[(DeviceName, u64)]) -> Self {
        let mut vector = Self::new();
        for &(device, counter) in pairs {
            vector.raise(device, counter);
        }
        vector
    }

    /// The number of the device, 0 when the vector has none.
    pub fn get(&self, device: DeviceName) -> u64 {
        self.0.get(&device).copied().unwrap_or(0)
    }

    /// Takes the larger of the device's number and `counter`.
    pub fn raise(&mut self, device: DeviceName, counter: u64) {
        let entry = self.0.entry(device).or_insert(0);
        *entry = (*entry).max(counter);
    }

    /// Takes, per device, the larger of the two numbers (ADR 115, decision 4).
    pub fn merge(&mut self, other: &VersionVector) {
        for (&device, &counter) in &other.0 {
            self.raise(device, counter);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: DeviceName = DeviceName('a');
    const B: DeviceName = DeviceName('b');

    // ドットは、ベクトルの同じ端末の番号がドットの番号以上のとき、ベクトルに含まれる。
    #[test]
    fn a_dot_is_in_a_vector_up_to_the_vector_number() {
        let vector = VersionVector::of(&[(A, 3)]);
        assert!(Dot::new(A, 2).is_in(&vector));
        assert!(Dot::new(A, 3).is_in(&vector));
        assert!(!Dot::new(A, 4).is_in(&vector));
        assert!(!Dot::new(B, 1).is_in(&vector));
    }

    // ベクトルを合わせると、端末ごとに大きいほうの番号が残る。
    #[test]
    fn merging_vectors_keeps_the_larger_number_per_device() {
        let mut vector = VersionVector::of(&[(A, 3), (B, 1)]);
        vector.merge(&VersionVector::of(&[(A, 2), (B, 4)]));
        assert_eq!(vector, VersionVector::of(&[(A, 3), (B, 4)]));
    }
}
