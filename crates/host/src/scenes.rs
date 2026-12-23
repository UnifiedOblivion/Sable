//! Every picture and film of Sable that the project's pages show, drawn by
//! the shell's own code from made-up data. `scripts/make-media.ps1` runs
//! these tests and packs what they write. No window, hotkey, screen or saved
//! setting is touched.
//!
//! `SABLE_SCENES=<folder> cargo test -p sable --bin sable scenes:: -- --ignored`
use super::*;
mod cast;
mod desk;
mod land;
mod loops;
mod play;
mod sound;
mod stage;
mod stills;
mod tour;

/// The folder everything is written to.
fn out() -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(
        std::env::var("SABLE_SCENES").expect("SABLE_SCENES names the folder"),
    );
    assert!(files::allowed(&dir), "a safe local folder");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
/// `SABLE_DRAFT` makes everything small and quick, to look at a scene without
/// waiting for it.
fn draft() -> bool {
    std::env::var_os("SABLE_DRAFT").is_some()
}
/// The lake, drawn once and kept beside the pictures.
fn lake() -> land::Land {
    let (w, h) = if draft() { (1280, 720) } else { (3200, 1800) };
    land::Land::kept(&out().join(format!("lake-{w}.raw")), w, h)
}
