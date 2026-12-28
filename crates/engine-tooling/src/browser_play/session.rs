//! A single controller leases input. Epochs separate new games from old HTTP requests.
use super::{
    ProjectSource,
    game::{Details, Game},
    http::Response,
    input::Sample,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

const LEASE: Duration = Duration::from_secs(3);
const IDLE: Duration = Duration::from_secs(300);
const FRAME: Duration = Duration::from_millis(67);
const STEP: Duration = Duration::from_nanos((engine_desktop::FIXED_DELTA * 1e9) as u64);
const CONFLICT: &str = "409 Conflict";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Frame {
    epoch: u64,
    after: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Play,
    Stop,
    Reload,
    End,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Control {
    epoch: u64,
    action: Action,
}

pub(super) enum Api {
    Status,
    Frame(Frame),
    Input(Sample),
    Control(Control),
}

impl Api {
    pub fn parse(path: &str, body: &[u8]) -> Option<Self> {
        if body.trim_ascii_start().first() != Some(&b'{') {
            return None;
        }
        match path {
            "/v1/status" => serde_json::from_slice::<Empty>(body)
                .ok()
                .map(|_| Self::Status),
            "/v1/frame" => serde_json::from_slice(body).ok().map(Self::Frame),
            "/v1/input" => serde_json::from_slice::<Sample>(body)
                .ok()
                .filter(Sample::valid)
                .map(Self::Input),
            "/v1/control" => serde_json::from_slice(body).ok().map(Self::Control),
            _ => None,
        }
    }
}

#[derive(Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum State {
    Ready,
    Playing,
    Stopped,
    Error,
    Ended,
}

#[derive(Serialize)]
struct Status {
    state: State,
    epoch: u64,
    frame: u64,
    sequence: u64,
    #[serde(flatten)]
    details: Details,
}

pub(super) struct Session {
    source: ProjectSource,
    game: Option<Game>,
    status: Status,
    pixels: Option<Rc<Vec<u8>>>,
    sending: Weak<Vec<u8>>,
    controller: Option<String>,
    last_request: Instant,
    next_tick: Instant,
    next_frame: Instant,
    next_send: Instant,
}

impl Session {
    fn stopped(source: ProjectSource) -> Self {
        let now = Instant::now();
        Self {
            source,
            game: None,
            pixels: None,
            sending: Weak::new(),
            status: Status {
                state: State::Stopped,
                epoch: 1,
                frame: 0,
                sequence: 0,
                details: Details::default(),
            },
            controller: None,
            last_request: now,
            next_tick: now,
            next_frame: now,
            next_send: now,
        }
    }

    pub fn open(source: ProjectSource) -> Result<Self> {
        let mut session = Self::stopped(source);
        if let Err(error) = session.start(false) {
            session.close()?;
            return Err(error);
        }
        session.last_request = Instant::now();
        Ok(session)
    }

    fn start(&mut self, playing: bool) -> Result<()> {
        let game = Game::open(&self.source)?;
        self.status.details = Details {
            project_name: game.project_name().to_owned(),
            ..Default::default()
        };
        self.game = Some(game);
        self.render()?;
        self.status.state = if playing {
            State::Playing
        } else {
            State::Ready
        };
        self.next_tick = Instant::now();
        Ok(())
    }

    fn render(&mut self) -> Result<()> {
        if let Some(game) = &mut self.game {
            self.pixels = Some(Rc::new(game.render(&mut self.status.details)?));
            self.status.frame += 1;
            self.next_frame = Instant::now() + FRAME;
        }
        Ok(())
    }

    pub fn close(&mut self) -> Result<()> {
        self.status.state = State::Stopped;
        self.status.details.active_scripts = 0;
        self.status.details.pointer = None;
        self.status.details.last_action = None;
        self.pixels = None;
        if let Some(game) = self.game.take() {
            game.close()?;
        }
        Ok(())
    }

    fn reset_epoch(&mut self) {
        self.status.epoch += 1;
        self.status.sequence = 0;
        self.status.details.pointer = None;
        self.next_send = Instant::now();
        if let Some(game) = &mut self.game {
            game.devices.release();
        }
    }

    fn control(&mut self, action: Action) -> Result<()> {
        let playing = self.status.state == State::Playing;
        self.reset_epoch();
        match action {
            Action::Play if self.game.is_some() => {
                self.status.state = State::Playing;
                self.next_tick = Instant::now();
            }
            Action::Play => self.start(true)?,
            Action::Stop => self.close()?,
            Action::Reload => {
                self.close()?;
                self.start(playing)?;
            }
            Action::End => {
                self.close()?;
                self.status.state = State::Ended;
            }
        }
        Ok(())
    }

    fn failed(&mut self, error: anyhow::Error) {
        eprintln!("Browser Play: {error:#}");
        self.reset_epoch();
        if let Err(error) = self.close() {
            eprintln!("Browser Play cleanup: {error:#}");
        }
        self.status.state = State::Error;
    }

    pub fn ended(&self) -> bool {
        self.status.state == State::Ended || self.last_request.elapsed() >= IDLE
    }

    pub fn advance(&mut self, now: Instant) {
        if now.duration_since(self.last_request) >= LEASE {
            if self.controller.take().is_some() {
                self.reset_epoch();
            }
            return;
        }
        if self.controller.is_some()
            && self.status.state == State::Playing
            && let Err(error) = self.simulate(now)
        {
            self.failed(error);
        }
    }

    fn simulate(&mut self, now: Instant) -> Result<()> {
        // Cap catch-up even after a suspended machine or expensive GPU readback.
        self.next_tick = self.next_tick.max(now - STEP * 5);
        while self.next_tick <= now {
            self.next_tick += STEP;
            if let Some(game) = &mut self.game
                && !game.tick(&mut self.status.details)?
            {
                return self.control(Action::Stop);
            }
        }
        if self.next_frame <= now {
            self.render()?;
        }
        Ok(())
    }

    fn latest_frame(&mut self, frame: Frame, now: Instant) -> Response {
        if let Some(pixels) = &self.pixels
            && frame.after < self.status.frame
            && now >= self.next_send
        {
            // The session itself owns one reference to the current image.
            // Any other live reference belongs to a socket still writing it.
            let current = usize::from(self.sending.as_ptr() == Rc::as_ptr(pixels));
            if self.sending.strong_count() <= current {
                self.sending = Rc::downgrade(pixels);
                self.next_send = now + FRAME;
                return Response::frame(Rc::clone(pixels), self.status.epoch, self.status.frame);
            }
        }
        Response::empty("204 No Content")
    }

    pub fn handle(&mut self, client: &str, api: Api) -> Response {
        if let Some(owner) = &self.controller {
            if client != owner {
                return Response::empty("423 Locked");
            }
        } else if matches!(api, Api::Status) {
            self.controller = Some(client.to_owned());
            self.next_tick = Instant::now();
        } else {
            return Response::empty(CONFLICT);
        }
        let now = Instant::now();
        let reply = match api {
            Api::Status => Response::status(&self.status),
            Api::Control(request) if request.epoch == self.status.epoch => {
                if let Err(error) = self.control(request.action) {
                    self.failed(error);
                }
                Response::status(&self.status)
            }
            Api::Input(sample)
                if sample.epoch == self.status.epoch
                    && self.status.state == State::Playing
                    && sample.sequence > self.status.sequence =>
            {
                let sequence = sample.sequence;
                if let Some(game) = &mut self.game
                    && !game.devices.update(sample, now)
                {
                    return Response::empty("429 Too Many Requests");
                }
                self.status.sequence = sequence;
                Response::status(&self.status)
            }
            Api::Frame(frame) if frame.epoch == self.status.epoch => self.latest_frame(frame, now),
            _ => return Response::empty(CONFLICT),
        };
        self.last_request = Instant::now();
        reply
    }
}
