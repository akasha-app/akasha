//! What turns an AI agent into a secretary of one person's own: Reflex, which
//! starts the agent when something waits, the runs it starts, and the
//! confinement around the agent.

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
compile_error!("the agent can be confined on macOS and Linux only");

pub mod check;
pub mod components;
pub mod config;
pub mod confine;
pub mod error;
pub mod inbox;
pub mod journal;
pub mod permission;
pub mod places;
pub mod plan;
pub mod process;
pub mod program;
pub mod proxy;
pub mod records;
pub mod reflex;
pub mod run;
pub mod senses;
pub mod skills;
pub mod status;
pub mod tasks;
