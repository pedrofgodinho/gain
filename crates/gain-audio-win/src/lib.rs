//! Ergonomic Windows Core Audio (WASAPI) backend for `gain`.
//!
//! Encapsulates COM audio interfaces on a dedicated MTA thread and communicates
//! with the rest of the application via `gain_core` commands and events.
