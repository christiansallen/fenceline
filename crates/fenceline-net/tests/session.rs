mod common;

use std::time::Duration;

use common::{HOST, Room, code, guest_id, seat};
use fenceline_core::board::{Dir, Pos};
use fenceline_core::game::{Action, Rejection};
use fenceline_core::rng::Rng;
use fenceline_net::{
    GuestState, HostSession, Link, Occupant, Refusal, Stage, ToGuest, ToHost, reconnect_delay,
};

fn p(row: u8, col: u8) -> Pos {
    Pos::new(row, col).unwrap()
}

#[test]
fn guest_joins_lobby_and_sees_roster() {
    let mut room = Room::new(3);
    room.join(guest_id(1), "  Gil Guest ");
    let snap = room.snapshot(guest_id(1));
    assert_eq!(snap.you, seat(1));
    assert_eq!(snap.stage, Stage::Lobby);
    assert_eq!(snap.roster.len(), 2);
    assert_eq!(snap.roster[0].occupant, Occupant::Host);
    assert_eq!(snap.roster[1].name, "Gil Guest");
}

#[test]
fn wrong_proof_refused() {
    let mut room = Room::new(2);
    room.send(
        guest_id(1),
        ToHost::Join {
            name: "Gil".into(),
            proof: [0; 32],
        },
    );
    assert_eq!(
        room.guests[&guest_id(1)].link(),
        Link::Refused(Refusal::WrongCode)
    );
}

#[test]
fn invalid_name_refused() {
    let mut room = Room::new(2);
    room.join(guest_id(1), "   ");
    assert_eq!(
        room.guests[&guest_id(1)].link(),
        Link::Refused(Refusal::InvalidName)
    );
}

#[test]
fn full_table_refused() {
    let mut room = Room::new(2);
    room.join(guest_id(1), "Gil");
    room.join(guest_id(2), "Ivy");
    assert_eq!(
        room.guests[&guest_id(2)].link(),
        Link::Refused(Refusal::TableFull)
    );
}

#[test]
fn start_needs_a_full_table() {
    let mut room = Room::new(3);
    room.join(guest_id(1), "Gil");
    assert!(room.host.start().is_err());
    let out = room.host.add_ai().unwrap();
    room.deliver(out);
    let out = room.host.start().unwrap();
    room.deliver(out);
    assert!(matches!(
        room.snapshot(guest_id(1)).stage,
        Stage::Playing { .. }
    ));
}

#[test]
fn join_mid_game_refused_but_rejoin_restores_seat() {
    let mut room = Room::started_pair();
    room.join(guest_id(2), "Ivy");
    assert_eq!(
        room.guests[&guest_id(2)].link(),
        Link::Refused(Refusal::GameInProgress)
    );
    let out = room.host.disconnected(guest_id(1));
    room.deliver(out);
    assert!(!room.host.host_snapshot().roster[1].connected);
    room.join(guest_id(1), "Gil");
    assert_eq!(room.snapshot(guest_id(1)).you, seat(1));
    assert!(room.host.host_snapshot().roster[1].connected);
}

#[test]
fn guest_cannot_act_out_of_turn() {
    let mut room = Room::started_pair();
    let before = room.host.host_snapshot();
    room.send(guest_id(1), ToHost::Act(Action::Place(p(3, 3))));
    assert_eq!(
        room.guests[&guest_id(1)].rejection(),
        Some(Rejection::NotYourTurn)
    );
    assert_eq!(room.host.host_snapshot().stage, before.stage);
}

#[test]
fn guest_cannot_act_for_host() {
    let mut room = Room::started_pair();
    room.send(HOST, ToHost::Act(Action::Place(p(3, 3))));
    assert_eq!(
        room.host.host_snapshot().stage,
        Room::started_pair().host.host_snapshot().stage
    );
}

