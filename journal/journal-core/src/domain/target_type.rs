//! What a property belongs to: a page or an item.

/// The kind of the target of a property, as the `target_type` column of `properties` and
/// `property_list_items` stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetType {
    Page,
    Item,
}

impl TargetType {
    pub const ALL: [TargetType; 2] = [TargetType::Page, TargetType::Item];

    /// The name of the kind, as the database stores it.
    pub fn as_str(self) -> &'static str {
        match self {
            TargetType::Page => "page",
            TargetType::Item => "item",
        }
    }
}
