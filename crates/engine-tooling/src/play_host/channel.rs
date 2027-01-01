//! The editor side of the play channel of one generation: it forwards the game's output, takes the
//! frames out of it and queues requests to the game.
use crate::runtime_entry::play_channel::{
    ChannelError, Decoder, Item, MAX_QUEUED_MESSAGES, Message, Nonce, Outbound, PING_KIND,
    READY_KIND, REFUSED_KIND, Refusal, check_kind, encode, wait_for,
};
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

mod output;
mod relay;
pub(crate) use relay::OutputRelay;

/// How many kinds the editor can accept from a game.
const MAX_ACCEPTED_KINDS: usize = 256;
/// How long the end of a generation waits for the rest of its output.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(1);

/// A bounded set of event subscriptions or of expected reply kinds.
#[derive(Clone)]
pub(crate) struct Accepted(Arc<Mutex<BTreeSet<String>>>);
impl Default for Accepted {
    fn default() -> Self {
        let built_in = [PING_KIND, READY_KIND, REFUSED_KIND].map(str::to_owned);
        Self(Arc::new(Mutex::new(built_in.into())))
    }
}
impl Accepted {
    pub(crate) fn insert(&self, kind: &str) -> Result<(), ChannelError> {
        check_kind(kind)?;
        self.insert_after(kind, || Ok(()))
    }
    /// Hold the table only for a nonblocking enqueue and registration, so
    /// even an immediate reply cannot race a successful send.
    fn insert_after(
        &self,
        kind: &str,
        enqueue: impl FnOnce() -> Result<(), ChannelError>,
    ) -> Result<(), ChannelError> {
        let mut kinds = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if kinds.len() >= MAX_ACCEPTED_KINDS && !kinds.contains(kind) {
            return Err(ChannelError::Full);
        }
        enqueue()?;
        kinds.insert(kind.to_owned());
        Ok(())
    }
    fn contains(&self, kind: &str) -> bool {
        let kinds = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kinds.contains(kind)
    }
}

/// What the game did that the editor did not take.
#[derive(Default)]
struct Losses {
    /// Messages that arrived while the queue was full, since the last report.
    dropped: AtomicU64,
    /// Ordinary output discarded while the launcher was unable to drain it.
    dropped_bytes: AtomicU64,
    /// Refused frames by [`Refusal`].
    refused: [AtomicU64; 4],
}

pub(crate) struct EditorLink {
    nonce: Nonce,
    /// A successful request accepts replies only in this generation. Events
    /// still require an explicit subscription on the host.
    replies: Accepted,
    received: Receiver<Message>,
    losses: Arc<Losses>,
    outbound: Option<Outbound>,
    /// Told once the game said that its side of the channel is open.
    ready: Option<Receiver<()>>,
    reader: JoinHandle<()>,
    deliver_next: bool,
}
impl EditorLink {
    /// Forwards `output` of the game to `sink` from now on, without the frames.
    pub(crate) fn new(
        nonce: Nonce,
        accepted: Accepted,
        output: impl Read + Send + 'static,
        sink: OutputRelay,
    ) -> std::io::Result<Self> {
        let (queue, received) = sync_channel(MAX_QUEUED_MESSAGES);
        let losses = Arc::new(Losses::default());
        let (ready, game_ready) = sync_channel(1);
        let replies = Accepted::default();
        let forward = Forward {
            ready,
            events: accepted,
            replies: replies.clone(),
            queue,
            losses: losses.clone(),
        };
        let reader = thread::Builder::new()
            .name("play-output".into())
            .spawn(move || forward.run(Decoder::new(nonce), output, sink))?;
        Ok(Self {
            nonce,
            replies,
            received,
            losses,
            outbound: None,
            ready: Some(game_ready),
            reader,
            deliver_next: false,
        })
    }

    /// Opens the direction to the game on its standard input. Queued frames leave once the game
    /// is ready: earlier ones could end up in the buffer with which the game reads its start line.
    pub(crate) fn attach_input(
        &mut self,
        input: impl Write + Send + 'static,
    ) -> std::io::Result<()> {
        let input = AfterReady {
            ready: self.ready.take(),
            input,
        };
        self.outbound = Some(Outbound::start(self.nonce, input)?);
        Ok(())
    }

