//! The message channel between the editor and a play generation: the wire format that both sides
//! use, and the game side.
//!
//! The channel runs over the standard streams that the generation inherits from the editor: frames
//! to the game on its standard input, frames to the editor on its standard output, among whatever
//! the game prints. A frame is a magic number, the nonce of the session, the length of the body and
//! the body as JSON. Only a generation that the editor started with a nonce has the channel.
//!
//! A game answers requests with [`register`] and sends events with [`emit`].
use engine_project::{HostService, Runtime};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::hash::{BuildHasher, RandomState};
use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// The largest body of one message in bytes.
pub const MAX_BODY_BYTES: usize = 64 * 1024;
/// How many messages wait in each queue of the channel at most.
pub const MAX_QUEUED_MESSAGES: usize = 64;
/// The longest kind of a message in bytes.
pub const MAX_KIND_BYTES: usize = 64;
/// The event the game sends when its side of the channel is open.
pub const READY_KIND: &str = "engine.ready";
/// The request that the game answers with the body it got.
pub const PING_KIND: &str = "engine.ping";
/// The answer to a message that the game refused; its body names the reason.
pub const REFUSED_KIND: &str = "engine.refused";

/// The variable with which the editor opens the channel of a generation.
pub(crate) const NONCE_VARIABLE: &str = "ENGINE_PLAY_CHANNEL_NONCE";

/// Starts every frame. No byte of it repeats its first one, so a search cannot skip a start.
const MAGIC: [u8; 8] = *b"\x00\x1eFWPC1\x1f";
const NONCE_BYTES: usize = 16;
pub(crate) const HEADER_BYTES: usize = MAGIC.len() + NONCE_BYTES + 4;
/// How long the end of a run waits for queued frames to leave.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(1);

/// Why the channel did not take or deliver a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ChannelError {
    /// No game with a channel is running.
    #[error("the play channel is not open")]
    NotRunning,
    /// The queue holds [`MAX_QUEUED_MESSAGES`] messages because the other side does not read.
    #[error("the play channel queue is full")]
    Full,
    /// The editor host has issued every nonzero request number.
    #[error("the play host has exhausted its request numbers")]
    RequestIdsExhausted,
    /// Messages arrived while the queue was full and were discarded.
    #[error("{dropped} play channel messages were lost because they were not received in time")]
    Overflow {
        /// How many were discarded.
        dropped: u64,
    },
    /// The launcher could not keep up with the game's ordinary output.
    #[error("the launcher lost {dropped_bytes} output bytes and {dropped} play messages")]
    OutputOverflow {
        /// Bytes of ordinary output that could not be queued.
        dropped_bytes: u64,
        /// Messages that also overflowed since the previous report.
        dropped: u64,
    },
    /// The body is larger than [`MAX_BODY_BYTES`].
    #[error("the play channel message is too large")]
    TooLarge,
    /// The kind is empty, too long, or has other characters than ASCII letters, digits, `.`, `_`
    /// and `-`.
    #[error("invalid play channel message kind")]
    InvalidKind,
    /// A handler for the kind exists already, or the kind starts with `engine.`.
    #[error("the play channel message kind is taken")]
    Taken,
}

/// Why a received frame was not delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Oversized,
    Malformed,
    UnknownKind,
    WrongNonce,
}
impl Refusal {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Oversized => "oversized",
            Self::Malformed => "malformed",
            Self::UnknownKind => "unknown-kind",
            Self::WrongNonce => "wrong-nonce",
        }
    }
}

/// One message; `id` is 0 for an event and otherwise pairs a reply with its request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Message {
    pub(crate) kind: String,
    pub(crate) id: u64,
    pub(crate) body: Value,
}

