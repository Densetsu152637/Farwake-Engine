//! HTTP/1.1 on an ephemeral IPv4 loopback socket. A single owner polls a fixed
//! number of nonblocking sockets. Never read files, reuse connections or pipeline.
use super::session::{Api, Session};
use anyhow::Result;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::rand::{SecureRandom, SystemRandom};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

const MAX_HEAD: usize = 8192;
const MAX_BODY: usize = 4096;
const MAX_CONNECTIONS: usize = 8;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

struct Admission {
    host: String,
    origin: String,
    bearer: String,
}

pub(super) struct Server {
    listener: TcpListener,
    admission: Admission,
    clients: Vec<Connection>,
}

impl Server {
    pub fn bind() -> Result<(Self, String)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let host = listener.local_addr()?.to_string();
        let origin = format!("http://{host}");
        let mut bytes = [0_u8; 32];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| anyhow::anyhow!("OS randomness unavailable"))?;
        let token = URL_SAFE_NO_PAD.encode(bytes);
        let url = format!("{origin}/#{token}");
        let admission = Admission {
            host,
            origin,
            bearer: format!("Bearer {token}"),
        };
        Ok((
            Self {
                listener,
                admission,
                clients: Vec::new(),
            },
            url,
        ))
    }

    pub fn poll(&mut self, session: &mut Session) -> io::Result<()> {
        while self.clients.len() < MAX_CONNECTIONS {
            match self.listener.accept() {
                Ok((socket, _)) => {
                    socket.set_nonblocking(true)?;
                    self.clients.push(Connection::new(socket));
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::WouldBlock
                            | ErrorKind::ConnectionAborted
                            | ErrorKind::ConnectionReset
                    ) =>
                {
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        self.clients.retain_mut(|client| {
            !session.ended() && client.poll(&self.admission, session).unwrap_or(false)
        });
        Ok(())
    }
}

struct Connection {
    socket: TcpStream,
    deadline: Instant,
    bytes: Vec<u8>,
    response: Option<Response>,
}

impl Connection {
    fn new(socket: TcpStream) -> Self {
        Self {
            socket,
            deadline: Instant::now() + REQUEST_TIMEOUT,
            bytes: Vec::new(),
            response: None,
        }
    }

    fn poll(&mut self, admission: &Admission, session: &mut Session) -> io::Result<bool> {
        if self.deadline <= Instant::now() {
            return Ok(false);
        }
        if let Some(response) = &mut self.response {
            return response.send(&mut self.socket);
        }
        let mut buffer = [0; MAX_HEAD + MAX_BODY];
        let available = buffer.len() - self.bytes.len();
        match self.socket.read(&mut buffer[..available]) {
            Ok(0) => return Ok(false),
            Ok(count) => self.bytes.extend_from_slice(&buffer[..count]),
            Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(true),
            Err(error) => return Err(error),
        }
        let mut reply = match admission.parse(&self.bytes) {
            Ok(None) => return Ok(true),
            Ok(Some(Request::Static(path))) => asset(path),
            Ok(Some(Request::Private(client, api))) => session.handle(client, api),
            Err(status) => Response::empty(status),
        };
        self.deadline = Instant::now() + REQUEST_TIMEOUT;
        let pending = reply.send(&mut self.socket)?;
        self.response = Some(reply);
        Ok(pending)
    }
}

enum Request<'a> {
    Static(&'a str),
    Private(&'a str, Api),
}

type Rejection = &'static str;
const BAD: &str = "400 Bad Request";
const DENIED: &str = "403 Forbidden";
const TOO_LARGE: &str = "413 Content Too Large";

fn unique<'a>(headers: &[httparse::Header<'a>], name: &str) -> Result<Option<&'a str>, Rejection> {
    let mut values = headers
        .iter()
        .filter(|header| header.name.eq_ignore_ascii_case(name));
    let value = values
        .next()
        .map(|header| std::str::from_utf8(header.value))
        .transpose()
        .map_err(|_| BAD)?;
    if values.next().is_some() {
        return Err(BAD);
    }
    Ok(value)
}

