//! Lõi bộ gõ tiếng Việt, không phụ thuộc nền tảng.
pub mod charset;
pub mod engine;
pub mod settings;
pub use charset::Charset;
pub use engine::{Engine, KeyResult, Method, Options};
pub use settings::{Hotkey, Macro, Settings};
