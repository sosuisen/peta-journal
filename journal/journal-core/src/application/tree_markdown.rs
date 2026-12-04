//! Converts between items, Tree Markdown (nested list format) and Flat Markdown.

use crate::domain::model::Item;
use crate::infrastructure::persistence::property_repository::{ListProps, ScalarProps};

use super::flat_markdown_serializer;

/// Converts a list of items to Tree Markdown, with levels relative to the minimum level.
pub fn items_to_tree_markdown(items: &[Item]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let min_level = items.iter().map(|i| i.level).min().unwrap_or(1);
    let mut sb = String::new();
    for (i, item) in items.iter().enumerate() {
        let depth = (item.level - min_level).max(0) as usize;
        let indent = "  ".repeat(depth);
        let mut lines = item.body.split('\n');
        sb.push_str(&indent);
        sb.push_str("- ");
        sb.push_str(lines.next().unwrap_or(""));
        for line in lines {
            sb.push('\n');
            sb.push_str(&indent);
            sb.push_str("  ");
            sb.push_str(line);
        }
        if i < items.len() - 1 {
            sb.push('\n');
        }
    }
    sb
}

/// Converts a list of items to Flat Markdown, including properties in the metadata line.
pub fn items_to_flat_markdown(
    items: &[Item],
    scalar_props: &ScalarProps,
    list_props: &ListProps,
) -> String {
    flat_markdown_serializer::serialize(items, scalar_props, list_props)
}