/// The secret of one session, which every frame repeats.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Nonce([u8; NONCE_BYTES]);
impl Nonce {
    pub(crate) fn generate() -> Self {
        // Each `RandomState` has keys from the operating system's randomness.
        let mut bytes = [0; NONCE_BYTES];
        for half in bytes.chunks_mut(8) {
            half.copy_from_slice(
                &RandomState::new()
                    .hash_one(std::process::id())
                    .to_le_bytes(),
            );
        }
        Self(bytes)
    }
    pub(crate) fn to_hex(self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }
    pub(crate) fn parse(text: &str) -> Option<Self> {
        if text.len() != 2 * NONCE_BYTES || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let mut bytes = [0; NONCE_BYTES];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(text.get(2 * index..2 * index + 2)?, 16).ok()?;
        }
        Some(Self(bytes))
    }
}

pub(crate) fn check_kind(kind: &str) -> Result<(), ChannelError> {
    let valid = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-');
    if kind.is_empty() || kind.len() > MAX_KIND_BYTES || !kind.bytes().all(valid) {
        return Err(ChannelError::InvalidKind);
    }
    Ok(())
}

/// The bytes of one frame.
pub(crate) fn encode(nonce: Nonce, message: &Message) -> Result<Vec<u8>, ChannelError> {
    check_kind(&message.kind)?;
    // A JSON value always serializes.
    let body = serde_json::to_vec(message).map_err(|_| ChannelError::TooLarge)?;
    if body.len() > MAX_BODY_BYTES {
        return Err(ChannelError::TooLarge);
    }
    let length = u32::try_from(body.len()).map_err(|_| ChannelError::TooLarge)?;
    let mut frame = Vec::with_capacity(HEADER_BYTES + body.len());
    frame.extend_from_slice(&MAGIC);
    frame.extend_from_slice(&nonce.0);
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(&body);
    Ok(frame)
}

/// What a stream holds.
#[derive(Debug, PartialEq)]
pub(crate) enum Item {
    /// Bytes outside of frames, unchanged and in order.
    Text(Vec<u8>),
    Message(Message),
    Refused(Refusal),
}

/// Takes frames out of a stream. It keeps at most one frame.
pub(crate) struct Decoder {
    nonce: Nonce,
    buffer: Vec<u8>,
}
impl Decoder {
    pub(crate) fn new(nonce: Nonce) -> Self {
        Self {
            nonce,
            buffer: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) -> Vec<Item> {
        self.buffer.extend_from_slice(bytes);
        let mut items = Vec::new();
        loop {
            let found = self.buffer.windows(MAGIC.len()).position(|w| w == MAGIC);
            // Without a frame, keep only what can be the start of one.
            let text = found.unwrap_or_else(|| {
                let partial = (1..MAGIC.len())
                    .rev()
                    .find(|&n| self.buffer.ends_with(&MAGIC[..n]));
                self.buffer.len() - partial.unwrap_or(0)
            });
            if text > 0 {
                items.push(Item::Text(self.buffer.drain(..text).collect()));
            }
            if found.is_none() || !self.frame(&mut items) {
                return items;
            }
        }
    }

    /// Reads the frame at the start of the buffer; false when it is not complete yet.
    fn frame(&mut self, items: &mut Vec<Item>) -> bool {
        let Some(header) = self.buffer.first_chunk::<HEADER_BYTES>() else {
            return false;
        };
        if header[MAGIC.len()..MAGIC.len() + NONCE_BYTES] != self.nonce.0 {
            // Not a frame of this session: its bytes stay ordinary output.
            items.push(Item::Refused(Refusal::WrongNonce));
            items.push(Item::Text(self.buffer.drain(..MAGIC.len()).collect()));
            return true;
        }
        let mut length = [0; 4];
        length.copy_from_slice(&header[HEADER_BYTES - 4..]);
        let length = u32::from_le_bytes(length) as usize;
        if length > MAX_BODY_BYTES {
            self.buffer.drain(..HEADER_BYTES);
            items.push(Item::Refused(Refusal::Oversized));
            return true;
        }
        let Some(body) = self.buffer.get(HEADER_BYTES..HEADER_BYTES + length) else {
            return false;
        };
        items.push(match serde_json::from_slice::<Message>(body) {
            Ok(message) if check_kind(&message.kind).is_ok() => Item::Message(message),
            _ => Item::Refused(Refusal::Malformed),
        });
        self.buffer.drain(..HEADER_BYTES + length);
        true
    }

    /// Keep ambiguous and foreign bytes, but never forward an interrupted
    /// frame once the complete session nonce identifies it as ours.
    pub(crate) fn finish(&mut self) -> Vec<u8> {
        if self
            .buffer
            .strip_prefix(&MAGIC)
            .is_some_and(|rest| rest.starts_with(&self.nonce.0))
        {
            self.buffer.clear();
        }
        std::mem::take(&mut self.buffer)
    }
}

type Streams = (Box<dyn Read + Send>, Box<dyn Write + Send>);

/// The sending end of a bounded queue of frames.
#[derive(Clone)]
pub(crate) struct Sender {
    nonce: Nonce,
    queue: SyncSender<Vec<u8>>,
}
impl Sender {
    /// Queues a message without waiting.
    pub(crate) fn send(&self, message: &Message) -> Result<(), ChannelError> {
        self.enqueue(encode(self.nonce, message)?)
    }

