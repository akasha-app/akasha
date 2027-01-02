//! What turns an AI agent into a secretary of one person's own: what notices
//! changes and keeps them, what wakes the agent, the runs it starts, the
//! confinement around it, and the page where the person sees all of it.

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
compile_error!("the agent can be confined on macOS and Linux only");

mod agent;
pub mod alarm;
pub mod ask;
pub mod attention;
pub mod by_hand;
pub mod changed;
pub mod check;
pub mod components;
pub mod config;
pub mod confine;
pub mod consent;
pub mod crew;
pub mod diary;
pub mod dream;
pub mod erase;
pub mod error;
pub mod folders;
pub mod inbox;
pub mod install;
pub mod journal;
pub mod judge;
pub mod library;
mod markdown;
mod order;
pub mod outside;
pub mod permission;
pub mod places;
pub mod planted;
pub mod prefilter;
pub mod process;
pub mod program;
pub mod progress;
pub mod proxy;
pub mod records;
pub mod reports;
pub mod repository;
pub mod run;
pub mod said;
pub mod senses;
pub mod serve;
pub mod service;
pub mod shown;
pub mod skills;
pub mod standing;
pub mod status;
pub mod tasks;
pub mod triage;
mod tries;
pub mod variables;
pub mod wake;
pub mod web;
pub mod words;
