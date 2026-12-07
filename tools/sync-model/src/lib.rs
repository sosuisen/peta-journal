//! A small model of the sync rules of ADR 115, checked before they are built (ADR 116, step 1).
//!
//! - [`dropbox`]: the cloud storage, as the rules of Dropbox say.
//! - [`ids`], [`files`]: the dots, the version vectors, the page file and the sync-info file.
//! - [`rules`]: the decisions 4 and 5 of ADR 115 as one pure function, and the fixed case 3 of
//!   issue #1795 as another.
//! - [`world`]: the devices, their events, and the ghost record that the rules never read.
//! - [`properties`]: the properties of ADR 116, checked against the ghost record.

pub mod dropbox;
pub mod files;
pub mod ids;
pub mod properties;
pub mod rules;
pub mod world;
