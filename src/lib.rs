//! PAPIProxyBridge's backend half for Horizon: answers what the proxy asks with the placeholders of Text Placeholder
//! API. `README.md` tells what is ported and what is not.
mod answer;
mod arguments;
mod budget;
mod clock;
mod format;
mod mobs;
mod pattern;
mod placeholders;
mod protocol;
mod queue;
mod state;
mod template;

use answer::{Answer, unchanged};
use mod_api::*;
use placeholders::Placeholders;
use queue::Asked;
use state::State;
use std::sync::{Arc, Mutex, TryLockError};

const ID: &str = "papiproxybridge";
/// The channels asked on and answered on, and whether the answer is a component as JSON.
const CHANNELS: [(&str, &str, bool); 2] = [
    (
        "papiproxybridge:format-request",
        "papiproxybridge:format-response",
        false,
    ),
    (
        "papiproxybridge:component-request",
        "papiproxybridge:component-response",
        true,
    ),
];
/// The longest text, in bytes of JSON, that comes back as a component when there was no time for it at all.
const LONG: usize = 1024;
/// How many requests that waited too long are answered in one tick, be there time for them or not.
const OVERDUE_EACH_TICK: usize = 256;
/// The protocol id of `minecraft:server_data`, which carries the MOTD to every joining player.
const SERVER_DATA: i32 = 89;

#[derive(Clone, Default)]
struct Mod(Arc<Mutex<State>>);

