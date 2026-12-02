use fenceline_core::ai;
use fenceline_core::board::{Dir, Pos, SIZE};
use fenceline_core::game::{Action, Game, Phase, Player};
use fenceline_core::rng::Rng;

fn p(row: u8, col: u8) -> Pos {
    Pos::new(row, col).expect("on the board")
}

#[test]
fn rng_is_deterministic_and_bounded() {
    let mut a = Rng::new(7);
    let mut b = Rng::new(7);
    for _ in 0..100 {
        assert_eq!(a.next_u64(), b.next_u64());
        assert!(a.below(5) < 5);
        b.below(5);
    }
    assert_ne!(Rng::new(1).next_u64(), Rng::new(2).next_u64());
}

#[test]
fn ai_always_returns_a_legal_action() {
    for seed in 0..50_u64 {
        let players = 2 + usize::try_from(seed % 3).unwrap();
        let mut game = Game::new(players).unwrap();
        let mut rng = Rng::new(seed);
        let mut moves = 0;
        while let Some(actor) = game.actor() {
            let action = ai::choose(&game, actor, &mut rng).expect("the actor can act");
            game.apply(actor, action.clone())
                .unwrap_or_else(|e| panic!("seed {seed}: {action:?} rejected: {e:?}"));
            moves += 1;
            assert!(moves < 500, "seed {seed}: game never ended");
        }
        assert_eq!(game.phase(), Phase::Over);
        assert!(game.outcome().is_some());
    }
}

#[test]
fn ai_does_not_act_out_of_turn() {
    let game = Game::new(2).unwrap();
    assert_eq!(ai::choose(&game, Player(1), &mut Rng::new(0)), None);
}

#[test]
fn ai_closes_a_winning_pocket() {
    let mut game = Game::new(2).unwrap();
    for (row, col) in [(0, 0), (6, 4), (5, 6), (1, 0)] {
        let actor = game.actor().unwrap();
        game.apply(actor, Action::Place(p(row, col))).unwrap();
    }
    for row in 0..SIZE - 1 {
        game = game.with_wall(p(row, 2), Dir::East);
    }
    let action = ai::choose(&game, Player(1), &mut Rng::new(3)).unwrap();
    game.apply(Player(1), action).unwrap();
    let outcome = game.outcome().expect("the AI sealed the pocket");
    assert_eq!(outcome.winners, vec![Player(1)]);
}
