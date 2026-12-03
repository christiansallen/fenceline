use fenceline_core::board::{Dir, Pos};
use fenceline_core::game::{Action, Game, LastTurn, Phase, Player, Rejection};

fn p(row: u8, col: u8) -> Pos {
    Pos::new(row, col).expect("on the board")
}

/// Places every piece in the given order and returns the game, now in play.
fn placed(players: usize, spots: &[(u8, u8)]) -> Game {
    let mut game = Game::new(players).expect("supported");
    for &(row, col) in spots {
        let actor = game.actor().expect("someone places");
        game.apply(actor, Action::Place(p(row, col)))
            .expect("legal placement");
    }
    assert_eq!(game.phase(), Phase::Playing);
    game
}

fn turn(piece: u8, to: Pos, wall: Option<Dir>) -> Action {
    Action::Turn { piece, to, wall }
}

#[test]
fn unsupported_player_counts_are_refused() {
    assert!(Game::new(1).is_err());
    assert!(Game::new(5).is_err());
    assert_eq!(Game::new(2).unwrap().walls_left(Player(1)), 28);
    assert_eq!(Game::new(3).unwrap().walls_left(Player(2)), 22);
    assert_eq!(Game::new(4).unwrap().walls_left(Player(3)), 18);
}

#[test]
fn snake_placement_order_for_three() {
    let mut game = Game::new(3).unwrap();
    let mut order = Vec::new();
    for spot in 0..6 {
        let actor = game.actor().unwrap();
        order.push(actor.0);
        game.apply(actor, Action::Place(p(0, spot))).unwrap();
    }
    assert_eq!(order, vec![0, 1, 2, 2, 1, 0]);
}

#[test]
fn play_starts_with_player_one() {
    let game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    assert_eq!(game.actor(), Some(Player(1)));
    assert_eq!(game.pieces(Player(1)), &[p(6, 6), p(6, 0)]);
}

#[test]
fn cannot_place_on_occupied() {
    let mut game = Game::new(2).unwrap();
    game.apply(Player(0), Action::Place(p(3, 3))).unwrap();
    assert_eq!(
        game.apply(Player(1), Action::Place(p(3, 3))),
        Err(Rejection::Occupied)
    );
}

#[test]
fn two_step_blocked_by_wall() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]).with_wall(p(6, 0), Dir::East);
    assert_eq!(
        game.apply(Player(1), turn(1, p(6, 2), Some(Dir::North))),
        Err(Rejection::Unreachable)
    );
    assert!(!game.destinations(Player(1), 1).contains(&p(6, 1)));
}

#[test]
fn cannot_pass_through_piece() {
    let mut game = placed(2, &[(3, 3), (3, 4), (6, 6), (0, 0)]);
    assert_eq!(
        game.apply(Player(1), turn(0, p(3, 2), Some(Dir::North))),
        Err(Rejection::Unreachable)
    );
    assert!(!game.destinations(Player(1), 0).contains(&p(3, 3)));
}

fn sorted(mut v: Vec<Pos>) -> Vec<Pos> {
    v.sort();
    v
}

#[test]
fn circle_steps_one_square_in_any_of_eight_directions() {
    // Player 1's first piece (the circle) sits in the corner at (6, 6).
    let game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    assert_eq!(
        sorted(game.destinations(Player(1), 0)),
        vec![p(5, 5), p(5, 6), p(6, 5)]
    );
    let open = placed(2, &[(0, 0), (3, 3), (6, 0), (0, 6)]);
    assert_eq!(open.destinations(Player(1), 0).len(), 8);
}

#[test]
fn circle_diagonal_needs_one_open_route_around_the_corner() {
    let one_wall = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]).with_wall(p(6, 6), Dir::North);
    assert!(one_wall.destinations(Player(1), 0).contains(&p(5, 5)));
    let sealed = one_wall.with_wall(p(6, 6), Dir::West);
    assert!(!sealed.destinations(Player(1), 0).contains(&p(5, 5)));
    let far_corner = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)])
        .with_wall(p(5, 6), Dir::West)
        .with_wall(p(6, 5), Dir::North);
    assert!(!far_corner.destinations(Player(1), 0).contains(&p(5, 5)));
}

