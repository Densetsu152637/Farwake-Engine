//! Client-side driver: speaks the control protocol over any [`MessageEndpoint`].
use crate::{
    OnlineError,
    limits::OnlineLimits,
    protocol::{
        Blob, ClientBody, ClientEnvelope, Credential, PROTOCOL_VERSION, ServerBody, ServerEnvelope,
    },
    service::DEVICE_SECRET_BYTES,
};
use engine_network::{Delivery, Lane, LinkEvent, MessageEndpoint, PollBudget, SERVER_PEER};
use ring::rand::{SecureRandom, SystemRandom};
use std::{io::Write, path::Path};
use zeroize::Zeroizing;

/// A guest's identity: random bytes generated on the device and kept in a file. Whoever has
/// them is that guest, so they are never printed, and the server stores only a hash.
pub struct DeviceSecret(Zeroizing<Vec<u8>>);
impl DeviceSecret {
    /// Reads the secret at `path`, or generates it and stores it there (mode 0600 on Unix).
    ///
    /// # Errors
    ///
    /// [`OnlineError::Io`] if the file cannot be read or created; [`OnlineError::Invalid`] if it
    /// does not hold a device secret or the random generator fails.
    pub fn load_or_create(path: &Path) -> Result<Self, OnlineError> {
        match std::fs::read(path) {
            Ok(bytes) => {
                let bytes = Zeroizing::new(bytes);
                if bytes.len() != DEVICE_SECRET_BYTES {
                    return Err(OnlineError::Invalid("device secret file"));
                }
                Ok(Self(bytes))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let mut bytes = Zeroizing::new(vec![0; DEVICE_SECRET_BYTES]);
                SystemRandom::new()
                    .fill(&mut bytes)
                    .map_err(|_| OnlineError::Invalid("no randomness"))?;
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                options.open(path)?.write_all(&bytes)?;
                Ok(Self(bytes))
            }
            Err(error) => Err(error.into()),
        }
    }
    /// The credential to sign in or delete the account with.
    pub fn credential(&self) -> Credential {
        Credential::Guest {
            secret: Blob(self.0.to_vec()),
        }
    }
}

/// What [`OnlineClient::poll`] reports.
#[derive(Clone, Debug, PartialEq)]
pub enum ClientEvent {
    /// The transport admitted this client (the server accepted its certificate).
    Connected,
    /// The connection ended; the text says why.
    Disconnected(String),
    /// Answer to request `id`.
    Response {
        /// The request ID.
        id: u32,
        /// The server's answer.
        body: ServerBody,
    },
    /// Unsolicited server message (member joined, host changed, match found...).
    Notification(ServerBody),
}

/// A client of the control protocol over one endpoint.
pub struct OnlineClient<E: MessageEndpoint> {
    endpoint: E,
    limits: OnlineLimits,
    next_id: u32,
}
impl<E: MessageEndpoint> OnlineClient<E> {
    /// Wraps a connected or connecting client endpoint.
    ///
    /// # Errors
    ///
    /// [`OnlineError::Invalid`] if `limits` does not pass [`OnlineLimits::validate`].
    pub fn new(endpoint: E, limits: OnlineLimits) -> Result<Self, OnlineError> {
        limits.validate()?;
        Ok(Self {
            endpoint,
            limits,
            next_id: 1,
        })
    }
    /// The transport.
    pub fn endpoint(&self) -> &E {
        &self.endpoint
    }
    /// The transport, mutably.
    pub fn endpoint_mut(&mut self) -> &mut E {
        &mut self.endpoint
    }

    /// Sends one request and returns its ID; the answer arrives as [`ClientEvent::Response`].
    ///
    /// # Errors
    ///
    /// [`OnlineError::Protocol`] if the message cannot be encoded within
    /// `max_message_bytes`; [`OnlineError::Network`] if the transport refuses it.
    pub fn request(&mut self, body: ClientBody) -> Result<u32, OnlineError> {
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).unwrap_or(1);
        let payload = ClientEnvelope {
            v: PROTOCOL_VERSION,
            id,
            body,
        }
        .encode(&self.limits)?;
        self.endpoint.send(
            SERVER_PEER,
            Lane::SESSION,
            Delivery::ReliableOrdered,
            &payload,
        )?;
        Ok(id)
    }
    /// Authenticates with a connect token (must be the first request).
    ///
    /// # Errors
    ///
    /// As [`request`](Self::request).
    pub fn hello(&mut self, token: &[u8]) -> Result<u32, OnlineError> {
        self.request(ClientBody::Hello {
            token: Blob(token.to_vec()),
        })
    }

    /// Exchanges a guest secret or provider token for a connect token; the answer is
    /// `ServerBody::SignedIn`, whose token goes to [`hello`](Self::hello).
    ///
    /// # Errors
    ///
    /// As [`request`](Self::request).
    pub fn sign_in(&mut self, credential: Credential) -> Result<u32, OnlineError> {
        self.request(ClientBody::SignIn { credential })
    }
    /// Deletes the identity `subject`, proven by its own credential.
    ///
    /// # Errors
    ///
    /// As [`request`](Self::request).
    pub fn delete_account(
        &mut self,
        subject: &str,
        credential: Credential,
    ) -> Result<u32, OnlineError> {
        self.request(ClientBody::DeleteAccount {
            subject: subject.to_owned(),
            credential,
        })
    }

    /// Reads the transport once. A server message that does not decode ends the connection and
    /// is reported as [`ClientEvent::Disconnected`].
    ///
    /// # Errors
    ///
    /// [`OnlineError::Network`] if polling the transport fails.
    pub fn poll(&mut self) -> Result<Vec<ClientEvent>, OnlineError> {
        let mut out = Vec::new();
        for event in self.endpoint.poll(PollBudget::default())? {
            match event {
                LinkEvent::Authenticated(_) => {}
                LinkEvent::Connected(_) => out.push(ClientEvent::Connected),
                LinkEvent::Disconnected { reason, .. } => {
                    out.push(ClientEvent::Disconnected(reason));
                }
                LinkEvent::Message {
                    lane,
                    delivery,
                    payload,
                    ..
                } => {
                    if lane != Lane::SESSION || delivery != Delivery::ReliableOrdered {
                        continue;
                    }
                    match ServerEnvelope::decode(&payload, &self.limits) {
                        Ok(envelope) if envelope.id == 0 => {
                            out.push(ClientEvent::Notification(envelope.body));
                        }
                        Ok(envelope) => out.push(ClientEvent::Response {
                            id: envelope.id,
                            body: envelope.body,
                        }),
                        Err(_) => {
                            // A server that violates the protocol is not trusted further.
                            self.endpoint.disconnect(SERVER_PEER);
                            out.push(ClientEvent::Disconnected("protocol violation".into()));
                        }
                    }
                }
            }
        }
        Ok(out)
    }
}
