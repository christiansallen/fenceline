//! The clack of a wall being built and the fanfare at the end of a game, each loaded once
//! and played over whatever else is playing.

use std::cell::RefCell;

use nsh_core::prelude::*;

/// Made by `scripts/wall-sound.py` and `scripts/win-sound.py`.
const WALL: &[u8] = include_bytes!("../../assets/sounds/wall.wav");
const WIN: &[u8] = include_bytes!("../../assets/sounds/win.wav");
/// How loud each plays; the clack should sit under a conversation, the fanfare above it.
const WALL_VOLUME: f32 = 0.55;
const WIN_VOLUME: f32 = 0.8;

thread_local! {
    static LOADED: RefCell<Option<Sound>> = const { RefCell::new(None) };
    static FANFARE: RefCell<Option<Sound>> = const { RefCell::new(None) };
}

/// Starts decoding the sounds. A device that cannot play sound simply stays quiet.
pub fn load() {
    spawn(async {
        if let Ok(sound) = load_sound(WALL).await {
            LOADED.with(|s| *s.borrow_mut() = Some(sound));
        }
        if let Ok(sound) = load_sound(WIN).await {
            FANFARE.with(|s| *s.borrow_mut() = Some(sound));
        }
    });
}

/// Plays the fanfare for the end of a game.
pub fn win() {
    FANFARE.with(|s| {
        if let Some(sound) = s.borrow().as_ref() {
            sound.play(WIN_VOLUME, 1.0);
        }
    });
}

/// Plays the clack, a touch higher or lower each time so a run of walls does not drone.
pub fn wall(variation: u8) {
    let rate = 0.94 + f32::from(variation % 5) * 0.03;
    LOADED.with(|s| {
        if let Some(sound) = s.borrow().as_ref() {
            sound.play(WALL_VOLUME, rate);
        }
    });
}