#[test]
fn circle_goes_round_a_piece_on_one_corner_by_the_other() {
    let game = placed(2, &[(5, 6), (6, 6), (6, 0), (0, 6)]);
    assert!(game.destinations(Player(1), 0).contains(&p(5, 5)));
}

#[test]
fn circle_hemmed_in_by_walls_and_a_piece_cannot_slip_out_diagonally() {
    // The circle at (6, 6) has the border on two sides, a wall on its west side and a piece
    // on its north side: every way out is blocked, so the open diagonal is out of reach.
    let game = placed(2, &[(5, 6), (6, 6), (6, 0), (0, 6)]).with_wall(p(6, 6), Dir::West);
    assert!(game.destinations(Player(1), 0).is_empty());
}

#[test]
fn square_moves_one_or_two_in_a_straight_line() {
    // Player 1's second piece (the square) sits in the corner at (6, 0).
    let game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    assert_eq!(
        sorted(game.destinations(Player(1), 1)),
        vec![p(4, 0), p(5, 0), p(6, 1), p(6, 2)]
    );
    assert!(!game.destinations(Player(1), 1).contains(&p(5, 1)));
}

#[test]
fn square_cannot_jump_a_piece() {
    let game = placed(2, &[(0, 0), (6, 6), (6, 0), (5, 0)]);
    assert_eq!(
        sorted(game.destinations(Player(1), 1)),
        vec![p(6, 1), p(6, 2)]
    );
}

#[test]
fn one_step_move_then_wall() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    game.apply(Player(1), turn(0, p(5, 6), Some(Dir::North)))
        .unwrap();
    assert_eq!(game.pieces(Player(1))[0], p(5, 6));
    assert!(!game.walls().is_open(p(5, 6), Dir::North));
    assert_eq!(game.walls_left(Player(1)), 27);
    assert_eq!(game.actor(), Some(Player(0)));
}

#[test]
fn wall_required_when_available() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    assert_eq!(
        game.apply(Player(1), turn(0, p(5, 6), None)),
        Err(Rejection::WallRequired)
    );
}

#[test]
fn wall_must_be_open() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    assert_eq!(
        game.apply(Player(1), turn(0, p(5, 6), Some(Dir::East))),
        Err(Rejection::WallTaken)
    );
}

#[test]
fn wall_not_allowed_when_supply_empty() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]).with_walls_left(Player(1), 0);
    assert_eq!(
        game.apply(Player(1), turn(0, p(5, 6), Some(Dir::North))),
        Err(Rejection::WallNotAllowed)
    );
    game.apply(Player(1), turn(0, p(5, 6), None)).unwrap();
    assert_eq!(game.actor(), Some(Player(0)));
}

#[test]
fn rejects_out_of_turn_and_wrong_phase() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    assert_eq!(
        game.apply(Player(0), turn(0, p(0, 0), Some(Dir::East))),
        Err(Rejection::NotYourTurn)
    );
    assert_eq!(
        game.apply(Player(1), Action::Place(p(3, 3))),
        Err(Rejection::WrongPhase)
    );
    assert_eq!(
        game.apply(Player(1), turn(5, p(3, 3), None)),
        Err(Rejection::NoSuchPiece)
    );
}

#[test]
fn legal_actions_are_all_accepted() {
    let game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    let actions = game.legal_actions(Player(1));
    assert!(!actions.is_empty());
    assert!(game.legal_actions(Player(0)).is_empty());
    for action in actions {
        let mut copy = game.clone();
        copy.apply(Player(1), action)
            .unwrap_or_else(|e| panic!("{action:?}: {e:?}"));
    }
}

