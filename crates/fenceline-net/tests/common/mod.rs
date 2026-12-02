#![allow(dead_code)]

use std::collections::BTreeMap;

use fenceline_core::game::Player;
use fenceline_net::{Delivery, GuestState, HostSession, PlayerId, RoomCode, Snapshot, ToHost};

pub const HOST: PlayerId = PlayerId([1; 32]);

pub fn guest_id(n: u8) -> PlayerId {
    PlayerId([n + 10; 32])
}

pub fn code() -> RoomCode {
    RoomCode::parse("ABC234").expect("valid code")
}

/// A host session plus guest states, with deliveries applied in memory.
pub struct Room {
    pub host: HostSession,
    pub guests: BTreeMap<PlayerId, GuestState>,
}

impl Room {
    pub fn new(capacity: usize) -> Room {
        Room {
            host: HostSession::new(code(), HOST, "Hana Host", capacity).expect("session"),
            guests: BTreeMap::new(),
        }
    }

    pub fn deliver(&mut self, deliveries: Vec<Delivery>) {
        for delivery in deliveries {
            self.guests
                .entry(delivery.to)
                .or_default()
                .receive(delivery.message);
        }
    }

    pub fn send(&mut self, from: PlayerId, message: ToHost) {
        let out = self.host.handle(from, message);
        self.deliver(out);
    }

    pub fn join(&mut self, guest: PlayerId, name: &str) {
        self.guests.entry(guest).or_default().connected();
        let proof = code().join_proof(&HOST.0, &guest.0);
        self.send(
            guest,
            ToHost::Join {
                name: name.to_string(),
                proof,
            },
        );
    }

    pub fn snapshot(&self, guest: PlayerId) -> &Snapshot {
        self.guests[&guest]
            .snapshot()
            .expect("guest has a snapshot")
    }

    /// A full two-seat table that has started: host seat 0, guest 1 in seat 1.
    pub fn started_pair() -> Room {
        let mut room = Room::new(2);
        room.join(guest_id(1), "Gil Guest");
        let out = room.host.start().expect("start");
        room.deliver(out);
        room
    }
}

pub fn seat(n: u8) -> Player {
    Player(n)
}
