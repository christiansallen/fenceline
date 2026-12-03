use fenceline_core::board::{Dir, Pos};
use fenceline_core::game::{Action, Game, Phase, Player, Rejection};

fn p(row: u8, col: u8) -> Pos {
    Pos::new(row, col).expect("on the board")
}

/// A three-player game in play with player 1 to move; their circle is at (0,6) with a wall
/// on its west side.
fn three() -> Game {
    let mut game = Game::new(3).unwrap();
    for (row, col) in [(0, 0), (0, 6), (6, 6), (6, 0), (3, 6), (3, 0)] {
        let actor = game.actor().unwrap();
        game.apply(actor, Action::Place(p(row, col))).unwrap();
    }
    assert_eq!(game.phase(), Phase::Playing);
    assert_eq!(game.actor(), Some(Player(1)));
    game.with_wall(p(0, 6), Dir::West)
}

fn smash(piece: u8, to: Pos, wall: Option<Dir>) -> Action {
    Action::Break { piece, to, wall }
}

#[test]
fn only_games_of_three_or_more_have_breakers() {
    let two = Game::new(2).unwrap();
    assert!(!two.has_breaker(Player(0)));
    let four = Game::new(4).unwrap();
    assert!((0..4).all(|i| four.has_breaker(Player(i))));
}

#[test]
fn a_breaker_steps_through_a_wall_and_destroys_it() {
    let mut game = three();
    game.apply(Player(1), smash(0, p(0, 5), Some(Dir::South)))
        .unwrap();
    assert_eq!(game.pieces(Player(1))[0], p(0, 5));
    assert!(game.walls().is_open(p(0, 6), Dir::West));
    assert!(!game.walls().is_open(p(0, 5), Dir::South));
    assert!(!game.has_breaker(Player(1)));
    assert!(game.has_breaker(Player(2)));
    assert!(game.last_turn().unwrap().broke);
}

#[test]
fn a_breaker_works_once_per_game() {
    let mut game = three();
    game.apply(Player(1), smash(0, p(0, 5), Some(Dir::South)))
        .unwrap();
    let mut game = game.with_wall(p(3, 6), Dir::West);
    for player in [Player(2), Player(0)] {
        let action = game.legal_actions(player)[0];
        game.apply(player, action).unwrap();
    }
    assert_eq!(
        game.apply(Player(1), smash(1, p(3, 5), Some(Dir::North))),
        Err(Rejection::NoBreaker)
    );
}

/// A three-player game placed at `spots` (snake order), now in play with player 1 to move.
fn placed(spots: [(u8, u8); 6]) -> Game {
    let mut game = Game::new(3).unwrap();
    for (row, col) in spots {
        let actor = game.actor().unwrap();
        game.apply(actor, Action::Place(p(row, col))).unwrap();
    }
    game
}

#[test]
fn only_a_wall_can_be_broken() {
    let mut game = three();
    // An open edge, and a square two steps away.
    assert_eq!(
        game.apply(Player(1), smash(0, p(1, 6), None)),
        Err(Rejection::Unreachable)
    );
    assert_eq!(
        game.apply(Player(1), smash(0, p(0, 4), None)),
        Err(Rejection::Unreachable)
    );
    // A wall with a piece behind it.
    let mut game =
        placed([(0, 0), (0, 6), (6, 6), (6, 0), (5, 6), (3, 0)]).with_wall(p(5, 6), Dir::South);
    assert_eq!(
        game.apply(Player(1), smash(1, p(6, 6), None)),
        Err(Rejection::Unreachable)
    );
}

#[test]
fn a_failed_break_changes_nothing() {
    let mut game = three();
    let before = game.clone();
    assert_eq!(
        game.apply(Player(1), smash(0, p(0, 5), Some(Dir::North))),
        Err(Rejection::WallTaken)
    );
    assert_eq!(game, before);
}

#[test]
fn breaking_a_wall_forgets_who_built_it() {
    let mut game = placed([(0, 0), (0, 6), (6, 6), (6, 0), (3, 6), (3, 0)]);
    let turn = |piece, to, wall| Action::Turn { piece, to, wall };
    game.apply(Player(1), turn(0, p(0, 5), Some(Dir::East)))
        .unwrap();
    assert_eq!(game.wall_owner(p(0, 5), Dir::East), Some(Player(1)));
    game.apply(Player(2), turn(0, p(5, 6), Some(Dir::West)))
        .unwrap();
    game.apply(Player(0), turn(0, p(1, 0), Some(Dir::South)))
        .unwrap();
    game.apply(Player(1), smash(0, p(0, 6), Some(Dir::South)))
        .unwrap();
    assert_eq!(game.wall_owner(p(0, 5), Dir::East), None);
}

#[test]
fn breaking_in_reopens_a_claimed_region() {
    // Player 0's circle has the two squares (0,0) and (1,0) to itself.
    let mut game = placed([(0, 0), (0, 6), (6, 6), (6, 0), (1, 1), (3, 3)])
        .with_wall(p(0, 0), Dir::East)
        .with_wall(p(1, 0), Dir::East)
        .with_wall(p(1, 0), Dir::South);
    assert_eq!(game.scores()[0], 2);
    // Player 1's square breaks in from (1,1) and walls itself in alongside.
    game.apply(Player(1), smash(1, p(1, 0), Some(Dir::East)))
        .unwrap();
    assert_eq!(game.scores()[0], 0);
}

#[test]
fn legal_actions_offer_breaks_only_while_the_breaker_lasts() {
    let game = three();
    assert!(
        game.legal_actions(Player(1))
            .iter()
            .any(|a| matches!(a, Action::Break { to, .. } if *to == p(0, 5)))
    );
    let two = {
        let mut g = Game::new(2).unwrap();
        for (row, col) in [(0, 0), (0, 6), (6, 6), (6, 0)] {
            let actor = g.actor().unwrap();
            g.apply(actor, Action::Place(p(row, col))).unwrap();
        }
        g.with_wall(p(0, 6), Dir::West)
    };
    assert!(
        two.legal_actions(Player(1))
            .iter()
            .all(|a| !matches!(a, Action::Break { .. }))
    );
}

#[test]
fn the_computer_saves_its_breaker_when_breaking_wins_nothing() {
    use fenceline_core::ai::choose;
    use fenceline_core::rng::Rng;
    let game = three();
    for seed in 0..20 {
        let action = choose(&game, Player(1), &mut Rng::new(seed)).unwrap();
        assert!(
            !matches!(action, Action::Break { .. }),
            "seed {seed}: {action:?}"
        );
    }
}

#[test]
fn the_computer_breaks_a_wall_only_to_win_or_take_back_squares() {
    use fenceline_core::ai::choose;
    use fenceline_core::rng::Rng;
    for seed in 0..4 {
        let mut rng = Rng::new(seed);
        let mut game = Game::new(3).unwrap();
        while let Some(actor) = game.actor() {
            let action = choose(&game, actor, &mut rng).expect("an action");
            let before = game.scores();
            game.apply(actor, action).unwrap();
            if matches!(action, Action::Break { .. }) {
                let after = game.scores();
                let me = actor.index();
                let gained = after[me] > before[me];
                let took = (0..3).any(|i| i != me && after[i] < before[i]);
                assert!(
                    gained || took || game.outcome().is_some(),
                    "seed {seed}: wasted break {action:?}"
                );
            }
        }
    }
}