#[test]
fn cannot_stall_with_a_boxed_piece() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)])
        .with_wall(p(6, 0), Dir::North)
        .with_wall(p(6, 0), Dir::East);
    assert_eq!(
        game.apply(Player(1), turn(1, p(6, 0), None)),
        Err(Rejection::MustMove)
    );
    assert!(
        game.legal_actions(Player(1))
            .iter()
            .all(|a| matches!(a, Action::Turn { wall: Some(_), .. }))
    );
}

#[test]
fn boxed_pieces_only_may_pass_without_a_wall() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)])
        .with_wall(p(6, 0), Dir::North)
        .with_wall(p(6, 0), Dir::East)
        .with_wall(p(6, 6), Dir::North)
        .with_wall(p(6, 6), Dir::West);
    assert_eq!(game.legal_actions(Player(1)).len(), 2);
    game.apply(Player(1), turn(0, p(6, 6), None)).unwrap();
    assert_eq!(game.walls_left(Player(1)), 28);
}

#[test]
fn placement_off_the_board_rejected() {
    let mut game = Game::new(2).unwrap();
    for pos in [
        Pos { row: 7, col: 0 },
        Pos { row: 0, col: 9 },
        Pos { row: 255, col: 255 },
    ] {
        assert_eq!(
            game.apply(Player(0), Action::Place(pos)),
            Err(Rejection::OffBoard)
        );
    }
    assert!(game.pieces(Player(0)).is_empty());
}

#[test]
fn a_piece_must_move_when_any_can() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    assert!(!game.destinations(Player(1), 0).contains(&p(6, 6)));
    assert_eq!(
        game.apply(Player(1), turn(0, p(6, 6), Some(Dir::North))),
        Err(Rejection::MustMove)
    );
    assert!(
        game.legal_actions(Player(1))
            .iter()
            .all(|a| !matches!(a, Action::Turn { piece: 0, to, .. } if *to == p(6, 6)))
    );
}

#[test]
fn a_player_whose_pieces_cannot_move_stays_put() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)])
        .with_wall(p(6, 6), Dir::North)
        .with_wall(p(6, 6), Dir::West)
        .with_wall(p(6, 0), Dir::North)
        .with_wall(p(6, 0), Dir::East);
    assert_eq!(game.destinations(Player(1), 0), vec![p(6, 6)]);
    assert!(game.apply(Player(1), turn(0, p(6, 6), None)).is_ok());
}

#[test]
fn walls_remember_who_built_them() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    game.apply(Player(1), turn(0, p(5, 6), Some(Dir::West)))
        .unwrap();
    assert_eq!(game.wall_owner(p(5, 6), Dir::West), Some(Player(1)));
    assert_eq!(game.wall_owner(p(5, 5), Dir::East), Some(Player(1)));
    assert_eq!(game.wall_owner(p(5, 6), Dir::North), None);
    assert_eq!(game.wall_owner(p(5, 6), Dir::East), None);
}

#[test]
fn the_last_turn_records_the_move_and_its_wall() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    assert_eq!(game.last_turn(), None);
    game.apply(Player(1), turn(0, p(5, 5), Some(Dir::North)))
        .unwrap();
    assert_eq!(
        game.last_turn(),
        Some(&LastTurn {
            player: Player(1),
            piece: 0,
            from: p(6, 6),
            to: p(5, 5),
            wall: Some(Dir::North),
            claimed: vec![0, 0],
            broke: false,
        })
    );
    assert_eq!(game.last_turn().unwrap().path(), vec![p(6, 6)]);
}

#[test]
fn a_square_moving_two_passes_through_the_middle() {
    let mut game = placed(2, &[(0, 0), (6, 6), (6, 0), (0, 6)]);
    game.apply(Player(1), turn(1, p(4, 0), Some(Dir::East)))
        .unwrap();
    assert_eq!(game.last_turn().unwrap().path(), vec![p(6, 0), p(5, 0)]);
}

