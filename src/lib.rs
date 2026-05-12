#![forbid(unsafe_code)]
#![deny(clippy::all, clippy::pedantic)]
// 以下 lints 在生成的 tonic 代码中触发，全局允许
#![allow(
    clippy::missing_errors_doc,
    clippy::doc_markdown,
    clippy::default_trait_access
)]

pub mod tools;

include!(concat!(env!("OUT_DIR"), "/retrace.rs"));
