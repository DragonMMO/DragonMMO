//! How the program begins, and how it says what went wrong. Most players start it with a double-click, and then its text
//! is gone together with the program.

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::game;

fn found() -> Option<PathBuf> {
    let starts = [std::env::current_dir(), std::env::current_exe()];
    packs::find(&starts.into_iter().flatten().collect::<Vec<_>>())
}

/// The folder with the assets, after getting what is missing in it.
pub fn assets() -> Result<PathBuf, Box<dyn Error>> {
    let found = found().ok_or(
        "The folder \"assets\" is missing. If you have just downloaded the game, unpack the whole zip first, and start \
         the game from the unpacked folder.",
    )?;
    Ok(packs::ready(&found, &game::data_folder()?)?)
}

/// Runs the game, and keeps the text on screen if it fails.
pub fn watch(play: fn() -> Result<(), Box<dyn Error>>) -> ExitCode {
    let why = match std::panic::catch_unwind(play) {
        Ok(Ok(())) => return ExitCode::SUCCESS,
        Ok(Err(error)) => error.to_string(),
        Err(_) => "The game has crashed. The lines above say where.".into(),
    };
    eprintln!("\n{why}");
    // Whoever works on the game has a terminal that stays open.
    if !found().is_some_and(|assets| packs::in_project(&assets)) {
        eprintln!("\nIf you need help, copy this text and ask on Discord: https://discord.gg/9RkuZuSSH");
        eprintln!("Press Enter to close this window.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    ExitCode::FAILURE
}
