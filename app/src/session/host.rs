use std::time::Duration;

use async_channel::Receiver;
use fenceline_core::rng::Rng;
use fenceline_net::transport::{
    ALPN, Directory, HostEvent, HostNet, PkarrDirectory, claim_code, keep_published, player_id,
};
use fenceline_net::{Delivery, HostError, HostSession};
use nsh_core::prelude::*;

use super::{Command, Controller, Intent, Status, bind, guarded, until_leave};
use crate::identity;

/// Pause before an AI move, so people can follow what happened.
const AI_THINK: Duration = Duration::from_millis(600);
/// Claiming a code takes up to five relay round trips.
const SETUP_TIMEOUT: Duration = Duration::from_secs(30);

pub enum Start {
    New { name: String, seats: usize },
    Resume,
}

enum Step {
    Intent(Option<Intent>),
    Net(Option<HostEvent>),
    AiTick,
}

enum Exit {
    Pause,
    End,
}

pub async fn run(controller: Controller, intents: &Receiver<Intent>, start: Start) {
    if let Err(message) = serve(controller, intents, start).await {
        controller.fail(message);
        until_leave(intents).await;
    }
}

/// Creates the session (claiming a fresh code) or restores the saved one under its code.
async fn open(
    start: Start,
    net_id: iroh::EndpointId,
    directory: &PkarrDirectory,
) -> Result<HostSession, String> {
    match start {
        Start::New { name, seats } => {
            let mut rng = Rng::new(identity::random_u64().map_err(|e| e.to_string())?);
            let code = claim_code(directory, &mut rng, net_id)
                .await
                .map_err(|e| e.to_string())?;
            HostSession::new(code, player_id(net_id), &name, seats).map_err(host_error)
        }
        Start::Resume => {
            let saved = identity::saved_host().map_err(|e| {
                identity::forget_host();
                e.to_string()
            })?;
            let mut session = saved.ok_or("there is no saved table to resume")?;
            if session.host_id() != Some(player_id(net_id)) {
                identity::forget_host();
                return Err("the saved table was hosted from another device".into());
            }
            if let Err(e) = session.resume() {
                identity::forget_host();
                return Err(host_error(e));
            }
            directory
                .publish(session.code(), net_id)
                .await
                .map_err(|e| e.to_string())?;
            Ok(session)
        }
    }
}

async fn serve(
    controller: Controller,
    intents: &Receiver<Intent>,
    start: Start,
) -> Result<(), String> {
    let endpoint = bind(vec![ALPN.to_vec()]).await?;
    let id = endpoint.id();
    let directory = PkarrDirectory::new(&endpoint).map_err(|e| e.to_string())?;
    let opening = guarded(
        open(start, id, &directory),
        timer(SETUP_TIMEOUT),
        until_leave(intents),
        "Could not announce the table in time. Check your connection and try again.",
    );
    let Some(opened) = opening.await else {
        endpoint.close().await;
        return Ok(());
    };
    let mut session = opened?;
    let code = session.code();
    controller.code.set(Some(code));
    let net = HostNet::start(endpoint);
    let publisher = spawn(async move {
        let mut announced = None;
        keep_published(&directory, code, id, |failure| match failure {
            Some(e) => {
                let message = e.to_string();
                announced = Some(message.clone());
                controller.notice.set(Some(message));
            }
            None => {
                if controller.notice.get_untracked() == announced.take() {
                    controller.notice.set(None);
                }
            }
        })
        .await;
    });
    let mut rng = Rng::new(identity::random_u64().map_err(|e| e.to_string())?);
    publish(controller, &session);
    controller.status.set(Status::Online);

    let outcome = play(controller, intents, &mut session, &net, &mut rng).await;
    let closed = match outcome {
        Ok(Exit::End) => {
            identity::forget_host();
            send(&net, session.close())
        }
        Ok(Exit::Pause) => Ok(()),
        Err(message) => Err(message),
    };
    publisher.cancel();
    net.shutdown().await;
    closed
}

