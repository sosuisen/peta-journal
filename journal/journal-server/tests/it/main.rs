//! The integration tests in one test binary, apart from the MCP tests in `mcp`. Each file used
//! to be a binary of its own, and every change to the server linked each of them again. One
//! binary is linked once.

mod api;
mod apps;
mod asset_names;
mod client_id;
#[path = "../common/mod.rs"]
mod common;
mod frontend;
mod page_files;
mod routes;
mod temp_folders;
mod throwaway;
mod watch;
