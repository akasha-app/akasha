//! `akasha serve` with a Gate that leads to a made-up service: a run calls it
//! through its proxy, Akasha judges as its hook, and the person answers on the
//! Desk. Nothing of it needs an account of anybody's.

mod accounts;
mod ais;
mod calls;
mod desk;
mod hub;
mod lab;
mod notices;
mod plans;
mod run;
mod sweep;
mod wire;
