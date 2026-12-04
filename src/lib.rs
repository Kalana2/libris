//! Libris: a library management system.
//!
//! The domain, storage and use-case layers live here. The `libris`
//! binary (and later an MCP server) are thin clients of this crate.

pub mod domain;
pub mod repository;
pub mod service;

pub use domain::error::LibrisError;
