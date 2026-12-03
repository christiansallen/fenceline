//! The host's authoritative session: who sits where, the game, and what each guest is told.
//! Transport-free: the caller feeds it messages and sends the deliveries it returns.

mod lobby;

use fenceline_core::ai;
use fenceline_core::game::{Action, Event, Game, Phase, Player, Rejection, SetupError};
use fenceline_core::rng::Rng;
use fenceline_core::rules::{MAX_PLAYERS, MIN_PLAYERS};
use serde::{Deserialize, Serialize};

use crate::code::RoomCode;
use crate::protocol::{Occupant, PlayerId, SeatInfo, Snapshot, Stage, ToGuest, ToHost, valid_name};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub to: PlayerId,
    pub message: ToGuest,
}

impl Delivery {
    fn to(to: PlayerId, message: ToGuest) -> Delivery {
        Delivery { to, message }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostError {
    InvalidName,
    UnsupportedCapacity {
        min: usize,
        max: usize,
    },
    TableFull,
    TableNotFull,
    NotInLobby,
    NotPlaying,
    NotOver,
    NoSuchSeat,
    SeatIsHuman,
    Setup(SetupError),
    Rejected(Rejection),
    /// The AI was due to act but found no legal action.
    NoAiAction,
    /// A saved session does not describe a consistent table.
    InvalidSave,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct Member {
    /// None for an AI seat.
    player: Option<PlayerId>,
    name: String,
    connected: bool,
    /// The AI plays this human's seat while they are away.
    autoplay: bool,
}

impl Member {
    fn human(player: PlayerId, name: String) -> Member {
        Member {
            player: Some(player),
            name,
            connected: true,
            autoplay: false,
        }
    }

    fn ai(name: String) -> Member {
        Member {
            player: None,
            name,
            connected: true,
            autoplay: false,
        }
    }

    fn is_ai_turn(&self) -> bool {
        self.player.is_none() || self.autoplay
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HostSession {
    code: RoomCode,
    capacity: usize,
    members: Vec<Member>,
    game: Option<Game>,
    seq: u64,
    last_events: Vec<Event>,
    ai_names_used: usize,
}

const HOST_SEAT: Player = Player(0);

impl HostSession {
    pub fn new(
        code: RoomCode,
        host: PlayerId,
        host_name: &str,
        capacity: usize,
    ) -> Result<HostSession, HostError> {
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&capacity) {
            return Err(HostError::UnsupportedCapacity {
                min: MIN_PLAYERS,
                max: MAX_PLAYERS,
            });
        }
        let name = valid_name(host_name).ok_or(HostError::InvalidName)?;
        Ok(HostSession {
            code,
            capacity,
            members: vec![Member::human(host, name)],
            game: None,
            seq: 0,
            last_events: Vec::new(),
            ai_names_used: 0,
        })
    }

    pub fn code(&self) -> RoomCode {
        self.code
    }

    pub fn host_id(&self) -> Option<PlayerId> {
        self.members.first().and_then(|m| m.player)
    }

    /// Prepares a session restored from storage: checks it is consistent and marks every
    /// guest disconnected until they rejoin.
    pub fn resume(&mut self) -> Result<(), HostError> {
        let consistent = self.host_id().is_some()
            && self.members.len() <= self.capacity
            && self
                .game
                .as_ref()
                .is_none_or(|g| g.players() == self.members.len());
        if !consistent {
            return Err(HostError::InvalidSave);
        }
        for member in self.members.iter_mut().skip(1) {
            member.connected = false;
        }
        self.seq += 1;
        Ok(())
    }

    /// Ends the table for good: every connected guest is told it closed.
    pub fn close(&mut self) -> Vec<Delivery> {
        self.members
            .iter_mut()
            .skip(1)
            .filter(|m| m.connected)
            .filter_map(|m| {
                m.connected = false;
                m.player
            })
            .map(|player| Delivery::to(player, ToGuest::Closed))
            .collect()
    }

    pub fn handle(&mut self, peer: PlayerId, message: ToHost) -> Vec<Delivery> {
        match message {
            ToHost::Join { name, proof } => self.join(peer, &name, proof),
            ToHost::Act(action) => match self.seat_of(peer) {
                Some(seat) if seat != HOST_SEAT => {
                    self.act(seat, action).unwrap_or_else(|rejection| {
                        vec![Delivery::to(peer, ToGuest::Rejected(rejection))]
                    })
                }
                _ => Vec::new(),
            },
            ToHost::Leave => self.leave(peer),
        }
    }

    pub fn disconnected(&mut self, peer: PlayerId) -> Vec<Delivery> {
        match self.member_mut(peer) {
            Some(member) if member.connected => {
                member.connected = false;
                self.broadcast()
            }
            _ => Vec::new(),
        }
    }

    pub fn host_act(&mut self, action: Action) -> Result<Vec<Delivery>, HostError> {
        self.act(HOST_SEAT, action).map_err(HostError::Rejected)
    }

    /// Lets the AI play a disconnected guest's seat, or hands it back.
    pub fn set_autoplay(&mut self, seat: Player, on: bool) -> Result<Vec<Delivery>, HostError> {
        let member = self
            .members
            .get_mut(seat.index())
            .ok_or(HostError::NoSuchSeat)?;
        if member.player.is_none() {
            return Err(HostError::NoSuchSeat);
        }
        if seat == HOST_SEAT || (on && member.connected) {
            return Err(HostError::SeatIsHuman);
        }
        member.autoplay = on;
        Ok(self.broadcast())
    }

    /// The seat the AI should move for next, if any.
    pub fn ai_actor(&self) -> Option<Player> {
        let seat = self.game.as_ref()?.actor()?;
        self.members
            .get(seat.index())
            .is_some_and(Member::is_ai_turn)
            .then_some(seat)
    }

    /// Plays one AI move; None when no AI seat is due to act.
    pub fn play_ai(&mut self, rng: &mut Rng) -> Option<Result<Vec<Delivery>, HostError>> {
        let seat = self.ai_actor()?;
        let action = ai::choose(self.game.as_ref()?, seat, rng);
        Some(match action {
            Some(action) => self.act(seat, action).map_err(HostError::Rejected),
            None => Err(HostError::NoAiAction),
        })
    }

    pub fn snapshot(&self, seat: Player) -> Snapshot {
        let stage = match &self.game {
            None => Stage::Lobby,
            Some(game) => Stage::Playing {
                game: Box::new(game.clone()),
                events: self.last_events.clone(),
            },
        };
        Snapshot {
            seq: self.seq,
            capacity: self.capacity,
            you: seat,
            roster: self.roster(),
            stage,
        }
    }

    pub fn host_snapshot(&self) -> Snapshot {
        self.snapshot(HOST_SEAT)
    }

    fn act(&mut self, seat: Player, action: Action) -> Result<Vec<Delivery>, Rejection> {
        let game = self.game.as_mut().ok_or(Rejection::WrongPhase)?;
        self.last_events = game.apply(seat, action)?;
        Ok(self.broadcast())
    }

    fn is_over(&self) -> bool {
        self.game.as_ref().is_some_and(|g| g.phase() == Phase::Over)
    }

    fn seat_of(&self, peer: PlayerId) -> Option<Player> {
        self.members
            .iter()
            .position(|m| m.player == Some(peer))
            .map(seat_at)
    }

    fn member_mut(&mut self, peer: PlayerId) -> Option<&mut Member> {
        self.members.iter_mut().find(|m| m.player == Some(peer))
    }

    fn roster(&self) -> Vec<SeatInfo> {
        self.members
            .iter()
            .enumerate()
            .map(|(i, m)| SeatInfo {
                seat: seat_at(i),
                name: m.name.clone(),
                occupant: match (i, m.player) {
                    (0, _) => Occupant::Host,
                    (_, Some(_)) => Occupant::Guest,
                    (_, None) => Occupant::Ai,
                },
                connected: m.connected,
                autoplay: m.autoplay,
            })
            .collect()
    }

    /// Numbers the new state and sends it to every connected guest.
    fn broadcast(&mut self) -> Vec<Delivery> {
        self.seq += 1;
        self.members
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, m)| m.connected)
            .filter_map(|(i, m)| Some((i, m.player?)))
            .map(|(i, player)| {
                let snapshot = self.snapshot(seat_at(i));
                Delivery::to(player, ToGuest::Snapshot(snapshot))
            })
            .collect()
    }
}

fn seat_at(index: usize) -> Player {
    Player(u8::try_from(index).unwrap_or(u8::MAX))
}
