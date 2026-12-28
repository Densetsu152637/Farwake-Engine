//! Sign-in and account deletion.
use super::Blob;
use serde::{Deserialize, Serialize};

/// Proof of an identity. The secret material travels in [`Blob`]s, which are never printed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum Credential {
    /// A guest: the secret generated and kept on the device.
    Guest {
        /// The device secret.
        secret: Blob,
    },
    /// A token of a configured identity provider.
    Provider {
        /// The provider's configured name.
        provider: String,
        /// The provider's signed token.
        token: Blob,
    },
}
