#![forbid(unsafe_code)]
#![deny(clippy::all, clippy::pedantic)]

mod tools;

fn main() {
    tracing_subscriber::fmt::init();
    tracing::info!("retrace scaffold");
}
