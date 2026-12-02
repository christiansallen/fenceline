//! Words the player reads for errors and refusals.

use fenceline_core::game::Rejection;
use fenceline_net::Refusal;

pub fn rejection(rejection: Rejection) -> String {
    match rejection {
        Rejection::NotYourTurn => "It is not your turn.",
        Rejection::WrongPhase => "That move does not fit this part of the game.",
        Rejection::OffBoard => "That square is not on the board.",
        Rejection::MustMove => "Move the piece at least one square first.",
        Rejection::Occupied => "That square is taken.",
        Rejection::NoSuchPiece => "That piece is not yours.",
        Rejection::Unreachable => "That piece cannot reach that square.",
        Rejection::WallRequired => "Build a wall on a side of the square you moved to.",
        Rejection::WallNotAllowed => "You have no walls left.",
        Rejection::WallTaken => "That side already has a wall.",
        Rejection::NoBreaker => "You have already used your wall breaker.",
    }
    .to_string()
}

pub fn refusal(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::WrongCode => "That code does not match the table.",
        Refusal::TableFull => "That table is full.",
        Refusal::GameInProgress => "That game has already started.",
        Refusal::InvalidName => "Enter a name of 1 to 20 characters.",
        Refusal::Removed => "The host removed you from the table.",
    }
}
