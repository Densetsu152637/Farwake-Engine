# Online services: tokens, lobby, matchmaking and host migration

The `engine-online` crate is a self-hostable control plane for multiplayer games. It adds
certificate-bound authentication tokens, a lobby / session browser, rule-based matchmaking and
host migration on top of the engine's authenticated transports
([network transports](networking-transport.md)), plus a reference server binary,
`engine-online-server`. Everything runs from this repository: there is no third-party hosted
service. The optional account store uses local files. Games supply ratings through `PlayerDirectory`.

NAT traversal and relay forwarding are **not** here (they live in the NAT/relay crate,
[NAT traversal and relay](online-nat-relay.md)); this crate only carries what they need: an opaque
per-member *connectivity candidates* blob exchanged through the lobby, a server-derived **per-pair
punch secret** delivered to exactly the two members, **pair-scoped relay credentials** with an
adapter (`relay::relay_authorizer`) that plugs into the relay, and the host's **game-certificate
fingerprint** that joiners pin.

## Architecture

```text
 client app                                         online server (one process)
 ┌───────────────┐   mutual-TLS 1.3 (QUIC | TCP)   ┌──────────────────────────────────────────┐
 │ OnlineClient  │ ─────── Lane::SESSION ───────▶ │ OnlineServer<E: MessageEndpoint>          │
 │  (any         │   JSON, ReliableOrdered         │   CertificateBinding (authorize hook)     │
 │  endpoint)    │ ◀──────────────────────────────  │   └─ OnlineService  (explicit clock)      │
 └───────────────┘                                  │        SessionGate ─ TokenVerifier        │
        │ join token (cert-bound)                   │        Lobby ─ MigrationState hook        │
        ▼                                           │        Matchmaker                         │
 ┌───────────────┐  verifies with the same          │        TokenIssuer (signs join tokens)    │
 │ game server   │  TokenVerifier / SessionGate     └──────────────────────────────────────────┘
 └───────────────┘
```

| Layer | Types | I/O |
| --- | --- | --- |
| Cores (sans-IO, deterministic) | `token::{TokenIssuer, TokenVerifier}`, `SessionGate`, `Lobby`, `Matchmaker`, `elect_host` | none; time is passed in (`Now`) |
| Service | `OnlineService` (gate + lobby + matchmaker + issuer) | Optional synchronous account storage and directory callbacks |
| Drivers | `OnlineServer<E>`, `OnlineClient<E>` for any `MessageEndpoint` | Nonblocking transport polling plus service work on the server |
| Binary | `engine-online-server` (`config` module) | binds one socket |

Every message is untrusted input: sizes are capped before parsing, every field is re-validated
against `OnlineLimits`, every table is bounded, and every failure closes (disconnects) rather than
degrades.

## Authentication tokens and the trust model

### Why tokens on top of certificates

The transport already proves *possession of a certificate* (TLS 1.3 client certificates, verified
against configured roots). A certificate says nothing about *which account* the holder is or what
they may do. A token is the issuer's signed statement "subject S, holding the certificate with
fingerprint F, may do X until T". Binding the token to the certificate fingerprint makes a stolen
token useless to anyone who lacks the matching private key, and a stolen certificate useless without
a token.

### Token format (`token` module)

Bounded canonical binary (at most 1024 bytes); there is exactly one valid encoding of any token.

```text
u8  version (1)
u8  len | key id      1..=32  ASCII identifier        u8 len | issuer    1..=64
u8  len | audience    1..=64  ASCII identifier        u8 len | subject   1..=64 (UTF-8, no controls)
u8  has_session | [u64 BE session]
[32] SHA-256 of the client's TLS leaf certificate DER
u64 BE issued_at | u64 BE expires_at (unix seconds) | [16] random nonce
u8  scope count 1..=8 | scopes: 1 Connect | 2 JoinSession{session, epoch}
    | 3 Relay{session, [16] channel, party A|B} | 4 Custom(name)
[64] Ed25519 signature over "engine-online/token/v1\0" || everything above
```

Signing and verification use `ring` (Ed25519, SHA-256, `SystemRandom` for nonces). The certificate
comparison uses `subtle`'s constant-time equality. Parsing validates every field, rejects trailing
bytes and duplicate scopes, and happens before signature verification, but allocates only bounded,
already-validated strings.

### Issuing and verifying

* `TokenIssuer::from_pkcs8(key_id, issuer, pkcs8, max_lifetime)` holds the private key. It has no
  `Debug`, `Clone` or `Serialize`; key buffers are wiped on drop (`zeroize`). Keys come from
  `engine-online-server generate-key` or `openssl genpkey -algorithm ed25519`.
* `TokenVerifier` trusts a set of `TrustedKey { key_id, issuer, public key }` (at most 16) and
  checks, in order: encoding, key id, **signature**, issuer (a key may only assert the issuer it was
  registered for), audience, validity window with a configurable clock skew (default 30 s, applied
  to both ends), maximum lifetime (default 24 h regardless of what was signed), exact required scope,
  **certificate binding** (constant time) and finally **replay**.
* The replay cache stores the nonce of *single-use* tokens until `expires_at + skew`. It is bounded
  (`replay_capacity`, default 65 536) and **per certificate fingerprint** (`replay_per_fingerprint`,
  default 1 024, never more than half of the capacity): a fingerprint over its share evicts *its own*
  oldest nonce instead of taking space from others, so one certificate cannot fill the cache and
  lock everybody else out for the token lifetime (up to 24 h). The price is that the evicted token
  can be replayed again, but only by the holder of the certificate it is bound to. When the cache is
  full of many fingerprints' entries, single-use tokens are rejected (fail closed). A nonce is
  consumed only after every other check passed, so a stranger presenting your token on the wrong
  certificate cannot burn it.
* **Rotation**: `add_key` the new public key on every verifier, switch the signer, wait for the
  old tokens to expire, `remove_key` the old one. Removal takes effect immediately.
