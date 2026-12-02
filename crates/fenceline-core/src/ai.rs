//! The computer opponent: a one-move lookahead on territory.
//!
//! Each legal action is tried on a copy of the game and scored by squares the player has
//! sealed for themselves (weighted heavily) plus squares nearer to their pieces than to
//! anyone else's (a guess at territory still to be fought over).

use crate::board::{Dir, Pos, SIZE};
use crate::game::{Action, Game, Player};
use crate::rng::Rng;

/// How much one sealed square is worth against one merely nearer square.
const SEALED_WEIGHT: i64 = 10;
/// Bonus for a move that ends the game as a sole winner, penalty when it ends it otherwise.
const ENDING_WEIGHT: i64 = 1000;

/// The AI's action for `player`; None when it is not their turn.
pub fn choose(game: &Game, player: Player, rng: &mut Rng) -> Option<Action> {
    let actions = game.legal_actions(player);
    let mut best: Vec<Action> = Vec::new();
    let mut best_value = i64::MIN;
    for action in actions {
        let mut next = game.clone();
        if next.apply(player, action).is_err() {
            continue;
        }
        if matches!(action, Action::Break { .. }) && !worth_breaking(game, &next, player) {
            continue;
        }
        let value = evaluate(&next, player);
        if value > best_value {
            best_value = value;
            best.clear();
        }
        if value == best_value {
            best.push(action);
        }
    }
    if best.is_empty() {
        return None;
    }
    let pick = rng.below(best.len());
    Some(best.swap_remove(pick))
}

/// The breaker is used once a game, so the computer keeps it for a turn that seals squares
/// for itself, takes sealed squares from a rival, or ends the game.
fn worth_breaking(before: &Game, after: &Game, player: Player) -> bool {
    let (was, now) = (before.scores(), after.scores());
    let me = player.index();
    after.outcome().is_some()
        || now[me] > was[me]
        || (0..was.len()).any(|i| i != me && now[i] < was[i])
}

/// How good `game` looks for `player`, higher is better.
fn evaluate(game: &Game, player: Player) -> i64 {
    if let Some(outcome) = game.outcome() {
        return match outcome.winners.as_slice() {
            [winner] if *winner == player => ENDING_WEIGHT,
            winners if winners.contains(&player) => 0,
            _ => -ENDING_WEIGHT,
        };
    }
    let sealed = game.scores();
    let near = nearest_counts(game);
    let mine = |v: &[u32]| i64::from(v[player.index()]);
    let rival = |v: &[u32]| {
        v.iter()
            .enumerate()
            .filter(|&(i, _)| i != player.index())
            .map(|(_, &s)| i64::from(s))
            .max()
            .unwrap_or(0)
    };
    SEALED_WEIGHT * (mine(&sealed) - rival(&sealed)) + mine(&near) - rival(&near)
}

/// Squares each player reaches strictly first by walking through open edges from all of
/// their pieces at once.
fn nearest_counts(game: &Game) -> Vec<u32> {
    const UNSEEN: u8 = u8::MAX;
    const CONTESTED: u8 = u8::MAX - 1;
    let cells = usize::from(SIZE) * usize::from(SIZE);
    let mut owner = vec![UNSEEN; cells];
    let mut dist = vec![u32::MAX; cells];
    let mut queue: Vec<Pos> = Vec::new();
    for player in 0..game.players() {
        let id = u8::try_from(player).unwrap_or(CONTESTED);
        for &pos in game.pieces(Player(id)) {
            owner[pos.index()] = id;
            dist[pos.index()] = 0;
            queue.push(pos);
        }
    }
    let mut next = 0;
    while let Some(&pos) = queue.get(next) {
        next += 1;
        for dir in Dir::ALL {
            let Some(to) = pos.step(dir).filter(|_| game.walls().is_open(pos, dir)) else {
                continue;
            };
            let d = dist[pos.index()] + 1;
            let from_owner = owner[pos.index()];
            if dist[to.index()] == u32::MAX {
                dist[to.index()] = d;
                owner[to.index()] = from_owner;
                queue.push(to);
            } else if dist[to.index()] == d && owner[to.index()] != from_owner {
                owner[to.index()] = CONTESTED;
            }
        }
    }
    let mut counts = vec![0; game.players()];
    for id in owner {
        if let Some(count) = counts.get_mut(usize::from(id)) {
            *count += 1;
        }
    }
    counts
}
