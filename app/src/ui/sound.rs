//! The clack of a wall being built, loaded once and played over whatever else is playing.

use std::cell::RefCell;

use nsh_core::prelude::*;

/// Made by `scripts/wall-sound.py`.
const WALL: &[u8] = include_bytes!("../../assets/sounds/wall.wav");
/// How loud the clack plays; it should sit under a conversation, not over it.
const WALL_VOLUME: f32 = 0.55;

thread_local! {
    static LOADED: RefCell<Option<Sound>> = const { RefCell::new(None) };
}

/// Starts decoding the sounds. A device that cannot play sound simply stays quiet.
pub fn load() {
    spawn(async {
        if let Ok(sound) = load_sound(WALL).await {
            LOADED.with(|s| *s.borrow_mut() = Some(sound));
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