    pub(crate) fn enqueue(&self, frame: Vec<u8>) -> Result<(), ChannelError> {
        self.queue.try_send(frame).map_err(|error| match error {
            TrySendError::Full(_) => ChannelError::Full,
            TrySendError::Disconnected(_) => ChannelError::NotRunning,
        })
    }
}

/// A thread that writes queued frames, so that a reader which stalls blocks nobody else.
pub(crate) struct Outbound {
    pub(crate) sender: Sender,
    writer: JoinHandle<()>,
}
impl Outbound {
    pub(crate) fn start(
        nonce: Nonce,
        mut output: impl Write + Send + 'static,
    ) -> std::io::Result<Self> {
        let (queue, frames) = sync_channel::<Vec<u8>>(MAX_QUEUED_MESSAGES);
        let writer = thread::Builder::new()
            .name("play-channel-writer".into())
            .spawn(move || {
                for frame in frames {
                    if output
                        .write_all(&frame)
                        .and_then(|()| output.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            sender: Sender { nonce, queue },
            writer,
        })
    }

    /// Closes the queue and waits a bounded time until its frames are written.
    fn close(self) {
        let Self { sender, writer } = self;
        drop(sender);
        wait_for(&writer, FLUSH_TIMEOUT);
    }
}

/// Waits until the thread ends, at most `timeout`.
pub(crate) fn wait_for(thread: &JoinHandle<()>, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while !thread.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Answers one kind of request with the body of the reply, or with why it refuses.
pub type Handler = Box<dyn FnMut(&mut Runtime, Value) -> Result<Value, String> + Send>;

/// The handlers of a game by kind.
#[derive(Default)]
struct Handlers(BTreeMap<String, Handler>);
impl Handlers {
    fn register(&mut self, kind: &str, handler: Handler) -> Result<(), ChannelError> {
        check_kind(kind)?;
        if kind.starts_with("engine.") || self.0.contains_key(kind) {
            return Err(ChannelError::Taken);
        }
        self.0.insert(kind.to_owned(), handler);
        Ok(())
    }
}

static REGISTERED: Mutex<Handlers> = Mutex::new(Handlers(BTreeMap::new()));
static EVENTS: Mutex<Option<Sender>> = Mutex::new(None);

fn replace_registered(handlers: Handlers) -> Handlers {
    let mut registered = REGISTERED.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::replace(&mut *registered, handlers)
}

/// Browser Play configures one game at a time in a dedicated process. It has
/// no editor service to take the handlers when a configuration attempt ends.
pub(crate) fn configure_without_channel(
    configure: impl FnOnce() -> engine_core::Result<()>,
) -> engine_core::Result<()> {
    let previous = replace_registered(Handlers::default());
    let result = configure();
    // Drop captured gameplay state outside the mutex, including on failure.
    drop(replace_registered(previous));
    result
}

/// Registers the handler of a kind of request. Call it from the game's `configure`; the handler
/// runs before a tick. Without a channel it is never called.
///
/// # Errors
///
/// Returns [`ChannelError::InvalidKind`], or [`ChannelError::Taken`] for a kind that has a handler
/// or starts with `engine.`.
pub fn register(kind: &str, handler: Handler) -> Result<(), ChannelError> {
    REGISTERED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .register(kind, handler)
}

/// Sends an event to the editor without waiting. The editor receives the kinds it listens to.
///
/// # Errors
///
/// Returns [`ChannelError::NotRunning`] without a channel, [`ChannelError::Full`] when the editor
/// does not read, and the refusal of the kind or body.
pub fn emit(kind: &str, body: Value) -> Result<(), ChannelError> {
    let events = EVENTS.lock().unwrap_or_else(PoisonError::into_inner);
    events
        .as_ref()
        .ok_or(ChannelError::NotRunning)?
        .send(&Message {
            kind: kind.to_owned(),
            id: 0,
            body,
        })
}

/// The channel of this process, when the editor opened one. `launched` says that a launcher
/// started the process; a plain run and a packaged game have neither that nor the nonce.
pub(crate) fn service(nonce: Option<OsString>, launched: bool) -> Option<Service> {
    let nonce = Nonce::parse(nonce?.to_str()?).filter(|_| launched)?;
    let handlers = replace_registered(Handlers::default());
    let streams: Streams = (engine_cpu::idle_stdin(), Box::new(std::io::stdout()));
    Some(Service {
        nonce,
        streams: Some(streams),
        open: None,
        handlers,
        publish: true,
    })
}

struct Open {
    received: Receiver<Item>,
    outbound: Outbound,
}

/// The game side as a host service. It opens before the first tick, after the graphics and audio
/// devices exist. It reads standard input through [`engine_cpu::idle_stdin`]: on Windows a pending
/// read would stall whatever else uses the inherited handle, such as a program the game starts.
pub(crate) struct Service {
    nonce: Nonce,
    streams: Option<Streams>,
    open: Option<Open>,
    handlers: Handlers,
    /// Whether [`emit`] sends through this service.
    publish: bool,
}
impl Service {
    fn start(&mut self) {
        let Some((input, output)) = self.streams.take() else {
            return;
        };
        match open(self.nonce, input, output) {
            Ok(open) => {
                let published = announce(&open.outbound.sender, |sender| {
                    if self.publish {
                        *EVENTS.lock().unwrap_or_else(PoisonError::into_inner) =
                            Some(sender.clone());
                    }
                });
                if let Err(error) = published {
                    eprintln!("play channel disabled: {error}");
                    return;
                }
                self.open = Some(open);
            }
            Err(error) => eprintln!("play channel disabled: {error}"),
        }
    }

    fn handle(&mut self, runtime: &mut Runtime, item: Item) {
        let Some(open) = &self.open else {
            return;
        };
        let sender = &open.outbound.sender;
        match item {
            Item::Message(Message { kind, id, body }) => {
                let answer = match self.handlers.0.get_mut(&kind) {
                    Some(handler) => handler(runtime, body).map_err(|reason| ("handler", reason)),
                    None if kind == PING_KIND => Ok(body),
                    None => Err((Refusal::UnknownKind.name(), kind.clone())),
                };
                match answer {
                    Ok(body) => reply(sender, &kind, id, body),
                    Err((reason, detail)) => refuse(sender, id, reason, &detail),
                }
            }
            Item::Refused(refusal) => refuse(sender, 0, refusal.name(), ""),
            // Nothing but frames belongs on this stream.
            Item::Text(_) => refuse(sender, 0, Refusal::Malformed.name(), ""),
        }
    }
}

fn announce(sender: &Sender, publish: impl FnOnce(&Sender)) -> Result<(), ChannelError> {
    // Once published, a concurrent emitter can fill the queue immediately.
    sender.send(&Message {
        kind: READY_KIND.into(),
        id: 0,
        body: Value::Null,
    })?;
    publish(sender);
    Ok(())
}

impl HostService for Service {
    fn name(&self) -> &str {
        "play-channel"
    }

    fn before_tick(&mut self, runtime: &mut Runtime, _tick: u64) {
        self.start();
        // At most one queue per tick, so that a busy editor cannot hold up the game.
        for _ in 0..MAX_QUEUED_MESSAGES {
            let Some(Ok(item)) = self.open.as_ref().map(|open| open.received.try_recv()) else {
                break;
            };
            self.handle(runtime, item);
        }
    }

    fn after_gpu_idle(&mut self) {
        if let Some(open) = self.open.take() {
            if self.publish {
                EVENTS.lock().unwrap_or_else(PoisonError::into_inner).take();
            }
            open.outbound.close();
        }
    }
}

/// Starts the threads of the two streams. The reader waits while its queue is full, so that the
/// pipe fills and the editor learns that the game does not keep up.
fn open(
    nonce: Nonce,
    mut input: impl Read + Send + 'static,
    output: impl Write + Send + 'static,
) -> std::io::Result<Open> {
    let outbound = Outbound::start(nonce, output)?;
    let (queue, received) = sync_channel(MAX_QUEUED_MESSAGES);
    thread::Builder::new()
        .name("play-channel-reader".into())
        .spawn(move || {
            let mut decoder = Decoder::new(nonce);
            let mut buffer = [0; 8192];
            while let Ok(count @ 1..) = input.read(&mut buffer) {
                for item in decoder.push(&buffer[..count]) {
                    if queue.send(item).is_err() {
                        return;
                    }
                }
            }
        })?;
    Ok(Open { received, outbound })
}

fn refuse(sender: &Sender, id: u64, reason: &str, detail: &str) {
    let detail: String = detail.chars().take(200).collect();
    reply(
        sender,
        REFUSED_KIND,
        id,
        json!({"reason": reason, "detail": detail}),
    );
}

fn reply(sender: &Sender, kind: &str, id: u64, body: Value) {
    let message = Message {
        kind: kind.to_owned(),
        id,
        body,
    };
    match sender.send(&message) {
        Ok(()) => {}
        Err(ChannelError::TooLarge) => refuse(sender, id, Refusal::Oversized.name(), kind),
        Err(error) => eprintln!("play channel message dropped: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_project::Project;
    use std::io::Cursor;
    use std::sync::mpsc;
    use std::sync::mpsc::{Sender as Pipe, channel};

    const NONCE: Nonce = Nonce([7; NONCE_BYTES]);

    /// A kind that a module of its own adds.
    mod score {
        use super::super::{ChannelError, Handlers};

        pub(super) const KIND: &str = "score.add";

        pub(super) fn register(handlers: &mut Handlers) -> Result<(), ChannelError> {
            handlers.register(
                KIND,
                Box::new(|_: &mut engine_project::Runtime, body: serde_json::Value| {
                    body.as_u64()
                        .map(|n| serde_json::Value::from(n + 1))
                        .ok_or_else(|| "number".to_owned())
                }),
            )
        }
    }

    struct Output(Pipe<Vec<u8>>);
    impl Write for Output {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let _ = self.0.send(bytes.to_vec());
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Takes nothing until the test drops the other end.
    struct Stalled(mpsc::Receiver<()>);
    impl Write for Stalled {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let _ = self.0.recv();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn message(kind: &str, id: u64, body: Value) -> Message {
        Message {
            kind: kind.into(),
            id,
            body,
        }
    }

    fn runtime(directory: &std::path::Path) -> Runtime {
        std::fs::write(
            directory.join("project.json"),
            r#"{"schema":1,"name":"channel","startup_scene":"main.scene.json","assets":[]}"#,
        )
        .unwrap();
        std::fs::write(
            directory.join("main.scene.json"),
            r#"{"schema":1,"scene_id":"scene:main","entities":[]}"#,
        )
        .unwrap();
        Runtime::new(Project::load(directory.join("project.json")).unwrap()).unwrap()
    }

    /// Ticks a service that reads `input` until it has sent `count` messages.
    fn exchange(input: Vec<u8>, handlers: Handlers, count: usize) -> Vec<Message> {
        let directory = tempfile::tempdir().unwrap();
        let mut runtime = runtime(directory.path());
        let (output, written) = channel();
        let mut service = Service {
            nonce: NONCE,
            streams: Some((Box::new(Cursor::new(input)), Box::new(Output(output)))),
            open: None,
            handlers,
            publish: false,
        };
        let mut decoder = Decoder::new(NONCE);
        let mut messages = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(20);
        while messages.len() < count {
            assert!(Instant::now() < deadline, "only {messages:?}");
            service.before_tick(&mut runtime, 0);
            runtime.tick(1.0 / 60.0, Default::default()).unwrap();
            if let Ok(bytes) = written.recv_timeout(Duration::from_millis(5)) {
                messages.extend(
                    decoder
                        .push(&bytes)
                        .into_iter()
                        .filter_map(|item| match item {
                            Item::Message(message) => Some(message),
                            _ => None,
                        }),
                );
            }
        }
        service.after_gpu_idle();
        messages
    }

    #[test]
    fn a_module_registers_its_own_message_kind() {
        let mut handlers = Handlers::default();
        score::register(&mut handlers).unwrap();
        assert_eq!(score::register(&mut handlers), Err(ChannelError::Taken));
        assert_eq!(
            handlers.register(PING_KIND, Box::new(|_: &mut Runtime, body: Value| Ok(body))),
            Err(ChannelError::Taken)
        );
        let input = encode(NONCE, &message(score::KIND, 3, 41.into())).unwrap();
        let answers = exchange(input, handlers, 2);
        assert_eq!(answers[0].kind, READY_KIND);
        assert_eq!(answers[1], message(score::KIND, 3, 42.into()));
    }

    #[test]
    fn the_game_refuses_bad_messages_and_keeps_running() {
        let good = |id| encode(NONCE, &message(PING_KIND, id, "still here".into())).unwrap();
        let mut oversized = good(1);
        oversized.truncate(HEADER_BYTES);
        oversized[HEADER_BYTES - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
        let mut malformed = good(2);
        malformed[HEADER_BYTES] = b'!';
        let unknown = encode(NONCE, &message("game.unknown", 3, Value::Null)).unwrap();
        let foreign = encode(Nonce([8; NONCE_BYTES]), &message(PING_KIND, 4, Value::Null)).unwrap();
        let input = [oversized, malformed, unknown, foreign, good(5)].concat();
        // Ready, the reply and six refusals: the foreign frame also leaves unframed bytes, which
        // are refused in two pieces.
        let answers = exchange(input, Handlers::default(), 8);
        let reasons: Vec<_> = answers
            .iter()
            .filter(|m| m.kind == REFUSED_KIND)
            .map(|m| m.body["reason"].as_str().unwrap().to_owned())
            .collect();
        for reason in ["oversized", "malformed", "unknown-kind", "wrong-nonce"] {
            assert!(reasons.iter().any(|r| r == reason), "{reason}: {reasons:?}");
        }
        let replies: Vec<_> = answers.iter().filter(|m| m.kind == PING_KIND).collect();
        assert_eq!(replies, [&message(PING_KIND, 5, "still here".into())]);
    }

    #[test]
    fn a_stalled_editor_leaves_the_game_queue_bounded_with_a_typed_full_error() {
        let (resume, stalled) = channel();
        let outbound = Outbound::start(NONCE, Stalled(stalled)).unwrap();
        let event = message("game.event", 0, Value::Null);
        let mut taken = 0;
        let error = loop {
            match outbound.sender.send(&event) {
                Ok(()) => taken += 1,
                Err(error) => break error,
            }
            assert!(taken <= MAX_QUEUED_MESSAGES + 1, "the queue has no cap");
        };
        assert_eq!(error, ChannelError::Full);
        drop(resume);
        outbound.close();
    }

    #[test]
    fn the_play_channel_is_off_for_plain_engine_run_and_packaged_games() {
        let nonce = || Some(OsString::from(NONCE.to_hex()));
        // A packaged game and a plain process have no nonce, and a nonce alone is not enough.
        assert!(service(None, false).is_none());
        assert!(service(None, true).is_none());
        assert!(service(nonce(), false).is_none());
        assert!(service(Some("start".into()), true).is_none());
        assert!(service(nonce(), true).is_some());
    }

    #[test]
    fn ready_is_first_even_when_a_published_sender_is_used_immediately() {
        let (output, written) = channel();
        let outbound = Outbound::start(NONCE, Output(output)).unwrap();
        let event = message("game.event", 0, 3.into());
        announce(&outbound.sender, |published| {
            published.send(&event).unwrap()
        })
        .unwrap();
        outbound.close();
        let first = written.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            first,
            encode(NONCE, &message(READY_KIND, 0, Value::Null)).unwrap()
        );
        assert_eq!(
            written.recv_timeout(Duration::from_secs(2)).unwrap(),
            encode(NONCE, &event).unwrap()
        );
    }

    #[test]
    fn an_interrupted_frame_with_the_session_nonce_never_reaches_stdout() {
        let event = message("game.event", 0, json!("private body"));
        let frame = encode(NONCE, &event).unwrap();
        for cut in MAGIC.len() + NONCE_BYTES..frame.len() {
            let mut decoder = Decoder::new(NONCE);
            assert!(decoder.push(&frame[..cut]).is_empty());
            assert!(decoder.finish().is_empty(), "leaked {cut} frame bytes");
        }
        let foreign = encode(Nonce([0x44; NONCE_BYTES]), &event).unwrap();
        for bytes in [&MAGIC[..3], &foreign[..HEADER_BYTES - 1]] {
            let mut decoder = Decoder::new(NONCE);
            assert!(decoder.push(bytes).is_empty());
            assert_eq!(decoder.finish(), bytes);
        }
    }

    #[test]
    fn the_play_channel_uses_only_the_inherited_standard_streams() {
        for source in [
            include_str!("play_channel.rs"),
            include_str!("../compiler/generation.rs"),
            include_str!("../play_host.rs"),
            include_str!("../play_host/channel.rs"),
            include_str!("../play_host/channel/output.rs"),
            include_str!("../play_host/channel/relay.rs"),
        ] {
            // Split so that this list does not find itself.
            for endpoint in [
                concat!("std::", "net"),
                concat!("Tcp", "Stream"),
                concat!("Tcp", "Listener"),
                concat!("Udp", "Socket"),
                concat!("Unix", "Stream"),
                concat!("Unix", "Listener"),
                concat!("Named", "Pipe"),
            ] {
                assert!(!source.contains(endpoint), "{endpoint}");
            }
        }
    }

    #[test]
    fn frames_leave_other_bytes_unchanged_however_the_stream_is_cut() {
        let event = message("game.event", 0, json!({"n": 1}));
        let text = b"before\x00\x1eFW not a frame\n";
        let stream = [&text[..], &encode(NONCE, &event).unwrap(), b"after\x00"].concat();
        for size in [1, 3, 9, 27, stream.len()] {
            let mut decoder = Decoder::new(NONCE);
            let mut bytes = Vec::new();
            let mut messages = Vec::new();
            for chunk in stream.chunks(size) {
                for item in decoder.push(chunk) {
                    match item {
                        Item::Text(text) => bytes.extend(text),
                        Item::Message(message) => messages.push(message),
                        Item::Refused(refusal) => panic!("{refusal:?}"),
                    }
                }
            }
            bytes.extend(decoder.finish());
            assert_eq!(
                bytes,
                [&text[..], b"after\x00"].concat(),
                "chunks of {size}"
            );
            assert_eq!(messages, std::slice::from_ref(&event));
        }
    }
}
