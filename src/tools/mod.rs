#![allow(unused_imports, dead_code)]

mod r#trait;
pub use r#trait::Tool;

mod types;
pub use types::{ToolResult, ToolStatus};

#[cfg(test)]
mod tests;