impl Mod {
    /// Does `what` with the state, or nothing when it is in use already: to wait for it would never end, and the game
    /// stops a mod for good that does not come back.
    fn with_state<T>(&self, what: impl FnOnce(&mut State) -> T) -> Option<T> {
        match self.0.try_lock() {
            Ok(mut state) => Some(what(&mut state)),
            Err(TryLockError::Poisoned(state)) => Some(what(&mut state.into_inner())),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    /// Answers up to `most` of those waiting that are `next`, as far as there is time.
    fn answer_waiting(
        &self,
        host: &mut dyn ServerHost,
        most: usize,
        is_last: bool,
        next: impl Fn(&Asked) -> bool,
    ) {
        let waiting = |state: &mut State| {
            let State { queue, budget, .. } = state;
            queue.take(most, next, |sender| budget.used(sender))
        };
        for asked in self.with_state(waiting).unwrap_or_default() {
            self.answer(host, asked, is_last);
        }
    }

    /// Answers `asked` with what the game tells of its player now. It is put off when their level does not have its turn
    /// or this tick has no time left, but not when it is the `last` chance: then it gets what can be had.
    fn answer(&self, host: &mut dyn ServerHost, mut asked: Asked, is_last: bool) {
        let answered = self.with_state(|state| {
            let has_time = state.budget.begin(asked.sender.uuid());
            if !has_time && !is_last {
                state.queue.put(asked);
                return None;
            }
            let player = host.player(asked.request.format_for);
            if has_time {
                asked.level = player.and_then(|player| player.level(host));
                let is_in_place = asked.level.is_none_or(|level| level.in_place(host));
                let mut is_done = false;
                if is_in_place || is_last {
                    let answer = asked
                        .answer
                        .get_or_insert_with(|| Answer::new(&asked.request.text, asked.is_json));
                    state.budget.owe(answer.cost());
                    let mut placeholders = Placeholders {
                        host: &mut *host,
                        state: &mut *state,
                        player,
                        is_in_place,
                        is_last,
                    };
                    is_done =
                        answer.fill(|id, argument| placeholders.shown(id, argument, asked.is_json));
                }
                if !is_done && !is_last {
                    state.queue.put(asked);
                    return None;
                }
            }
            // What never had its turn goes back as it came, which takes hardly any time.
            let message = match &asked.answer {
                Some(answer) => answer.message(&asked.request),
                None => unchanged(&asked.request, asked.is_json, LONG),
            };
            let cost = asked.answer.as_ref().map_or(0, Answer::cost);
            state.budget.owe(cost + budget::bytes(message.len()));
            // To whom it is about, as the original does: the proxy hears it on any connection, and without a proxy
            // nobody is told of others.
            Some((player.unwrap_or(asked.sender), asked.response, message))
        });
        if let Some((to, response, message)) = answered.flatten() {
            let _ = to.send_payload(host, &PayloadId(response.into()), PayloadBytes(message));
        }
    }
}

/// Hears one channel.
struct Channel {
    bridge: Mod,
    response: &'static str,
    is_json: bool,
}

impl IPayloadHandler for Channel {
    /// Only takes the request in; the next turn of a level answers it. Here the game is there no longer than the player:
    /// were it asked anything after they left, be it amid this call, that would stop the mod for good.
    fn handle(
        &self,
        payload: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        // Whoever sends nonsense gets no answer.
        let (Some((request, text)), Ok(sender)) = (protocol::split(&payload.0), context.player())
        else {
            return Ok(());
        };
        let is_long = text.len() > LONG;
        let has_place = self
            .bridge
            .with_state(|state| state.queue.has_place(sender.uuid()));
        let answer = match has_place {
            // The question is its own unchanged answer. Only a component has to be made, if it is not long.
            Some(false) if !self.is_json => payload.0,
            Some(false) if is_long => unchanged(&request, true, LONG),
            has_place => {
                let Some(request) = protocol::decode(&payload.0) else {
                    return Ok(());
                };
                if has_place == Some(true) {
                    self.bridge.with_state(|state| {
                        state.queue.put(Asked {
                            request,
                            sender,
                            response: self.response,
                            is_json: self.is_json,
                            since: state.ticks,
                            level: None,
                            answer: None,
                        })
                    });
                    return Ok(());
                }
                unchanged(&request, self.is_json, LONG)
            }
        };
        let _ = context.reply(&PayloadId(self.response.into()), PayloadBytes(answer));
        Ok(())
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mut payloads = r.payload_handlers();
        // Raw channels are not negotiated: no player's game has to know them.
        let mut channels = payloads.registrar("1").optional();
        for (request, response, is_json) in CHANNELS {
            let channel = Channel {
                bridge: self.clone(),
                response,
                is_json,
            };
            channels.play_raw(PayloadId(request.into()), Some(Arc::new(channel)));
            channels.play_raw(PayloadId(response.into()), None);
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        match &event.phase {
            // The tick that just ended is in the ring: smooth it, as Java does.
            ServerTickPhase::ServerTickStart { .. } => {
                self.with_state(|state| state.clock.start_tick(host));
            }
            ServerTickPhase::ServerTickEnd { .. } => {
                // They get the time that those left who could be answered in their turn.
                let now = self.with_state(|state| state.ticks).unwrap_or(0);
                self.answer_waiting(host, OVERDUE_EACH_TICK, true, |asked| asked.is_overdue(now));
                self.answer_waiting(host, usize::MAX, false, |asked| asked.level.is_none());
                self.with_state(|state| state.tick());
            }
            _ => {}
        }
    }

    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let level = event.level;
        self.with_state(|state| state.mobs.turn(host, level, state.ticks));
        self.answer_waiting(host, usize::MAX, false, |asked| {
            asked.level.is_none_or(|of| of == level)
        });
    }

    fn server_list_ping(
        &self,
        _: &mut dyn ServerHost,
        event: &mut ServerListPingEvent<'_>,
    ) -> Flow {
        self.with_state(|state| state.motd = Some(event.motd.clone()));
        Flow::Continue
    }

    /// Every joining player is sent the MOTD, so it is heard without waiting for a list ping, which
    /// a proxy that answers pings itself never sends here.
    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        let _ = host.watch_outgoing_packets(&[SERVER_DATA], true);
    }

    /// The MOTD as the game sends it to a joining player: a component, then the icon, which is left.
    fn server_packet(&self, host: &mut dyn ServerHost, event: &mut ServerPacketEvent<'_>) -> Flow {
        if event.packet.id.path() == "server_data" {
            if let Ok((tag, _)) = Tag::from_network_bytes(event.body, None)
                && let Ok(Some(motd)) = host.text_from_nbt(&tag)
            {
                self.with_state(|state| state.motd = Some(motd));
            }
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Request;
    use mod_api::prelude::PlayersHost;
    use mod_api::testing::FakeHost;

    /// The connection of a player who may leave at any time, so nobody may ask the game here.
    struct Connection(PlayerRef, Vec<Vec<u8>>);

    impl IPayloadContext for Connection {
        fn player(&self) -> Result<PlayerRef, PayloadContextError> {
            Ok(self.0)
        }
        fn reply(
            &mut self,
            _: &PayloadId,
            bytes: PayloadBytes,
        ) -> Result<PayloadAccepted, PayloadSendError> {
            self.1.push(bytes.0);
            Ok(PayloadAccepted::Queued)
        }
        fn server_host(&mut self) -> Result<&mut dyn ServerHost, PayloadContextError> {
            unreachable!()
        }
        fn client_host(&mut self) -> Result<&mut dyn ClientHost, PayloadContextError> {
            unreachable!()
        }
        fn flow(&self) -> PayloadDirection {
            unreachable!()
        }
        fn protocol(&self) -> PayloadProtocol {
            unreachable!()
        }
        fn connection_type(&self) -> ConnectionType {
            unreachable!()
        }
        fn check_payload_token(&self, _: &PayloadToken) -> Result<(), PayloadSendError> {
            unreachable!()
        }
        fn disconnect(&mut self, _: Text) {
            unreachable!()
        }
        fn enqueue_work(
            &mut self,
            _: Arc<dyn PayloadWork>,
        ) -> Result<PayloadWorkStatus, PayloadContextError> {
            unreachable!()
        }
    }

    #[test]
    fn a_request_is_taken_in_without_asking_the_game() {
        let mut host = FakeHost::new();
        host.join(7, 1);
        let mut connection = Connection(host.player(7).unwrap(), Vec::new());
        let bridge = Mod::default();
        let channel = Channel {
            bridge: bridge.clone(),
            response: CHANNELS[0].1,
            is_json: false,
        };
        let request = Request {
            requester: 7,
            id: 1,
            format_for: 7,
            text: "%player:name%".into(),
        };
        let request = protocol::encode(&request, &request.text).unwrap();
        let mut hear = |bytes: &[u8]| {
            let heard = channel.handle(PayloadBytes(bytes.to_vec()), &mut connection);
            heard.unwrap();
            connection.1.len()
        };
        assert_eq!(hear(b"nonsense"), 0);
        let taken_in = (0..100).filter(|_| hear(&request) == 0).count();
        let waiting = bridge.with_state(|state| state.queue.take(99, |_| true, |_| 0));
        assert_eq!((taken_in, waiting.unwrap().len()), (64, 64));
        assert_eq!(connection.1.len(), 100 - 64, "the others come back at once");
        assert!(connection.1.iter().all(|answer| *answer == request));
    }
}