#[test]
fn every_seat_gets_same_game_in_snapshot() {
    let mut room = Room::started_pair();
    let out = room.host.host_act(Action::Place(p(0, 0))).unwrap();
    room.deliver(out);
    room.send(guest_id(1), ToHost::Act(Action::Place(p(6, 6))));
    let host = room.host.host_snapshot();
    let guest = room.snapshot(guest_id(1));
    assert_eq!(host.stage, guest.stage);
    assert_eq!(host.seq, guest.seq);
    let Stage::Playing { game, .. } = &guest.stage else {
        panic!("playing")
    };
    assert_eq!(game.pieces(seat(1)), &[p(6, 6)]);
}

#[test]
fn stale_snapshot_ignored() {
    let mut room = Room::started_pair();
    let old = room.snapshot(guest_id(1)).clone();
    let out = room.host.host_act(Action::Place(p(0, 0))).unwrap();
    room.deliver(out);
    let newer = room.snapshot(guest_id(1)).clone();
    let guest = room.guests.get_mut(&guest_id(1)).unwrap();
    guest.receive(ToGuest::Snapshot(old.clone()));
    guest.receive(ToGuest::Snapshot(newer.clone()));
    assert_eq!(guest.snapshot(), Some(&newer));
    assert!(newer.seq > old.seq);
}

#[test]
fn host_resume_marks_guests_disconnected_keeps_code() {
    let room = Room::started_pair();
    let saved = serde_json::to_string(&room.host).unwrap();
    let mut restored: HostSession = serde_json::from_str(&saved).unwrap();
    let seq = restored.host_snapshot().seq;
    restored.resume().unwrap();
    assert_eq!(restored.code(), code());
    assert!(!restored.host_snapshot().roster[1].connected);
    assert!(restored.host_snapshot().seq > seq);
}

#[test]
fn autoplay_plays_disconnected_seat() {
    let mut room = Room::started_pair();
    let out = room.host.host_act(Action::Place(p(0, 0))).unwrap();
    room.deliver(out);
    assert!(
        room.host.set_autoplay(seat(1), true).is_err(),
        "still connected"
    );
    let out = room.host.disconnected(guest_id(1));
    room.deliver(out);
    assert_eq!(room.host.ai_actor(), None);
    room.host.set_autoplay(seat(1), true).unwrap();
    assert_eq!(room.host.ai_actor(), Some(seat(1)));
    room.host.play_ai(&mut Rng::new(1)).unwrap().unwrap();
    let Stage::Playing { game, .. } = room.host.host_snapshot().stage else {
        panic!("playing")
    };
    assert_eq!(game.pieces(seat(1)).len(), 1);
}

#[test]
fn ai_seat_plays_and_host_seat_never_does() {
    let mut room = Room::new(2);
    room.host.add_ai().unwrap();
    room.host.start().unwrap();
    assert_eq!(room.host.ai_actor(), None, "host places first");
    room.host.host_act(Action::Place(p(0, 0))).unwrap();
    assert_eq!(room.host.ai_actor(), Some(seat(1)));
    room.host.play_ai(&mut Rng::new(4)).unwrap().unwrap();
}

#[test]
fn rematch_starts_a_fresh_board_after_game_over() {
    let mut room = Room::new(2);
    room.host.add_ai().unwrap();
    room.host.start().unwrap();
    assert!(room.host.rematch().is_err(), "game not over");
    let mut rng = Rng::new(5);
    let mut guard = 0;
    while room.host.rematch().is_err() {
        if room.host.ai_actor().is_some() {
            room.host.play_ai(&mut rng).unwrap().unwrap();
        } else {
            let Stage::Playing { game, .. } = room.host.host_snapshot().stage else {
                panic!("playing")
            };
            let action = fenceline_core::ai::choose(&game, seat(0), &mut rng).unwrap();
            room.host.host_act(action).unwrap();
        }
        guard += 1;
        assert!(guard < 300);
    }
    let Stage::Playing { game, .. } = room.host.host_snapshot().stage else {
        panic!("playing")
    };
    assert!(game.pieces(seat(0)).is_empty());
}