    pub(crate) fn send(&self, id: u64, kind: &str, body: Value) -> Result<(), ChannelError> {
        let outbound = self.outbound.as_ref().ok_or(ChannelError::NotRunning)?;
        let frame = encode(
            self.nonce,
            &Message {
                kind: kind.to_owned(),
                id,
                body,
            },
        )?;
        self.replies
            .insert_after(kind, || outbound.sender.enqueue(frame))
    }

    pub(crate) fn receive(&mut self) -> Result<Option<Message>, ChannelError> {
        // Continuing losses must not prevent a caller freeing a queue slot.
        if std::mem::take(&mut self.deliver_next)
            && let Ok(message) = self.received.try_recv()
        {
            return Ok(Some(message));
        }
        let dropped = self.losses.dropped.swap(0, Ordering::Relaxed);
        let dropped_bytes = self.losses.dropped_bytes.swap(0, Ordering::Relaxed);
        if dropped_bytes > 0 {
            self.deliver_next = true;
            return Err(ChannelError::OutputOverflow {
                dropped_bytes,
                dropped,
            });
        }
        if dropped > 0 {
            self.deliver_next = true;
            return Err(ChannelError::Overflow { dropped });
        }
        Ok(self.received.try_recv().ok())
    }

    /// Closes the direction to an ended game. What the game sent can still be received.
    pub(crate) fn close_input(&mut self) {
        self.outbound = None;
    }

    /// Waits a bounded time until the output of an ended game is forwarded.
    pub(crate) fn drain(&self) {
        wait_for(&self.reader, DRAIN_TIMEOUT);
    }
}

/// The game's standard input, which gets its first byte after the game is ready.
struct AfterReady<W> {
    ready: Option<Receiver<()>>,
    input: W,
}
impl<W: Write> Write for AfterReady<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if let Some(ready) = self.ready.take() {
            // An error says that the game's output ended: writing then fails by itself.
            let _ = ready.recv();
        }
        self.input.write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.input.flush()
    }
}

