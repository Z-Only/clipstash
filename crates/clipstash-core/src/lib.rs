#[macro_use]
extern crate rust_i18n;

i18n!("locales", fallback = "en");

pub mod clip;
pub mod content_type;
pub mod db;
pub mod error;
pub mod ipc;
pub mod locale;
pub mod paths;

pub use clip::Clip;
pub use content_type::ContentType;
pub use error::ClipstashError;
