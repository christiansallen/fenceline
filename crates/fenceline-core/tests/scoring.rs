use fenceline_core::board::{Dir, Pos, SIZE};
use fenceline_core::game::{Action, EndReason, Event, Game, Phase, Player};

fn p(row: u8, col: u8) -> Pos {
    Pos::new(row, col).expect("on the board")
}

fn placed(players: usize, spots: &[(u8, u8)]) -> Game {
    let mut game = Game::new(players).expect("supported");
    for &(row, col) in spots {
        let actor = game.actor().expect("someone places");
        game.apply(actor, Action::Place(p(row, col)))
            .expect("legal");
    }
    game
}

/// Walls every edge east of `col`, optionally leaving one row open.
fn wall_column(mut game: Game, col: u8, skip_row: Option<u8>) -> Game {
    for row in (0..SIZE).filter(|&r| Some(r) != skip_row) {
        game = game.with_wall(p(row, col), Dir::East);
    }
    game
}

fn turn(piece: u8, to: Pos, wall: Option<Dir>) -> Action {
    Action::Turn { piece, to, wall }
}

#[test]
fn open_board_is_one_region() {
    let game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    let regions = game.regions();
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].squares.len(), 49);
    assert_eq!(regions[0].owners, vec![Player(0), Player(1)]);
}

#[test]
fn full_wall_line_splits_board() {
    let game = wall_column(placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]), 2, None);
    let mut sizes: Vec<usize> = game.regions().iter().map(|r| r.squares.len()).collect();
    sizes.sort_unstable();
    assert_eq!(sizes, vec![21, 28]);
}

#[test]
fn separated_game_ends_and_scores() {
    let mut game = wall_column(placed(2, &[(0, 0), (6, 4), (5, 6), (1, 0)]), 2, Some(6));
    let events = game
        .apply(Player(1), turn(0, p(6, 3), Some(Dir::West)))
        .unwrap();
    assert_eq!(game.phase(), Phase::Over);
    assert_eq!(game.actor(), None);
    let outcome = game.outcome().expect("game over");
    assert_eq!(outcome.reason, EndReason::Separated);
    assert_eq!(outcome.scores, vec![21, 28]);
    assert_eq!(outcome.winners, vec![Player(1)]);
    assert!(matches!(events.last(), Some(Event::Ended(_))));
}

#[test]
fn shared_region_scores_nobody() {
    let game = wall_column(placed(2, &[(0, 0), (6, 6), (5, 6), (3, 5)]), 2, None);
    assert_eq!(game.scores(), vec![21, 0]);
    assert_eq!(game.phase(), Phase::Playing);
}

#[test]
fn empty_region_scores_nobody() {
    let game = wall_column(
        wall_column(placed(2, &[(0, 0), (6, 6), (5, 6), (1, 0)]), 1, None),
        4,
        None,
    );
    assert_eq!(game.scores(), vec![14, 14]);
}

#[test]
fn one_player_out_of_walls_keeps_moving() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]).with_walls_left(Player(1), 0);
    game.apply(Player(1), turn(0, p(5, 6), None)).unwrap();
    assert_eq!(game.phase(), Phase::Playing);
    game.apply(Player(0), turn(0, p(0, 1), Some(Dir::South)))
        .unwrap();
    assert_eq!(game.actor(), Some(Player(1)));
    assert_eq!(game.walls_left(Player(0)), 15);
}

#[test]
fn all_out_of_walls_ends_game() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)])
        .with_walls_left(Player(0), 0)
        .with_walls_left(Player(1), 1);
    game.apply(Player(1), turn(0, p(6, 6), Some(Dir::North)))
        .unwrap();
    let outcome = game.outcome().expect("game over");
    assert_eq!(outcome.reason, EndReason::OutOfWalls);
    assert_eq!(outcome.scores, vec![0, 0]);
    assert_eq!(outcome.winners, vec![Player(0), Player(1)]);
}

#[test]
fn tie_broken_by_largest_region() {
    let game = placed(2, &[(0, 0), (6, 6), (0, 6), (0, 1)]);
    let game = wall_column(wall_column(game, 0, None), 1, None);
    let mut game = wall_column(game, 4, Some(6));
    game.apply(Player(1), turn(0, p(6, 5), Some(Dir::West)))
        .unwrap();
    let outcome = game.outcome().expect("game over");
    assert_eq!(outcome.scores, vec![14, 14]);
    assert_eq!(outcome.largest, vec![7, 14]);
    assert_eq!(outcome.winners, vec![Player(1)]);
}

#[test]
fn game_ends_when_shared_regions_are_frozen() {
    let game = placed(3, &[(0, 0), (1, 0), (0, 6), (6, 6), (2, 0), (3, 0)]);
    let mut game = wall_column(game, 4, None)
        .with_walls_left(Player(0), 0)
        .with_walls_left(Player(1), 0);
    game.apply(Player(1), turn(0, p(1, 1), None)).unwrap();
    let outcome = game.outcome().expect("nothing can change any more");
    assert_eq!(outcome.reason, EndReason::OutOfWalls);
    assert_eq!(outcome.scores, vec![0, 0, 14]);
    assert_eq!(outcome.winners, vec![Player(2)]);
}

#[test]
fn no_territory_during_placement() {
    let mut game = Game::new(2).unwrap();
    game.apply(Player(0), Action::Place(p(3, 3))).unwrap();
    assert_eq!(game.scores(), vec![0, 0]);
}