struct Forward {
    ready: SyncSender<()>,
    events: Accepted,
    replies: Accepted,
    queue: SyncSender<Message>,
    losses: Arc<Losses>,
}
impl Forward {
    fn accepts(&self, message: &Message) -> bool {
        if message.id == 0 {
            self.events.contains(&message.kind)
        } else {
            self.replies.contains(&message.kind)
        }
    }
    /// Reads until the game's output ends, also when nobody receives the messages.
    fn run(&self, mut decoder: Decoder, mut output: impl Read, sink: OutputRelay) {
        let mut buffer = [0; relay::CHUNK_BYTES];
        loop {
            let count = match output.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            for item in decoder.push(&buffer[..count]) {
                match item {
                    Item::Text(text) => self.forward(&sink, &text),
                    Item::Message(message) if self.accepts(&message) => {
                        if message.kind == READY_KIND && message.id == 0 {
                            let _ = self.ready.try_send(());
                        }
                        if self.queue.try_send(message).is_err() {
                            self.losses.dropped.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Item::Message(_) => self.refuse(Refusal::UnknownKind),
                    Item::Refused(refusal) => self.refuse(refusal),
                }
            }
        }
        self.forward(&sink, &decoder.finish());
        sink.finish();
    }

    fn forward(&self, sink: &OutputRelay, text: &[u8]) {
        let dropped = sink.forward(text);
        if dropped > 0 {
            self.losses
                .dropped_bytes
                .fetch_add(dropped, Ordering::Relaxed);
        }
    }

    /// Counts a refused frame and logs the first of each reason, never its content.
    fn refuse(&self, refusal: Refusal) {
        if self.losses.refused[refusal as usize].fetch_add(1, Ordering::Relaxed) == 0 {
            tracing::warn!(reason = refusal.name(), "play channel frame refused");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::output::GameOutput;
    use super::*;
    use crate::runtime_entry::play_channel::{HEADER_BYTES, MAX_BODY_BYTES};
    use std::io::Cursor;
    use std::sync::mpsc;
    use std::time::Instant;

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);
    impl Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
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

    fn event(nonce: Nonce, kind: &str, number: u64) -> Vec<u8> {
        let message = Message {
            kind: kind.into(),
            id: 0,
            body: number.into(),
        };
        encode(nonce, &message).unwrap()
    }

    /// A link that has read all of `output`.
    fn read_all(nonce: Nonce, accepted: Accepted, output: Vec<u8>) -> (EditorLink, Vec<u8>) {
        let sink = Sink::default();
        let link = EditorLink::new(
            nonce,
            accepted,
            Cursor::new(output),
            OutputRelay::isolated(sink.clone()),
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while !link.reader.is_finished() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let forwarded = sink.0.lock().unwrap().clone();
        (link, forwarded)
    }

    #[test]
    fn the_editor_refuses_bad_frames_and_keeps_the_session() {
        let nonce = Nonce::generate();
        let good = event(nonce, "game.event", 1);
        let mut oversized = good[..HEADER_BYTES].to_vec();
        let length = u32::try_from(MAX_BODY_BYTES + 1).unwrap();
        oversized[HEADER_BYTES - 4..].copy_from_slice(&length.to_le_bytes());
        let mut malformed = good.clone();
        malformed[HEADER_BYTES] = b'!';
        let unknown = event(nonce, "game.unheard", 2);
        let foreign = event(Nonce::generate(), "game.event", 3);
        let accepted = Accepted::default();
        accepted.insert("game.event").unwrap();
        let output = [
            b"one\n".to_vec(),
            oversized,
            malformed,
            unknown,
            b"two\n".to_vec(),
            foreign.clone(),
            good,
        ]
        .concat();
        let (mut link, forwarded) = read_all(nonce, accepted, output);
        assert_eq!(link.receive().unwrap().unwrap().body, 1);
        assert_eq!(link.receive().unwrap(), None);
        for refused in &link.losses.refused {
            assert_eq!(refused.load(Ordering::Relaxed), 1);
        }
        // What is no frame of this session is output of the game.
        assert_eq!(forwarded, [&b"one\ntwo\n"[..], &foreign].concat());
        link.attach_input(Sink::default()).unwrap();
        assert_eq!(link.send(1, "game.event", Value::Null), Ok(()));
    }

    #[test]
    fn game_output_reaches_the_launcher_unchanged_among_messages() {
        let nonce = Nonce::generate();
        let accepted = Accepted::default();
        accepted.insert("game.event").unwrap();
        let mut output = Vec::new();
        let mut printed = Vec::new();
        for number in 0..40 {
            let line = format!("line {number} \u{e9}\r\n");
            printed.extend_from_slice(line.as_bytes());
            output.extend_from_slice(line.as_bytes());
            output.extend(event(nonce, "game.event", number));
        }
        output.extend_from_slice(b"no newline");
        printed.extend_from_slice(b"no newline");
        let (mut link, forwarded) = read_all(nonce, accepted, output);
        assert_eq!(forwarded, printed);
        for number in 0..40 {
            assert_eq!(link.receive().unwrap().unwrap().body, number);
        }
    }

    /// Like the Windows UTF-16 console writer, accept the valid prefix and
    /// report invalid data only when the next write starts on the bad byte.
    struct Console(Sink);
    impl Write for Console {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            match std::str::from_utf8(bytes) {
                Ok(_) => self.0.write(bytes),
                Err(e) if e.valid_up_to() > 0 => self.0.write(&bytes[..e.valid_up_to()]),
                Err(e) => Err(std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.0.flush()
        }
    }

    #[test]
    fn a_console_rejecting_a_code_page_byte_still_prints_the_rest_of_the_chunk_once() {
        let nonce = Nonce::generate();
        let text = b"prefix \xff remaining text\r\n";
        let game = [&text[..], &event(nonce, READY_KIND, 0), b"tail"].concat();
        let console = Sink::default();
        let mut link = EditorLink::new(
            nonce,
            Accepted::default(),
            Cursor::new(game.clone()),
            OutputRelay::isolated(Console(console.clone())),
        )
        .unwrap();
        link.drain();
        assert_eq!(link.receive().unwrap().unwrap().kind, READY_KIND);
        assert_eq!(
            *console.0.lock().unwrap(),
            "prefix \u{fffd} remaining text\r\ntail".as_bytes()
        );
        let (_, redirected) = read_all(nonce, Accepted::default(), game);
        assert_eq!(redirected, [&text[..], b"tail"].concat());
    }

    #[test]
    fn a_windows_console_preserves_characters_split_across_reads_and_replaces_a_truncated_tail() {
        let bytes = b"ok \xe2\x82\xac \xff \xf0\x9f\x90\x9c \xe2\x82";
        for split in 0..=bytes.len() {
            let console = Sink::default();
            let mut output = GameOutput::console(Console(console.clone()));
            output.forward(&bytes[..split]);
            output.finish(&bytes[split..]);
            assert_eq!(
                *console.0.lock().unwrap(),
                "ok \u{20ac} \u{fffd} \u{1f41c} \u{fffd}".as_bytes(),
                "split at {split}"
            );
        }
    }

    #[test]
    fn an_editor_that_does_not_receive_keeps_a_bounded_queue_and_learns_of_the_loss() {
        let nonce = Nonce::generate();
        let accepted = Accepted::default();
        accepted.insert("game.event").unwrap();
        let output = (0..MAX_QUEUED_MESSAGES as u64 + 5)
            .flat_map(|number| event(nonce, "game.event", number))
            .collect();
        let (mut link, _) = read_all(nonce, accepted, output);
        assert_eq!(link.receive(), Err(ChannelError::Overflow { dropped: 5 }));
        let mut queued = 0;
        while link.receive().unwrap().is_some() {
            queued += 1;
        }
        assert_eq!(queued, MAX_QUEUED_MESSAGES);
    }

    #[test]
    fn an_overloaded_editor_makes_progress_between_loss_reports() {
        let nonce = Nonce::generate();
        let (game, output) = mpsc::channel();
        let mut link = EditorLink::new(
            nonce,
            Accepted::default(),
            Feed(output),
            OutputRelay::isolated(Sink::default()),
        )
        .unwrap();
        for n in 0..MAX_QUEUED_MESSAGES {
            game.send(event(nonce, READY_KIND, n as u64)).unwrap();
        }
        for round in 0..2 {
            game.send(event(nonce, READY_KIND, 100)).unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            while link.losses.dropped.load(Ordering::Relaxed) == 0 {
                assert!(Instant::now() < deadline, "the queue did not fill");
                thread::yield_now();
            }
            if round == 0 {
                assert_eq!(link.receive(), Err(ChannelError::Overflow { dropped: 1 }));
            }
        }
        assert_eq!(link.receive().unwrap().unwrap().body, 0);
        assert_eq!(link.receive(), Err(ChannelError::Overflow { dropped: 1 }));
        assert_eq!(link.receive().unwrap().unwrap().body, 1);
    }

    #[test]
    fn rejected_requests_cannot_fill_the_event_subscription_table() {
        let subscriptions = Accepted::default();
        let (mut link, _) = read_all(Nonce::generate(), subscriptions.clone(), Vec::new());
        let (release, blocked) = mpsc::channel();
        link.attach_input(Stalled(blocked)).unwrap();
        let large = "x".repeat(MAX_BODY_BYTES);
        assert_eq!(
            link.send(1, "oversized", large.into()),
            Err(ChannelError::TooLarge)
        );
        assert!(!subscriptions.contains("oversized"));
        for id in 1..=MAX_QUEUED_MESSAGES + 1 {
            match link.send(id as u64, PING_KIND, Value::Null) {
                Ok(()) | Err(ChannelError::Full) => {}
                Err(error) => panic!("{error}"),
            }
        }
        for n in 0..MAX_ACCEPTED_KINDS {
            let kind = format!("failed.{n}");
            if link.send(1000 + n as u64, &kind, Value::Null).is_err() {
                assert!(!subscriptions.contains(&kind));
            }
        }
        assert_eq!(subscriptions.insert("game.event"), Ok(()));
        drop(release);
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match link.send(2000, "game.real", Value::Null) {
                Ok(()) => break,
                Err(ChannelError::Full) if Instant::now() < deadline => thread::yield_now(),
                Err(error) => panic!("failed sends exhausted the reply table: {error}"),
            }
        }
    }

    #[test]
    fn stalled_launcher_output_does_not_hold_the_handshake_or_a_reply() {
        let nonce = Nonce::generate();
        let (release, blocked) = mpsc::channel();
        let reply = Message {
            kind: PING_KIND.into(),
            id: 3,
            body: 4.into(),
        };
        let output = [
            b"ordinary text before readiness".to_vec(),
            event(nonce, READY_KIND, 0),
            encode(nonce, &reply).unwrap(),
        ]
        .concat();
        let mut link = EditorLink::new(
            nonce,
            Accepted::default(),
            Cursor::new(output),
            OutputRelay::isolated(Stalled(blocked)),
        )
        .unwrap();
        link.drain();
        let finished = link.reader.is_finished();
        drop(release);
        assert!(finished, "a stalled sink blocked the decoder");
        assert_eq!(link.receive().unwrap().unwrap().kind, READY_KIND);
        assert_eq!(link.receive().unwrap(), Some(reply));
    }

    #[test]
    fn launcher_backpressure_reports_lost_bytes_and_preserves_the_following_event() {
        let nonce = Nonce::generate();
        let (release, blocked) = mpsc::channel();
        let mut output = vec![b'x'; 2 * 1024 * 1024];
        output.extend(event(nonce, READY_KIND, 0));
        let mut link = EditorLink::new(
            nonce,
            Accepted::default(),
            Cursor::new(output),
            OutputRelay::isolated(Stalled(blocked)),
        )
        .unwrap();
        wait_for(&link.reader, Duration::from_secs(20));
        assert!(link.reader.is_finished());
        let loss = link.receive();
        drop(release);
        let Err(ChannelError::OutputOverflow {
            dropped_bytes,
            dropped: 0,
        }) = loss
        else {
            panic!("missing output loss report: {loss:?}");
        };
        // The writer may already have taken one chunk from the one MiB queue.
        let queued = 1024 * 1024;
        assert!((queued - relay::CHUNK_BYTES as u64..=queued).contains(&dropped_bytes));
        assert_eq!(link.receive().unwrap().unwrap().kind, READY_KIND);
        assert_eq!(link.receive().unwrap(), None);
    }

    #[test]
    fn a_request_allows_its_reply_without_subscribing_to_same_kind_events() {
        let nonce = Nonce::generate();
        let (game, output) = mpsc::channel();
        let mut link = EditorLink::new(
            nonce,
            Accepted::default(),
            Feed(output),
            OutputRelay::isolated(std::io::sink()),
        )
        .unwrap();
        link.attach_input(Sink::default()).unwrap();
        link.send(3, "game.check", Value::Null).unwrap();
        let reply = Message {
            kind: "game.check".into(),
            id: 3,
            body: 7.into(),
        };
        game.send(event(nonce, READY_KIND, 0)).unwrap();
        game.send(event(nonce, "game.check", 1)).unwrap();
        game.send(encode(nonce, &reply).unwrap()).unwrap();
        drop(game);
        link.drain();
        assert_eq!(link.receive().unwrap().unwrap().kind, READY_KIND);
        assert_eq!(link.receive().unwrap(), Some(reply));
        assert_eq!(link.receive().unwrap(), None);
    }

    /// Gives what the test sends, and ends when the test drops the other end.
    struct Feed(mpsc::Receiver<Vec<u8>>);
    impl Read for Feed {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let Ok(bytes) = self.0.recv() else {
                return Ok(0);
            };
            buffer[..bytes.len()].copy_from_slice(&bytes);
            Ok(bytes.len())
        }
    }

    #[test]
    fn the_editor_writes_to_the_game_only_after_the_game_is_ready() {
        let nonce = Nonce::generate();
        let (game, output) = mpsc::channel();
        let input = Sink::default();
        let mut link = EditorLink::new(
            nonce,
            Accepted::default(),
            Feed(output),
            OutputRelay::isolated(Sink::default()),
        )
        .unwrap();
        link.attach_input(input.clone()).unwrap();
        assert_eq!(link.send(1, PING_KIND, Value::Null), Ok(()));
        thread::sleep(Duration::from_millis(100));
        assert!(
            input.0.lock().unwrap().is_empty(),
            "sent before the game was ready"
        );
        game.send(event(nonce, READY_KIND, 0)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while input.0.lock().unwrap().is_empty() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_stalled_game_leaves_the_editor_queue_bounded_with_a_typed_full_error() {
        let (resume, stalled) = mpsc::channel();
        let (mut link, _) = read_all(Nonce::generate(), Accepted::default(), Vec::new());
        assert_eq!(
            link.send(1, PING_KIND, Value::Null),
            Err(ChannelError::NotRunning)
        );
        link.attach_input(Stalled(stalled)).unwrap();
        let mut taken = 0;
        let error = loop {
            match link.send(taken as u64 + 1, PING_KIND, Value::Null) {
                Ok(_) => taken += 1,
                Err(error) => break error,
            }
            assert!(taken <= MAX_QUEUED_MESSAGES + 1, "the queue has no cap");
        };
        assert_eq!(error, ChannelError::Full);
        drop(resume);
    }
}
