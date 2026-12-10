//! # fiberweave-core
//!
//! Automatic FTTH/GPON network design. Give it the streets and buildings of a
//! town and it returns a buildable network: the civil route, splitter
//! cabinets, distribution boxes, cable sizes, a bill of materials, and the
//! optical power every single home will receive.
//!
//! The crate does no I/O and compiles to WebAssembly.
//!
//! ```
//! use fiberweave_core::{design, Config, Prepared, Site};
//!
//! let site = Site::from_json(include_str!("../data/hamlet.json")).unwrap();
//! let prepared = Prepared::new(site);
//! let plan = design(&prepared, &Config::default()).unwrap();
//! assert!(plan.stats.homes > 0);
//! assert_eq!(plan.stats.homes_weak, 0);
//! ```

pub mod config;
pub mod design;
pub mod fibres;
pub mod geo;
pub mod graph;
pub mod plan;
pub mod site;

pub use config::{pon_class, splitter_loss_db, Config, Deploy, PonClass, PON_CLASSES};
pub use design::{design, homes_in, DesignError};
pub use graph::Prepared;
pub use plan::Plan;
pub use site::{Building, Road, Site, SiteError};