* Scopes are exact. `JoinSession { session, epoch }` carries the host epoch (see
  [host migration](#host-migration)); `Relay { session, channel, party }` is a pair-scoped
  relay-allocation credential (see [relay credentials](#relay-credentials-and-nat-introductions)).

### Binding tokens to the live connection

```rust
let binding = CertificateBinding::new(512, Duration::from_secs(30));
let security = QuicServerSecurity::new(
    chain, key, client_roots,
    binding.authorize_verified(),          // or binding.authorizer(|peer, chain| my_policy(peer, chain))
)?;
let endpoint = QuicServer::bind(addr, QuicServerConfig::default(), security)?;
let mut server = OnlineServer::new(endpoint, service, binding);   // claims the fingerprint at Connected
loop { server.poll()?; /* sleep ~2 ms when idle */ }
```

`CertificateBinding::authorizer` wraps your admission policy. When TLS has verified the chain and
your policy admits the peer, it records the SHA-256 of the **leaf** certificate under the assigned
`PeerId`. The table is bounded (`max_entries`; a full table rejects the peer) and entries that are
never claimed expire after `ttl`. At `Connected`, `OnlineServer` claims the fingerprint and hands
it to the `SessionGate`.

`SessionGate` disconnects a peer without a valid `hello` within `auth_timeout_ms` (default 5 s).
Version 1 starts with `hello`. Version 2 also accepts `sign_in` and `delete_account` before
`hello`. Neither extends the deadline or grants access to the lobby or matchmaking. A bad token,
wrong certificate or replay gets a generic authentication failure and closes the connection.
A peer without a recorded fingerprint is disconnected. When the admitting token expires the
peer is disconnected and must send `hello` again
with a fresh token on a new connection. Deadlines and admitting-token expiry are checked before
processing each request as well as during periodic ticks, so queued messages cannot extend admission
after a delayed poll. A new authenticated connection for the same subject replaces the old one.

### How a game server verifies join tokens

A game server (dedicated, or the player host's process) holds the public key(s) of the online
service and verifies the token a joiner presents **against the certificate of the live TLS
connection**:

```rust
let verifier = TokenVerifier::new(
    VerifierConfig::default(),
    [TrustedKey::new("k1", "my-studio", public_key_bytes)?],
)?;
// In the endpoint's authorize callback (or on the first message), with the peer's leaf DER:
verifier.verify_join(&token, "engine-game", session_id, current_epoch, leaf_der, now_unix)?;
// Err(WrongCertificate) | Err(Replayed) | Err(MissingScope /* wrong session or epoch */) | ...
```

`verify_join` requires audience, `JoinSession { session, epoch }` (exact epoch), the certificate
fingerprint, and consumes the nonce. A game server can equally reuse `SessionGate` with
`GateConfig { audience, single_use: true, .. }` and `Scope::JoinSession { .. }`. Because the token
names the **session and epoch**, a token minted for session A is useless at session B, and after a
host migration tokens of the previous epoch stop working at the new host. Replay protection is per
verifier instance; a fleet of game servers behind one name needs a shared nonce store or must accept
that each instance remembers its own.

Session IDs are drawn from the OS CSPRNG (uniform in `1..2^53`, collision-checked, never zero, exactly
representable as a JSON number), **not** counted from 1. A counter would restart at 1 with epoch 1
after a restart and in every sibling instance, so a join token from a previous run or another
instance sharing the signing key could name a session and epoch that exist again and admit a
non-member. With random IDs that coincidence is a 2^-53 event. As defence in depth the **game host
should also check that the token's subject is a current lobby member** (it receives `member_joined`
and `member_left` through the lobby connection of the host player, or from the operator's own
lobby feed for a dedicated server): the token proves "the service minted this for subject S, bound to
this certificate", the lobby membership proves "S is in this session now".

Where connect tokens come from: the reference server verifies tokens signed by its own key (and any
configured `verify_keys`). *Authenticating a player to get a connect token (passwords, platform
login) is the operator's account system.* `engine-online-server issue-token` mints one for a given
client certificate for development and operations; production deployments run an account service
that calls `TokenIssuer::issue` after real authentication.

## Sign-in, identities and sanctions

Without an `identity` section in the server configuration (and `OnlineService::with_accounts` in
code) only the token sign-in above exists. With it, guests and each provider are still **off**
until listed: `anonymous` defaults to `false` and `providers` to empty.

Transport admission is unchanged: every client still needs a TLS client certificate that the
server's `client_roots` admit. Sign-in decides *who the player is*, and returns a connect token bound
to that connection's certificate.

A peer that has not said `hello` may send `sign_in` with a credential. The answer is `signed_in`
(subject, token, expiry); the client then sends `hello` with that token
(`OnlineClient::sign_in`, `OnlineClient::hello`).

* **Guest.** `DeviceSecret::load_or_create(path)` generates 32 random bytes and keeps them on the
  device (mode 0600 on Unix). First creation requires hard-link support in the destination
  directory so concurrent creators can publish a complete file without overwriting a winner.
  The same secret names the same identity after client and server
  restarts. The server stores only its SHA-256. Whoever holds the file is that player.
* **Provider.** The server checks a compact JWT against locally configured keys. It fetches
  nothing from the network. To rotate keys, edit the configuration and restart the server. `custom`
  providers (your account backend) sign with `HS256` or `EdDSA`. For `HS256`, the server removes
  one optional final LF (`\n`) or CRLF (`\r\n`) from `secret_file`. The remaining bytes, including
  spaces and tabs, are the key and must total at least 32 bytes. If the key itself ends in a line
  break, append one more CRLF to the file to preserve it. `openid` providers sign with `RS256`,
  `ES256` or `EdDSA` (copy `n`/`e` or `x`/`y` from the provider's JWKS document).
  The server requires `iss`, `aud`, `sub` and `exp`, honours `nbf` and allows 60 s of clock skew.
  The configured key determines the algorithm.

A subject looks like `guest-<32 hex>` or `<provider>-<32 hex>` and is derived from the credential
with a key kept in the identity file, so it reveals neither the secret nor the provider's user id.

**Limits.** Each network address (each /64 for IPv6) may make `attempts_per_address` sign-in or deletion
attempts per `attempt_window_secs` (default 10 per 60 s). Peers whose transport reports no address
share one allowance. When all 4,096 address windows are active, new addresses must wait for
a window to expire. The store holds up to `max_identities` records. File-backed stores also stop
creating identities at 174,760 records to reserve space within the 64 MiB snapshot limit.
Disconnected guests expire
after `guest_idle_expiry_secs` (default 90 days). Until a new guest completes its first successful
`hello`, this period is capped at `token_ttl_secs` (default one hour) since the last sign-in.
The server checks expiry periodically and before refusing a new identity at capacity. The pending
state survives a restart. Records from older files without that state keep the normal idle period.
Endpoint wrappers must forward
`MessageEndpoint::peer_address` (`ConditionedEndpoint` and `AnyEndpoint` do).

**Account deletion.** `delete_account` names a subject and carries that identity's own credential,
before or after `hello`. It removes the stored identity and player data
(`PlayerDirectory::forget`) and disconnects the player. If the identity file cannot be saved, the
server returns `internal` and keeps the account and player data so the client can retry.
Sanctions stay, and because the subject derives from the credential they apply again if the same
credential signs in anew. Deleting and recreating an account also leaves its current join-code
failure window in effect.

A custom directory must return true from `PlayerDirectory::supports_deletion` and remove player
data synchronously in `forget`. Otherwise the service refuses deletion with `unsupported`.
The built-in directory implements both methods.

Use unique provider names and separate destinations for `identity_file` and `sanctions_file`.
The configuration loader and `Accounts::open` reject overlapping stores before writing.
When either file is new, use names that differ by more than letter case in the same directory.
This portability check applies even on case-sensitive volumes. Each JSON snapshot must fit in
64 MiB. A failed replacement preserves the previous file. Sanctions take effect only after
successful publication. An existing empty sanctions file is invalid. A failed refresh keeps
the last valid sanctions and increments `store_failures`.

### Bans and restrictions

A **ban** refuses sign-in and `hello` with the reason (and end time) and disconnects a connected
player. A **restriction** leaves sign-in working but refuses matchmaking and creating or joining
lobbies and removes a queued ticket. Both have a reason and an optional expiry, and live in
`sanctions_file`, which only the operator's commands write and the running server re-reads. No
client request can create, list or lift one. Run one command at a time.

```text
engine-online-server ban       --config server.json --subject <subject> --reason <text> [--duration <secs>]
engine-online-server restrict  --config server.json --subject <subject> --reason <text> [--duration <secs>]
engine-online-server sanctions --config server.json
engine-online-server lift      --config server.json --subject <subject> [--kind ban|restrict]
```

**Bans on anonymous identities are evadable**: a player who deletes the device secret (or reinstalls)
gets a new guest identity. The per-address limit and the identity cap slow this down but do not stop
it. Require a provider account where a ban has to hold.

## Lobby and session browser

`Lobby` is keyed by transport peer; the caller supplies the authenticated subject. Rules:

| Operation | Rule |
| --- | --- |
| `create_session` | caller becomes host (epoch 1); `capacity` 1..=`max_capacity` (32); name, mode, attribute bounds; optional private (high-entropy join code) |
| `list_sessions` | **public sessions only**, ascending id, cursor paging (`after`, `limit` ≤ 25), filters: mode, exact attribute match (≤ 4), `has_space`, name prefix |
| `join_session` | by id (public only) or by private join code; duplicate subject, duplicate membership and a full session are refused; a private session addressed by id answers exactly like a missing one |
| `leave_session`, `set_ready`, `set_candidates` | members only; changes are broadcast to the other members |
| `kick`, `set_attributes`, `upload_migration_state`, `rotate_code` | **host only** and the request must carry the session's current `epoch`; a kick is sticky (below) |
| `request_join_token` | members only; fresh cert-bound token for the current epoch |
| `request_relay_token { session_id, peer }` | members only, `peer` must be another member; pair-scoped relay credential ([below](#relay-credentials-and-nat-introductions)) |
| `request_peer_intro { session_id, peer }` | members only; the peer's candidates plus the pair's punch secret |
| `set_game_identity { session_id, cert_sha256 }` | members only, own identity; the fingerprint joiners pin when this member is host |

Join codes are 16 characters from a 32-letter alphabet (80 bits from the OS RNG) and stop working
`join_code_ttl_ms` (default 24 h) after they were issued or rotated (error `expired`; the host can
rotate). Lookup compares
the supplied code with *every* private session's code in constant time (no early exit), only the
host sees the code, and guessing is throttled **per authenticated subject**: 5 failed guesses per
minute (configurable) lock that subject out of joins-by-code *before* any comparison, with
disconnect at twice the limit. The failure window belongs to the subject, not to the connection, and
lives in a bounded table (`max_tracked_guessers`, default 4 096; expired windows are dropped first,
then the oldest), so reconnecting does not reset the allowance, while a subject with no recent
failures is never affected by anybody else's guessing. The old server-wide limit (100 failures per
minute) is now **telemetry only**: reaching `join_code_failures_global` increments the
`join_code_alarms` counter and blocks nobody. It added no protection (80-bit codes cannot be
guessed at 5 attempts per minute per account) and gave any single account a way to deny every
private-code join. Failed guesses are counted in `join_code_failures`.

**Kicks are sticky and codes rotate.** `kick` adds the subject to the session's kicked list (bounded
by `max_kicked_per_session`, default 64; past the bound the *oldest* ban is forgotten) and `join`
refuses a kicked subject with `forbidden`, for as long as the session exists. A kick also rotates a
private session's join code (the kicked member may have known it) and tells the host the new one
(`code_changed`). Every host change rotates the code too (the deposed host and anyone it shared the
code with lose it; the new host receives the new code in `host_changed`), and the host can rotate
on demand with `rotate_code` (`code_rotated`).

Session names, attribute values and player names reject control characters **and invisible Unicode
format characters**: bidirectional embeddings, overrides, isolates and marks (U+202A..U+202E,
U+2066..U+2069, U+200E/F, U+061C), zero-width characters and joiners (U+200B..U+200D, U+2060..U+2064,
U+FEFF), the soft hyphen, line and paragraph separators, interlinear annotation anchors and the tag
block. A name can no longer render as something else in a lobby UI. (This also rules out zero-width
joiner emoji sequences.)

Every session member can publish an opaque **connectivity candidates** blob (≤ 512 bytes). It is
stored per member, returned in session views, and broadcast on change; the NAT layer defines its
content. The lobby never interprets it and the consumer must treat it as hostile input (see
[residual risks](#threat-model-and-residual-risks)). The candidates blob is **not** secret: it goes
to every member. The secret that keys hole punching is delivered separately, to the pair only.

### Relay credentials and NAT introductions

**Pair introduction (`request_peer_intro`).** A member names another member and receives
`peer_intro { peer, candidates, punch_secret, controlling }`. The 32-byte `punch_secret` is
`HMAC-SHA256(server key, label || session || (subject, join order) of the earlier joiner || (subject,
join order) of the later joiner)`, with a server key generated at start-up. It is therefore the same
for both members of the pair (each obtains it by asking), different for every other pair (a third
member can only ever ask for pairs that include itself), fresh after a leave and rejoin, never
broadcast, and not derivable by clients. Feed it to `engine_net_nat::PunchSecret::from_bytes`.
`controlling` tells you which `PunchRole` to take; the two sides always get opposite values (the host
is controlled, otherwise the later joiner controls). The secret travels in the response over the
authenticated, encrypted lobby connection, so it inherits that connection's confidentiality; its
`Debug` output is redacted everywhere (`Blob` prints a length, `PairIntro` omits it).

**Relay credentials (`request_relay_token`).** The request names the other member of the pair. The
credential carries `Scope::Relay { session, channel, party }` for the relay audience:

* `channel` = `SHA-256("engine-online/relay-channel/v1" || session || lower subject || higher
  subject)` truncated to 16 bytes (subjects sorted by their bytes), so both members derive the same
  channel and nobody else can name it;
* `party` = `A` for the lower subject, `B` for the higher one, so each member of a pair can take only
  its own slot;
* lifetime `relay_token_ttl_secs` (default 3 600 s) and it is the **hard end of the relay
  allocation** (the relay's grant deadline), so make it cover a match and request a new credential
  before it ends.

The relay accepts these through `engine_online::relay::relay_authorizer(verifier, "engine-relay")`
(or `relay_authorizer_with_clock` for tests), which plugs straight into
`engine_net_nat::RelayServer::new`: it verifies signature, issuer, audience, expiry and the `Relay`
scope, and returns that credential's channel and party with `max_lifetime` equal to the time left.

*Relay credentials are bearer credentials.* A relay sees no TLS certificate, so it cannot check the
certificate binding that join tokens enforce and (since an allocate request is retransmitted) it
cannot consume a nonce. Whoever holds the credential bytes can occupy that one slot of that one
channel until it expires. The exposure is bounded by (1) the expiry, (2) the relay's
return-routability cookie (the allocation binds to an address the holder can receive on), (3) the
pair scoping above (a stolen credential names one slot of one pair, never a session-wide pool), and
(4) the fact that a squatted slot is a denial of service, not interception: the relayed QUIC session
still needs mutual TLS with the expected certificates end to end. Treat the credential like a
password for its lifetime and keep the lifetime short.

### Pinning the host's game server

A joiner needs to know *which certificate* the host's game server presents. Each member registers
the SHA-256 of the certificate its game server would present if it were host (`set_game_identity`,
own identity only). The service exposes only the **current host's** fingerprint: in the session view
(`host_fingerprint`, in `created`, `joined`, `match_found`), in `host_changed` (the new host's), and
as `host_identity_changed` when the current host registers a new one. A member can therefore only
ever vouch for itself, and a fingerprint registered by a non-host is revealed only if that member is
elected.

The joiner pins it with `engine_online::pin`:

```rust
let pin = engine_online::pin::fingerprint_from_bytes(&view.host_fingerprint.ok_or("host has not registered")?.0)
    .ok_or("malformed fingerprint")?;
let tls = engine_online::pin::pinned_client_config(pin, my_chain, my_key)?; // TLS 1.3, client certificate
let security = engine_net_quic::QuicClientSecurity::from_rustls_config(tls, "game-host")?;
// or engine_network::ClientSecurity::from_rustls_config(tls, "game-host")? for the TCP transport
```

`HostCertPin` is a rustls `ServerCertVerifier` that accepts exactly one leaf certificate (SHA-256
compared in constant time) and still verifies the handshake signature against that certificate's key,
so a self-signed game-server certificate is fine: no CA, hostname or validity period is checked, the
lobby vouches for the key. The server name only feeds SNI. A joiner must re-pin after
`host_changed`/`host_identity_changed`. Without a registered fingerprint (`host_fingerprint` is
`None`) the joiner has nothing to pin and must not fall back to trusting any certificate.

Per-peer protections: a token bucket (default 20 requests/s, burst 40; rate-limited requests get
an error, persistent abuse of 200 violations disconnects), at most `max_memberships_per_peer` (1)
sessions, at most `max_sessions` (1024) sessions in total, 8 malformed messages before disconnect,
at most `max_peers` (1024) tracked peers.

A successful `create_session` / `join_session` reply carries a **join token** for the configured
game audience: `JoinSession { session, epoch }`, bound to the caller's certificate, valid
`join_token_ttl_secs` (default 120 s).

## Joining, member data, chat, LAN and regions

**One call from a join code to a game link.** `lobby::connect::join_by_code` joins, asks for a relay
credential for the host, allocates on the relay and returns a connected `QuicClient`; every lane,
including `Lane::VOICE` for session voice, then runs over it. Unknown and expired codes come back as
`ConnectError::Refused` with `not_found` and `expired`; guesses are throttled as above. The host, on
`member_joined`, sends `request_relay_token` for the new member and passes the token to
`lobby::connect::relay_socket` and the socket to `QuicServer::with_socket`. The relay is the one of
the session attribute `region`, else the only configured one. With several relays the host must set
the `region` attribute (or the server set it) to the relay it allocates on; without it `join_by_code`
fails with `NoRelay` instead of guessing a relay the host may not use.

**Join failure and recovery.** Both `join_by_code` and `quick_join` check for a kick or a
newer host epoch after `joined`, including events in the same batch. A kick returns `forbidden`
and already releases the slot. A host change returns `stale_epoch`. The client preserves the
notification for the caller. After a failed setup or timeout with a possible membership,
the helper queues `cancel_join` for the specific join request,
even if `joined` is still in flight. The ordered connection delivers this before a retry. The
server releases only the matching latest join on this connection. If queuing fails,
`ConnectError::CleanupRequired` includes the original request ID and any known session ID.
Poll the client and retry `ClientBody::CancelJoin { request_id }` before joining again, or
disconnect to release all memberships on that connection. Treat a delayed `joined` reply
with that request ID as part of the failed attempt.

On success, consume `RelayedSession::initial_game_events` before polling the game link and read
the online notifications in `RelayedSession::notifications`. A disconnect in the handshake batch
fails the call. Unrelated replies remain available from `OnlineClient::poll`. Quick join and
failed calls also leave notifications there. Drain deferred events before starting more joins.

**Quick join.** `lobby::connect::quick_join` (sans-IO: `lobby::quickjoin::QuickJoin`) lists public
sessions with space and tries the next one if a session fills up, disappears or has removed the
player. A ban or restriction ends the attempt. Private sessions are never listed or joinable by id,
so only their code gets in. The helper uses pages of at most 25 entries, respecting the client's
`max_list_page`. Use `QuickJoin::with_limits` for the same behavior with custom limits offline.

**Member data.** `set_member_attributes` replaces your own attributes (`player` must be you), at most
`max_member_attribute_bytes` (128) in total. Version 2 members receive `member_attributes`.
Later version 2 joiners receive existing attributes right after `joined`.

**Chat** is off unless `chat_enabled`. `chat` goes to a lobby you are in or to a player who shares a
session with you; the server sets `from`, and a request that tries to is `bad_request`. Text is at
most `max_chat_bytes` (else `too_large`) without control or invisible characters, and rate limited
(2/s, burst 5). `set_muted` stops one player's messages to you for this connection. Nothing is
stored or moderated.

**LAN discovery** is off unless `lan_advertising`. `lobby::discovery::LanResponder` answers probes of
exactly 256 bytes with a shorter reply, only for private, link-local or loopback sources inside the
given subnet, with a TTL of 1 and per-source rate limits. At 1,024 sources, the responder reclaims
entries whose allowances have fully refilled. If all entries are still active it silently drops
probes from new sources. Replies are unauthenticated, so verify a host when connecting.

**Region probes.** `lobby::regions::RegionProbe` measures the round trip to each region's relay and
yields the `latencies` of a ticket; `select_region` picks the lowest acceptable one, as matchmaking
does for the match's region. Use distinct region names and one address family per probe.
Retries reuse a transaction ID, so elapsed time starts at the first send.

## Matchmaking

A ticket carries player (the authenticated subject), mode, region, rating, party size, attributes
and optional latency measurements. A peer has at most one ticket. Modes are configured as
`ModeRules` (`team_count × team_size`, skill window, latency bound, attribute keys that must
match, hosting kind, timeout).

* **Constraints**: same mode; a common region (each ticket accepts its own region plus any region
  whose measured latency is ≤ `max_latency_ms`); equal values for the mode's `must_match`
  attributes; party sizes that pack into teams. Of the regions common to a match, the one with the
  lowest worst-case latency is chosen (ties: smallest name).
* **Skill window** for an anchor ticket after waiting *w* ms:
  `min(max_window, base_window + widen_per_second × ⌊w/1000⌋)`.
* **`tick(now)`** is deterministic: per mode, tickets are visited oldest first (ties by id); each
  unmatched ticket is the *anchor* of one attempt; candidates inside the anchor's window are added
  closest-rating-first while a common region survives and the teams still pack; a match forms only
  when every team is exactly full. Teams are balanced greedily by total rating. At most
  `max_anchors_per_tick` (256) anchors are examined per mode per pass, and passes run at most
  every `match_interval_ms` (1 s), which bounds the cost of a pass.
* Tickets can be cancelled (owner only), expire after `max_wait_ms` (`ticket_expired`), and are
  dropped when the peer disconnects or enters a lobby session (`ticket_expired`, reason
  `joined a session`). Queue sizes are bounded (`max_tickets` 4096,
  `max_tickets_per_mode` 1024).
* A match creates a private lobby session (teams recorded per member), and each member receives
  `match_found` with the session and its own join token. `Hosting::Dedicated` sessions have no
  player host (and no host migration); `Hosting::Player` picks the lowest-RTT member as host.
* The **rating is a client claim** unless the service has a `PlayerDirectory` that knows the
  subject, in which case the directory's value replaces it. `party_size > 1` means local players
  sharing one connection (split-screen guests); remote parties are lobby sessions, and the
  matchmaker does not yet take a whole session as one ticket.

### Measured match quality (seeded population)

`cargo test -p engine-online --lib matchmaking -- --nocapture` simulates 1800 players arriving over
600 s (3/s, rating ≈ N(1500, 283), 1 v 1, ticks every second, 60 s timeout; seed `0xC0FFEE`):

| Wait before match | Widening 25/s: matches, mean / max spread | Fixed window ±50: matches, mean / max spread |
| --- | --- | --- |
| < 1 s | 89, 25.8 / 50 | 65, 27.8 / 50 |
| 1–5 s | 735, 52.1 / 149 | 520, 23.8 / 50 |
| 5–10 s | 66, 108.7 / 273 | 197, 23.9 / 50 |
| 10–20 s | 9, 250.4 / 349 | 80, 26.9 / 50 |
| > 20 s | 1, 852 / 852 | 29, 26.0 / 45 |
| matched / timed out | **1800 / 0** | 1782 / 18 |

Widening trades quality for wait: the mean rating spread rises from 26 (instant matches) to 250
(10–20 s) and every match stays within `base + widen × wait` (asserted), while no one times out;
the fixed window keeps spreads ≤ 50 but 18 players (the rating tails) never match.

## Host migration

For `Hosting::Player` sessions the lobby tracks `host` and `epoch` (starts at 1).

1. **Trigger**: the host leaves, disconnects, or an operator calls `force_migrate` (for example for
   an unresponsive host that is still connected).
2. **Election** (`elect_host`, deterministic, independent of order): lowest RTT, then earliest join,
   then lowest peer ID. RTT is the round trip between the member and the *online service*, measured
   by the transport (`OnlineServer` copies `LinkStats::rtt_ms` into the service every 500 ms, only
   when it is above zero); clients cannot report their own RTT, so a member cannot win the election
   by lying. Unmeasured members rank after measured ones. **Only the QUIC transport measures an RTT.**
   The TCP transport reports `rtt_ms = 0`, which is treated as "unmeasured", so over TCP every member
   is unmeasured and the election falls back to join order (then peer ID). For a forced migration the
   outgoing host is excluded.
3. **Fencing**: `epoch` increments by one. Host-only requests must carry the current epoch;
   a deposed host's requests fail with `stale_epoch` (checked before the role check, so it learns
   why), and with the new epoch they fail with `forbidden`. Join tokens carry the epoch, so a
   game server running epoch *n* rejects tokens minted for another epoch.
4. **Notification**: every member receives `host_changed { epoch, host, you_are_host, candidates,
   host_fingerprint, join_token }`; the `join_token` is a fresh epoch-bound token for that member and
   `host_fingerprint` is the new host's registered game-certificate fingerprint to pin. The join code
   of a private session is **rotated** at every host change; the new host receives the new code and
   the migrated state, so the deposed host's copy is dead.
5. **State hook**: the host uploads bounded opaque state (`upload_migration_state`, ≤ 32 KiB,
   current epoch, host only). The `MigrationState` trait (`accept`, `restore`, `discard`; default
   `InMemoryMigrationState`) decides what is kept and what the new host receives. Implement it to
   validate against your own schema or persist elsewhere. The bytes originate from a possibly
   malicious former host: the new host must parse them defensively.

## Wire protocol (`protocol` module)

**Upgrade servers first.** The new client sends version 2. Old servers refuse it. Upgraded
servers also accept the original version 1 token-only protocol. The first supported version
selects the vocabulary for the connection. Changing version or using an unsupported version
closes it. Reconnect to change versions. The signed token format is unchanged.

Version 2 adds `sign_in`, `delete_account`, `set_member_attributes`, `chat`, `set_muted` and
`cancel_join`. Version 1 peers never receive `signed_in`, `account_deleted`, `member_attributes`,
`chat`, `expired` or `too_large`. They see `not_found` for expired codes. Clients using the
experimental account or chat features under version 1 must upgrade to version 2.

One JSON document per `Lane::SESSION` payload, `Delivery::ReliableOrdered`, at most
`max_message_bytes` (64 KiB) in either direction:

```text
{"v":2,"id":7,"body":{"type":"create_session","name":"Friday","mode":"duel","capacity":4,"private":true}}
{"v":2,"id":7,"body":{"type":"session_created","session":{...},"join_token":"<base64url>"}}
{"v":2,"id":0,"body":{"type":"host_changed","session_id":3,"epoch":2,...}}        // notification: id 0
```

JSON was chosen over a bespoke binary format because this is low-rate control traffic that must be
inspectable and easy to implement in other languages. Strictness comes from the schema: serde
`deny_unknown_fields` on every type rejects unknown and duplicate fields, wrong types, unknown
variants and trailing data; the size is capped *before* parsing; `serde_json` bounds nesting depth
(a 50 000-deep input is rejected without stack overflow); and every decoded field is re-validated
(`ClientBody::validate`) before any state changes. Blobs (tokens, candidates, state) are base64url
without padding. A worst-case full session view and host-change notification are tested to fit the
limit, and `OnlineLimits::validate` re-checks that for custom limits.

Requests: `hello`, `create_session`, `list_sessions`, `join_session`, `leave_session`, `set_ready`,
`kick`, `set_attributes`, `set_candidates`, `request_join_token`, `request_relay_token`,
`rotate_code`, `set_game_identity`, `request_peer_intro`, `upload_migration_state`,
`enqueue_ticket`, `cancel_ticket`. Responses echo the request `id` (`hello_ok`, `session_created`,
`session_list`, `joined`, `left`, `token`, `code_rotated`, `peer_intro`, `ticket_queued`,
`ticket_cancelled`, `ack`, `error`). Notifications: `member_joined`, `member_left`, `member_ready`,
`member_candidates`, `attributes_changed`, `host_changed`, `host_identity_changed`, `code_changed`,
`kicked`, `match_found`, `ticket_expired`. Error codes: `bad_request`, `unauthorized`, `forbidden`, `not_found`, `full`,
`rate_limited`, `limit_exceeded`, `conflict`, `stale_epoch`, `unsupported`, `internal`. Errors
for requests that parsed echo the `id`; unparseable messages are answered with id 0.

## Native API

```rust
// server side (any MessageEndpoint)
let service = OnlineService::new(ServiceConfig::default(), issuer, Arc::new(verifier))?
    .with_directory(Box::new(my_directory))          // ratings / bans
    .with_migration_state(Box::new(my_state_hook));  // optional
let mut server = OnlineServer::new(endpoint, service, binding);
server.poll()?;                                       // call every few ms

// client side
let mut client = OnlineClient::new(quic_or_tcp_client, OnlineLimits::default())?;
let hello = client.hello(&connect_token)?;            // request id
let create = client.request(ClientBody::CreateSession(spec))?;
for event in client.poll()? {                         // Connected / Response{id, body} / Notification(body)
    /* match on ClientEvent */
}
```

Custom transports and tests can call `OnlineService::on_connected`, `on_message`,
`on_disconnected`, `tick` and `drain_actions` directly. With file storage, a call can read
sanctions or synchronously save identities. `OnlineServer::poll` shares one sanctions refresh
across its transport batch and tick. It allows one durable deletion attempt per batch. Retry
further `rate_limited` deletions on a later poll. A periodic identity save can also occur.
Run the driver off latency-sensitive threads when using file stores or blocking callbacks.

## Reference server (`engine-online-server`)

```text
engine-online-server run --config server.json [--exit-on-stdin-close]
engine-online-server generate-key --out signing.pem --key-id k1 --issuer my-studio
engine-online-server issue-token --config server.json --client-cert client.pem --subject alice [--ttl 3600]
```

`run` prints `engine-online-server listening <addr> transport=<quic|tcp> key_id=<id>` once bound.
It polls the transport with a 2 ms sleep when idle. `--exit-on-stdin-close` is an opt-in
graceful shutdown (every connection is closed); it is off by default because process supervisors
often start services with a closed stdin. Without it, stop the process with a signal (there is no
signal handler, which would need `unsafe` or an extra dependency).
`generate-key` writes a PEM PKCS#8 Ed25519 key (mode 0600 on Unix, refuses to overwrite) and prints
only the *public* key; `issue-token` prints a base64url connect token bound to the first
certificate in `--client-cert`.

### Config (JSON, unknown fields rejected, relative paths resolve against the file)

The optional sign-in section (everything in it defaults to off or to the limits above):

```json
"identity": {
  "identity_file": "identities.json",
  "sanctions_file": "sanctions.json",
  "anonymous": true,
  "providers": [
    {"name": "studio", "kind": "custom", "issuer": "studio-backend", "audience": "game",
     "keys": [{"alg": "HS256", "secret_file": "studio.secret"}]},
    {"name": "oidc", "kind": "openid", "issuer": "https://issuer.example", "audience": "client-id",
     "keys": [{"alg": "RS256", "kid": "k1", "n": "<base64url>", "e": "AQAB"}]}
  ],
  "max_identities": 100000,
  "guest_idle_expiry_secs": 7776000,
  "attempts_per_address": 10,
  "attempt_window_secs": 60,
  "token_ttl_secs": 3600
}
```

```json
{
  "listen": "127.0.0.1:0",
  "transport": "quic",
  "max_connections": 256,
  "tls": {
    "server_chain": "server.pem",
    "server_key": "server-key.pem",
    "client_roots": "client-roots.pem"
  },
  "tokens": {
    "signing_key": "signing.pem",
    "key_id": "k1",
    "issuer": "my-studio",
    "online_audience": "engine-online",
    "game_audience": "engine-game",
    "relay_audience": "engine-relay",
    "join_token_ttl_secs": 120,
    "relay_token_ttl_secs": 3600,
    "connect_token_single_use": true,
    "max_token_lifetime_secs": 86400,
    "clock_skew_secs": 30,
    "replay_cache_entries": 65536,
    "replay_per_fingerprint": 1024,
    "verify_keys": [{"key_id": "idp-1", "issuer": "my-idp", "public_key": "<32 bytes base64url>"}]
  },
  "limits": { "max_sessions": 1024, "requests_per_second": 20 },
  "modes": [{"name": "duel", "team_count": 2, "team_size": 1, "base_window": 50, "widen_per_second": 25}]
}
```

* `listen` defaults to `127.0.0.1:0` (loopback, OS-assigned port). Exposing the service is an
  explicit operator decision (`0.0.0.0:7777`, then open that UDP/TCP port in the firewall).
* `transport` is `quic` (UDP, mutual TLS 1.3, address-validated) or `tcp` (mutual TLS 1.3 over TCP).
* The three TLS entries are file paths (PEM or DER). On Unix the server refuses to start unless
  `server_key`, `signing_key` and each `secret_file` are accessible only by their owner.
  Protect command output too. `issue-token` prints the token, `generate-key` prints the key ID
  and public key, and `sanctions` lists operator records. Keep these outputs out of shared logs.
* `client_roots` decides who may even connect. Issue client certificates from your CA at
  enrollment, or pin each client's self-signed certificate as a root. The online token then decides
  what that certificate may do.
* `limits` overrides any field of `OnlineLimits`; `modes` replaces the default `duel` and `coop4`.

### Deployment notes

* Run behind a process supervisor; bind to a specific address; one process serves one poll loop
  (single threaded), which bounds capacity to a few thousand control-plane clients.
* Protect `signing.pem` and `server-key.pem` (0600, dedicated user). Rotate the signing key by
  adding the new public key as a `verify_keys` entry on every verifier (including game servers),
  switching `signing_key`/`key_id`, and removing the old key after the longest token lifetime.
* Distribute the public key printed by `generate-key` to game servers and relays; they never need
  the private key.
* The replay cache lives in memory; restarting the server forgets consumed connect-token nonces
  (tokens remain certificate-bound and expire).

## Threat model and residual risks

Trust boundaries: the network and every client are untrusted; operator configuration, the token
signing key and the CA that issues client certificates are trusted.

| Threat | Mitigation |
| --- | --- |
| Token theft / replay on another connection | token bound to the leaf certificate fingerprint (constant-time compare) and single-use nonces; TLS 1.3 client-certificate proof of possession; resumption and 0-RTT are disabled by the transport |
| Forged / tampered / downgraded tokens | Ed25519 signature over a domain-separated canonical encoding; version byte; per-key issuer pinning; every byte flip and truncation of a token is rejected (tested) |
| Expired / future / over-long tokens | validity window with bounded skew, verifier-side maximum lifetime |
| Unauthenticated resource use | transport-level handshake caps; `auth_timeout_ms`; one failure disconnects; unauthenticated peers get no lobby state |
| Oversized, malformed, deeply nested messages | size cap before parse, strict schema, depth limit, field bounds, strike counter; seeded fuzzing (20 000 hostile payloads, 12 000 token mutations, 15 000 service operations, no panic, invariants intact) |
| Enumeration and guessing of private sessions | private sessions unlisted, by-id join indistinguishable from "missing", 80-bit constant-time-compared codes, a per-subject guess throttle that survives reconnects (the server-wide count is telemetry only, so one account cannot lock everyone out), codes rotated on kick, on host change and on request |
| Join token from a previous run or sibling instance admitting a non-member | random 53-bit session IDs from the OS CSPRNG (collision-checked), epoch- and certificate-bound tokens; game hosts should also check the token subject against lobby membership |
| Squatting a relay slot / reaching another pair's channel | pair-scoped relay credentials (channel from session + both subjects, party from subject order), short lifetime that is also the allocation's hard end, return-routability cookie at the relay |
| Interception of a hole-punch by a third member | per-pair punch secret derived under a server-only key and delivered only to the two members; probes are HMAC-authenticated with it |
| Impersonating the host's game server | host's certificate fingerprint registered with the lobby and pinned by joiners (`pin::pinned_client_config`) |
| Kicked member returning | sticky kicked list per session plus code rotation |
| One certificate exhausting the token replay cache | per-fingerprint share of the replay cache; global backstop fails closed |
| Privilege escalation inside a session | host-only operations check membership, epoch and role in that order; non-members see `not_found` |
| Stale / deposed host | epoch fencing in requests and in join tokens; host election cannot be influenced by client-reported RTT |
| Memory exhaustion | every table is bounded (sessions, members, attributes, candidates, migration state, tickets, replay cache, binding table, rate-limit state); slow consumers are disconnected rather than buffered |

Residual risks and limits:

* **Fleet-wide replay**: the nonce cache is local to one verifier process. A token can be replayed
  at a *different* game-server instance holding its own cache, but only by the holder of the
  certificate it is bound to. For the same reason, a certificate that exceeds its replay share
  can replay its own oldest tokens.
* **Relay credentials are bearer tokens** (see above): bounded by expiry, return routability and
  pair scoping; a stolen credential can deny a slot, not read traffic.
* **The kicked list and the guess table are bounded**: past `max_kicked_per_session` the oldest ban
  is forgotten (a griefer with that many throwaway accounts can un-ban the first one; private
  sessions rotate their code on every kick, which still locks it out), and past
  `max_tracked_guessers` the oldest guess window is evicted (an attacker cycling through that many
  accounts can reset another guesser's history, at one account per eviction).
* **Fingerprints are self-asserted by members**: the service relays what a member registered. Joiners
  only ever see the *current host's* value and trust the lobby for it; a compromised host account
  can register any fingerprint it controls the key for, which is exactly the host's own identity.
* **Clock dependence**: token validity uses wall-clock seconds; skew (default 30 s) is accepted on
  both ends, so a token can be used up to 30 s after expiry. A clock set before 1970 makes every
  token invalid (fail closed).
* **A deposed host process is not killed**: fencing makes it unable to alter the lobby or admit
  players holding new-epoch tokens, but a malicious former host can keep serving players who still
  connect to it, and the state it uploaded is attacker-controlled input for the new host.
* **Connectivity candidates are attacker-controlled**: an authenticated member can publish
  arbitrary addresses. The NAT layer must validate them, rate-limit probing, and never send
  amplified traffic to unverified addresses (reflection).
* **Broadcast amplification**: one candidate or attribute update fans out to up to 31 members;
  the per-peer request rate bounds the factor but a coordinated group of authenticated peers can
  still generate inbound-to-outbound traffic ~30:1.
* **Capacity exhaustion by authenticated peers**: a certificate holder can occupy
  `max_memberships_per_peer` sessions and tickets; `max_sessions` can be filled by roughly that many
  certificate holders. The certificate issuance policy is the control.
* **Ratings are claims** without a `PlayerDirectory`; matchmaking quality can be gamed by clients.
  Parties are local only (see above).
* **No persistence**: sessions, tickets, bans and ratings live in memory behind traits; a restart
  drops them (clients reconnect and re-enter).
* **Single-threaded server**: JSON parsing of 64 KiB messages at the permitted rates is the main
  CPU cost; size the instance, or run several instances per region, accordingly.
* **Memory wiping is best effort**: key buffers loaded or generated by this crate are zeroized on
  drop, but `ring` keeps its own copy of the key schedule and the OS may swap pages.
* **No signal handling** in the reference binary (see above).

## Verification

* Unit tests in every module (tokens, binding, gate, lobby, matchmaking, migration, protocol,
  limits, config, PEM).
* `tests/service.rs`: deterministic behaviour of the whole service (auth failures, deadline,
  replay, rate limits, join-code lockout across reconnects, capacity, matchmaking, pair-scoped relay
  tokens, pair introductions, host fingerprints, sticky kicks and code rotation, random session IDs,
  migration, fencing).
* `tests/pin.rs`: a real loopback QUIC handshake where the joiner is pinned to the host's registered
  certificate fingerprint: the host connects, a same-name imposter and an unknown pin do not.
* `tests/relay.rs`: pair credentials through a real `RelayServer` over loopback UDP via
  `relay_authorizer` (allocate, pair, forward; third member and stolen credential refused; wrong
  audience, wrong kind and expired credentials refused).
* `tests/e2e.rs`: real loopback QUIC and TLS-over-TCP (`127.0.0.1:0`, synthetic in-memory
  identities): authenticate, create, browse, join by code, match, game-server verification,
  expired / wrong-audience / wrong-key / tampered / replayed / other-certificate tokens, abuse,
  host migration.
* `tests/binary.rs`: the `engine-online-server` process over QUIC and TCP, key and token
  generation, bad configuration, occupied listen addresses, active-client stdin-close shutdown,
  and restart with empty sessions and a fresh replay cache.
* `tests/fuzz.rs`: seeded fuzzing described above.

```text
cargo fmt --all --check
cargo clippy -p engine-online --all-targets --locked -- -D warnings
cargo test -p engine-online --locked
```
