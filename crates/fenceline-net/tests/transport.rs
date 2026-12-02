use std::sync::{Arc, Mutex};
use std::time::Duration;

use fenceline_core::board::Pos;
use fenceline_core::game::{Action, Player};
use fenceline_net::transport::{
    ALPN, Directory, GuestLink, HostEvent, HostNet, NetError, join, player_id, rejoin,
};
use fenceline_net::{GuestState, HostSession, Link, Refusal, RoomCode, Stage, ToGuest, ToHost};
use iroh::address_lookup::MemoryLookup;
use iroh::endpoint::presets;
use iroh::{Endpoint, EndpointId, RelayMode};

const WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Default)]
struct MemoryDirectory {
    rooms: Arc<Mutex<Vec<(RoomCode, EndpointId)>>>,
}

impl Directory for MemoryDirectory {
    async fn publish(&self, code: RoomCode, host: EndpointId) -> Result<(), NetError> {
        self.rooms.lock().unwrap().push((code, host));
        Ok(())
    }

    async fn resolve(&self, code: RoomCode) -> Result<EndpointId, NetError> {
        let rooms = self.rooms.lock().unwrap();
        rooms
            .iter()
            .rev()
            .find(|(c, _)| *c == code)
            .map(|(_, host)| *host)
            .ok_or_else(|| NetError::Lookup("no such room".into()))
    }
}

async fn endpoint(lookup: &MemoryLookup) -> Endpoint {
    Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Disabled)
        .transport_config(fenceline_net::transport::quic_config())
        .address_lookup(lookup.clone())
        .bind()
        .await
        .expect("bind")
}

struct Host {
    net: HostNet,
    session: HostSession,
}

impl Host {
    /// Handles the next network event and sends the session's replies.
    async fn pump(&mut self) -> HostEvent {
        let event = tokio::time::timeout(WAIT, self.net.next_event())
            .await
            .expect("host event in time")
            .expect("host running");
        let out = match event.clone() {
            HostEvent::Message { from, message } => self.session.handle(from, message),
            HostEvent::Disconnected(peer) => self.session.disconnected(peer),
        };
        self.net.deliver(out).expect("encode");
        event
    }
}

async fn next(link: &mut GuestLink, state: &mut GuestState) -> ToGuest {
    let message = tokio::time::timeout(WAIT, link.receiver.recv())
        .await
        .expect("guest message in time")
        .expect("guest message");
    state.receive(message.clone());
    message
}

async fn setup() -> (Host, MemoryDirectory, MemoryLookup, RoomCode) {
    let lookup = MemoryLookup::new();
    let host_endpoint = endpoint(&lookup).await;
    lookup.add_endpoint_info(host_endpoint.addr());
    let directory = MemoryDirectory::default();
    let code = RoomCode::parse("ABC234").unwrap();
    directory.publish(code, host_endpoint.id()).await.unwrap();
    let session =
        HostSession::new(code, player_id(host_endpoint.id()), "Hana", 2).expect("session");
    let host = Host {
        net: HostNet::start(host_endpoint),
        session,
    };
    (host, directory, lookup, code)
}

#[tokio::test(flavor = "multi_thread")]
async fn guest_joins_plays_and_rejoins_after_a_drop() {
    let (mut host, directory, lookup, code) = setup().await;
    let guest_endpoint = endpoint(&lookup).await;
    let mut state = GuestState::default();

    let mut link = join(&guest_endpoint, &directory, code, "Gil")
        .await
        .expect("join");
    host.pump().await;
    next(&mut link, &mut state).await;
    assert_eq!(state.snapshot().map(|s| s.you), Some(Player(1)));

    let out = host.session.start().unwrap();
    host.net.deliver(out).unwrap();
    next(&mut link, &mut state).await;
    let out = host
        .session
        .host_act(Action::Place(Pos::new(0, 0).unwrap()))
        .unwrap();
    host.net.deliver(out).unwrap();
    next(&mut link, &mut state).await;

    link.sender
        .send(&ToHost::Act(Action::Place(Pos::new(6, 6).unwrap())))
        .await
        .unwrap();
    host.pump().await;
    next(&mut link, &mut state).await;
    let Some(Stage::Playing { game, .. }) = state.snapshot().map(|s| &s.stage) else {
        panic!("game should have started");
    };
    assert_eq!(game.pieces(Player(1)), &[Pos::new(6, 6).unwrap()]);

    link.sender.close();
    assert!(matches!(host.pump().await, HostEvent::Disconnected(_)));
    assert!(!host.session.host_snapshot().roster[1].connected);

    let mut link = rejoin(&guest_endpoint, link.host, code, "Gil")
        .await
        .expect("rejoin");
    host.pump().await;
    next(&mut link, &mut state).await;
    let snapshot = state.snapshot().expect("snapshot");
    assert!(snapshot.roster[1].connected);
    assert!(matches!(snapshot.stage, Stage::Playing { .. }));
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_code_gets_refused_and_closed() {
    let (mut host, directory, lookup, code) = setup().await;
    let guest_endpoint = endpoint(&lookup).await;
    let host_id = directory.resolve(code).await.unwrap();
    let wrong = RoomCode::parse("ZZZ999").unwrap();
    let mut state = GuestState::default();

    let mut link = rejoin(&guest_endpoint, host_id, wrong, "Mal")
        .await
        .expect("connect");
    host.pump().await;
    assert_eq!(
        next(&mut link, &mut state).await,
        ToGuest::Refused(Refusal::WrongCode)
    );
    assert_eq!(state.link(), Link::Refused(Refusal::WrongCode));
    let after = tokio::time::timeout(WAIT, link.receiver.recv())
        .await
        .expect("ends in time");
    assert!(after.is_err());
    assert_eq!(host.session.host_snapshot().roster.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn acting_before_joining_is_dropped() {
    let (host, directory, lookup, code) = setup().await;
    let guest_endpoint = endpoint(&lookup).await;
    let host_id = directory.resolve(code).await.unwrap();
    let connection = guest_endpoint
        .connect(host_id, ALPN)
        .await
        .expect("connect");
    let (mut send, mut recv) = connection.open_bi().await.expect("stream");
    let frame =
        fenceline_net::encode(&ToHost::Act(Action::Place(Pos::new(1, 1).unwrap()))).unwrap();
    send.write_all(&u32::try_from(frame.len()).unwrap().to_be_bytes())
        .await
        .unwrap();
    send.write_all(&frame).await.unwrap();

    let mut byte = [0u8; 1];
    let ended = tokio::time::timeout(WAIT, recv.read_exact(&mut byte))
        .await
        .expect("closed in time");
    assert!(ended.is_err());
    assert_eq!(host.session.host_snapshot().roster.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_code_fails_lookup() {
    let (_host, directory, lookup, _code) = setup().await;
    let guest_endpoint = endpoint(&lookup).await;
    let missing = RoomCode::parse("QQQ777").unwrap();
    let result = join(&guest_endpoint, &directory, missing, "Gil").await;
    assert!(matches!(result, Err(NetError::Lookup(_))));
}