#[test]
fn the_last_turn_counts_the_squares_it_claimed() {
    let game = placed(2, &[(6, 6), (1, 1), (6, 0), (5, 3)]);
    let mut game = game
        .with_wall(p(0, 1), Dir::East)
        .with_wall(p(0, 0), Dir::South);
    game.apply(Player(1), turn(0, p(0, 1), Some(Dir::South)))
        .unwrap();
    assert_eq!(game.last_turn().unwrap().claimed, vec![0, 2]);
}

/// Three players where seat 2's circle sits in the bottom-left corner beside seat 0's
/// square, and its square is walled into the bottom-right corner, so seat 2 cannot move.
fn seat_two_cannot_move() -> Game {
    placed(3, &[(0, 0), (2, 3), (6, 0), (6, 6), (3, 5), (6, 1)])
        .with_wall(p(6, 0), Dir::North)
        .with_wall(p(6, 6), Dir::North)
        .with_wall(p(6, 6), Dir::West)
}

#[test]
fn a_player_who_can_neither_move_nor_wall_is_skipped() {
    // Seat 2's pieces are walled into the bottom-left pair of squares with no walls left,
    // and the squares they could break through to are taken.
    let mut game = placed(3, &[(5, 0), (2, 3), (6, 0), (6, 1), (6, 2), (5, 1)])
        .with_wall(p(6, 0), Dir::North)
        .with_wall(p(6, 1), Dir::North)
        .with_wall(p(6, 1), Dir::East)
        .with_walls_left(Player(2), 0);
    game.apply(Player(1), turn(0, p(2, 2), Some(Dir::North)))
        .unwrap();
    assert_eq!(game.phase(), Phase::Playing);
    assert_eq!(game.actor(), Some(Player(0)));
}

#[test]
fn a_player_who_cannot_move_but_can_wall_still_takes_their_turn() {
    let mut game = seat_two_cannot_move();
    game.apply(Player(1), turn(0, p(2, 2), Some(Dir::North)))
        .unwrap();
    assert_eq!(game.actor(), Some(Player(2)));
    assert!(game.is_stuck(Player(2)));
    assert!(
        game.legal_actions(Player(2))
            .contains(&turn(0, p(6, 0), Some(Dir::East)))
    );
}

#[test]
fn a_player_who_can_still_break_out_is_not_skipped() {
    // Nothing to move and nowhere to wall, but the circle could break north.
    let game = seat_two_cannot_move()
        .with_wall(p(6, 0), Dir::East)
        .with_walls_left(Player(2), 0);
    let moved = {
        let mut g = game.clone();
        g.apply(Player(1), turn(0, p(2, 2), Some(Dir::North)))
            .unwrap();
        g
    };
    assert!(!moved.break_targets(Player(2), 0).is_empty());
    assert_eq!(moved.actor(), Some(Player(2)));
}

/// Plays many games of three and four with random legal moves: the player to act always
/// has something real to do, never only a bare pass.
#[test]
fn nobody_is_left_with_only_a_bare_pass() {
    use fenceline_core::rng::Rng;
    for players in 3..=4 {
        for seed in 0..300_u64 {
            let mut rng = Rng::new(seed);
            let mut game = Game::new(players).unwrap();
            let mut turns = 0;
            while game.phase() != Phase::Over {
                let actor = game.actor().unwrap();
                let legal = game.legal_actions(actor);
                if game.phase() == Phase::Playing {
                    let here = game.pieces(actor).to_vec();
                    let bare = legal.iter().all(|a| {
                        matches!(a, Action::Turn { piece, to, wall: None }
                            if here[usize::from(*piece)] == *to)
                    });
                    assert!(!bare, "seat {actor:?} has only a bare pass (seed {seed})");
                }
                game.apply(actor, legal[rng.below(legal.len())]).unwrap();
                turns += 1;
                assert!(turns < 2000);
            }
        }
    }
}