async fn play(
    controller: Controller,
    intents: &Receiver<Intent>,
    session: &mut HostSession,
    net: &HostNet,
    rng: &mut Rng,
) -> Result<Exit, String> {
    let (tick_sender, ticks) = async_channel::unbounded::<()>();
    let mut tick_pending = false;
    loop {
        if !tick_pending && session.ai_actor().is_some() {
            tick_pending = true;
            let sender = tick_sender.clone();
            set_timeout(AI_THINK, move || {
                let _ = sender.try_send(());
            });
        }
        let step = n0_future::future::race(
            async { Step::Intent(intents.recv().await.ok()) },
            n0_future::future::race(async { Step::Net(net.next_event().await) }, async {
                let _ = ticks.recv().await;
                Step::AiTick
            }),
        )
        .await;
        let deliveries = match step {
            Step::Intent(None | Some(Intent::Leave)) => return Ok(Exit::Pause),
            Step::Intent(Some(Intent::End)) => return Ok(Exit::End),
            Step::Intent(Some(Intent::Room(command))) => {
                apply(session, command).unwrap_or_else(|e| {
                    controller.notice.set(Some(host_error(e)));
                    Vec::new()
                })
            }
            Step::Intent(Some(_)) => continue,
            Step::Net(None) => return Err("networking stopped".into()),
            Step::Net(Some(HostEvent::Message { from, message })) => session.handle(from, message),
            Step::Net(Some(HostEvent::Disconnected(peer))) => session.disconnected(peer),
            Step::AiTick => {
                tick_pending = false;
                match session.play_ai(rng) {
                    None => Vec::new(),
                    Some(result) => result.map_err(host_error)?,
                }
            }
        };
        send(net, deliveries)?;
        publish(controller, session);
    }
}

fn apply(session: &mut HostSession, command: Command) -> Result<Vec<Delivery>, HostError> {
    match command {
        Command::AddAi => session.add_ai(),
        Command::Remove(seat) => session.remove(seat),
        Command::Start => session.start(),
        Command::Act(action) => session.host_act(action),
        Command::Rematch => session.rematch(),
        Command::Autoplay(seat, on) => session.set_autoplay(seat, on),
    }
}

fn send(net: &HostNet, deliveries: Vec<Delivery>) -> Result<(), String> {
    net.deliver(deliveries)
        .map_err(|e| format!("could not encode a message: {e:?}"))
}

/// Shows the host's own view and saves the table, so a reload resumes exactly here.
fn publish(controller: Controller, session: &HostSession) {
    let snapshot = session.host_snapshot();
    if controller.snapshot.get_untracked().as_ref() != Some(&snapshot) {
        controller.snapshot.set(Some(snapshot));
        if let Err(e) = identity::save_host(session) {
            controller.notice.set(Some(e.to_string()));
        }
    }
}

fn host_error(error: HostError) -> String {
    match error {
        HostError::InvalidName => "Enter a name of 1 to 20 characters.".into(),
        HostError::UnsupportedCapacity { min, max } => format!("Choose {min} to {max} players."),
        HostError::TableFull => "The table is full.".into(),
        HostError::TableNotFull => "Fill every seat before starting.".into(),
        HostError::NotInLobby => "The game has already started.".into(),
        HostError::NotPlaying => "The game has not started.".into(),
        HostError::NotOver => "The game is not over yet.".into(),
        HostError::NoSuchSeat => "That seat is not available.".into(),
        HostError::SeatIsHuman => {
            "Only a disconnected player's seat can be played by the AI.".into()
        }
        HostError::Setup(e) => format!("Could not set up the board: {e:?}"),
        HostError::Rejected(r) => crate::text::rejection(r),
        HostError::NoAiAction => "An AI player had no legal move; the game cannot continue.".into(),
        HostError::InvalidSave => "The saved table could not be restored.".into(),
    }
}