impl Admission {
    fn parse<'a>(&self, bytes: &'a [u8]) -> Result<Option<Request<'a>>, Rejection> {
        let mut headers = [httparse::EMPTY_HEADER; 48];
        let mut request = httparse::Request::new(&mut headers);
        let parsed = request.parse(bytes).map_err(|_| BAD)?;
        let httparse::Status::Complete(size) = parsed else {
            return if bytes.len() >= MAX_HEAD {
                Err(TOO_LARGE)
            } else {
                Ok(None)
            };
        };
        if size > MAX_HEAD {
            return Err(TOO_LARGE);
        }
        if request.version != Some(1)
            || !bytes[..size].ends_with(b"\r\n\r\n")
            || bytes[..size]
                .windows(2)
                .any(|pair| pair[1] == b'\n' && pair[0] != b'\r')
            || bytes.starts_with(b"\n")
        {
            return Err(BAD);
        }
        let header = |name: &str| unique(request.headers, name);
        let origin = header("Origin")?;
        if header("Host")? != Some(self.host.as_str()) || origin.is_some_and(|v| v != self.origin) {
            return Err(DENIED);
        }
        if header("Transfer-Encoding")?.is_some()
            || header("Content-Encoding")?.is_some()
            || header("Expect")?.is_some()
            || header("Upgrade")?.is_some()
        {
            return Err(BAD);
        }
        let length = header("Content-Length")?;
        let path = request.path.ok_or(BAD)?;
        if request.method == Some("GET") && length.is_none() && bytes.len() == size {
            return Ok(Some(Request::Static(path)));
        }
        if request.method != Some("POST")
            || origin.is_none()
            || header("Authorization")? != Some(self.bearer.as_str())
        {
            return Err(DENIED);
        }
        let client = header("X-Farwake-Client")?
            .filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(DENIED)?;
        if header("Content-Type")? != Some("application/json") {
            return Err(BAD);
        }
        let length = length
            .filter(|v| v.bytes().all(|b| b.is_ascii_digit()))
            .ok_or(BAD)?
            .parse::<usize>()
            .map_err(|_| BAD)?;
        if length > MAX_BODY {
            return Err(TOO_LARGE);
        }
        let body = &bytes[size..];
        if body.len() < length {
            return Ok(None);
        }
        if body.len() != length {
            return Err(BAD);
        }
        let api = Api::parse(path, body).ok_or(BAD)?;
        Ok(Some(Request::Private(client, api)))
    }
}

fn asset(path: &str) -> Response {
    let (mime, bytes): (&str, &[u8]) = match path {
        "/" => ("text/html; charset=utf-8", include_bytes!("index.html")),
        "/play.js" => ("text/javascript", include_bytes!("play.js")),
        "/play.css" => ("text/css", include_bytes!("play.css")),
        _ => return Response::empty("404 Not Found"),
    };
    Response::new("200 OK", mime, Rc::new(bytes.to_vec()), "")
}

pub(super) struct Response {
    headers: Vec<u8>,
    body: Rc<Vec<u8>>,
    sent: usize,
}

impl Response {
    fn new(status: &str, mime: &str, body: Rc<Vec<u8>>, extra: &str) -> Self {
        let headers = format!("HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\
            Connection: close\r\nCache-Control: no-store\r\nReferrer-Policy: same-origin\r\n\
            X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n\
            Cross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: {POLICY}\r\n{extra}\r\n", body.len()).into_bytes();
        Self {
            headers,
            body,
            sent: 0,
        }
    }

    pub fn empty(status: &str) -> Self {
        Self::new(status, "text/plain", Rc::default(), "")
    }

    pub fn status(data: &impl serde::Serialize) -> Self {
        match serde_json::to_vec(data) {
            Ok(bytes) => Self::new("200 OK", "application/json", Rc::new(bytes), ""),
            Err(_) => Self::empty("500 Internal Server Error"),
        }
    }

    pub fn frame(pixels: Rc<Vec<u8>>, epoch: u64, id: u64) -> Self {
        let extra = format!(
            "X-Epoch: {epoch}\r\nX-Frame: {id}\r\nX-Width: {}\r\nX-Height: {}\r\n",
            super::WIDTH,
            super::HEIGHT
        );
        Self::new("200 OK", "application/octet-stream", pixels, &extra)
    }

    fn send(&mut self, socket: &mut TcpStream) -> io::Result<bool> {
        while self.sent < self.headers.len() + self.body.len() {
            let chunk = if self.sent < self.headers.len() {
                &self.headers[self.sent..]
            } else {
                &self.body[self.sent - self.headers.len()..]
            };
            match socket.write(chunk) {
                Ok(0) => return Ok(false),
                Ok(count) => self.sent += count,
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(true),
                Err(error) => return Err(error),
            }
        }
        Ok(false)
    }
}
