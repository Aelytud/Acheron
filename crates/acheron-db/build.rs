//! `sqlx::migrate!` embeds the migrations but does not notice new files.

fn main() {
    println!("cargo:rerun-if-changed=../../migrations");
}