#[test]
fn guest_leaving_lobby_frees_the_seat_and_removed_guest_is_told() {
    let mut room = Room::new(3);
    room.join(guest_id(1), "Gil");
    room.join(guest_id(2), "Ivy");
    room.send(guest_id(1), ToHost::Leave);
    assert_eq!(room.host.host_snapshot().roster.len(), 2);
    let out = room.host.remove(seat(1)).unwrap();
    room.deliver(out);
    assert_eq!(
        room.guests[&guest_id(2)].link(),
        Link::Refused(Refusal::Removed)
    );
}

#[test]
fn closing_tells_guests() {
    let mut room = Room::started_pair();
    let out = room.host.close();
    room.deliver(out);
    assert_eq!(room.guests[&guest_id(1)].link(), Link::Closed);
    assert!(!room.guests[&guest_id(1)].should_reconnect());
}

#[test]
fn lost_connection_pauses_and_backs_off() {
    let mut room = Room::started_pair();
    let guest: &mut GuestState = room.guests.get_mut(&guest_id(1)).unwrap();
    let first = guest.connection_lost(1.0).unwrap();
    let second = guest.connection_lost(1.0).unwrap();
    assert!(guest.is_paused());
    assert!(second > first);
    assert_eq!(guest.link(), Link::HostAway { attempt: 2 });
}

#[test]
fn reconnect_delay_bounds() {
    assert_eq!(reconnect_delay(0, 1.0), Duration::ZERO);
    assert_eq!(reconnect_delay(1, 1.0), Duration::from_secs(1));
    assert_eq!(reconnect_delay(1, 0.0), Duration::from_millis(750));
    assert_eq!(reconnect_delay(20, 1.0), Duration::from_secs(30));
}

#[test]
fn ai_cannot_take_wall_actions_for_guests() {
    // A guest's turn action goes through the same rules as everyone else's.
    let mut room = Room::started_pair();
    for (who, spot) in [(0, (0, 0)), (1, (6, 6)), (1, (6, 0)), (0, (0, 6))] {
        if who == 0 {
            room.host
                .host_act(Action::Place(p(spot.0, spot.1)))
                .unwrap();
        } else {
            room.send(guest_id(1), ToHost::Act(Action::Place(p(spot.0, spot.1))));
        }
    }
    room.send(
        guest_id(1),
        ToHost::Act(Action::Turn {
            piece: 0,
            to: p(5, 6),
            wall: Some(Dir::East),
        }),
    );
    assert_eq!(
        room.guests[&guest_id(1)].rejection(),
        Some(Rejection::WallTaken)
    );
}

#[test]
fn off_board_placement_rejected_and_nothing_changes() {
    let mut room = Room::started_pair();
    let out = room.host.host_act(Action::Place(p(0, 0))).unwrap();
    room.deliver(out);
    let before = room.host.host_snapshot();
    room.send(
        guest_id(1),
        ToHost::Act(Action::Place(Pos { row: 7, col: 0 })),
    );
    assert_eq!(
        room.guests[&guest_id(1)].rejection(),
        Some(Rejection::OffBoard)
    );
    assert_eq!(room.host.host_snapshot().stage, before.stage);
}

#[test]
fn first_snapshot_on_a_new_connection_wins_even_if_older() {
    // A host whose save fell behind resumes with a lower seq than guests last saw; the
    // guest must follow the host's real state, not keep a board nobody is playing.
    let mut room = Room::started_pair();
    let resumed = room.snapshot(guest_id(1)).clone();
    let out = room.host.host_act(Action::Place(p(0, 0))).unwrap();
    room.deliver(out);
    let ahead = room.snapshot(guest_id(1)).clone();
    assert!(ahead.seq > resumed.seq);
    let guest = room.guests.get_mut(&guest_id(1)).unwrap();
    guest.connection_lost(0.0);
    guest.connected();
    guest.receive(ToGuest::Snapshot(resumed.clone()));
    assert_eq!(guest.snapshot(), Some(&resumed));
    guest.receive(ToGuest::Snapshot(resumed.clone()));
    let mut older = resumed.clone();
    older.seq -= 1;
    guest.receive(ToGuest::Snapshot(older));
    assert_eq!(guest.snapshot(), Some(&resumed));
}
