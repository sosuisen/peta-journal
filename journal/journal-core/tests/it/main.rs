//! The behaviour of the journal core, tested through its own entrance and parts rather than
//! through the server (ADR 058). One binary holds all the files, so a change links one test
//! program, not one per file.

#[path = "../common/mod.rs"]
mod common;

mod atlas;
mod atlas_sync;
#[cfg(feature = "extensions")]
mod auto_template;
mod batch;
mod batch_insert;
mod callout_migration;
mod changes_told;
mod clock_set_back;
mod clocks_apart;
mod config;
mod creating_items;
mod definitions_sync;
mod export_queue;
#[cfg(feature = "extensions")]
mod extensions;
mod find_doc;
mod folder_sync;
mod following_links;
mod group_delete;
mod item_merge;
mod items_the_other_device_never_saw;
mod journals;
mod lost_content;
mod markdown_conversions;
mod move_and_edit_in_any_order;
mod moved_item_and_copies;
mod moving_items;
mod new_database;
mod page_properties;
mod pages;
mod plain_atlas;
mod properties;
mod search;
mod spelling_on_disk;
mod stash;
mod sync_matrix;
mod tasks;
mod this_device;
mod transclusion;
mod two_blocks;
mod unclosed_blocks;
mod updating_items;
mod writing_files;
