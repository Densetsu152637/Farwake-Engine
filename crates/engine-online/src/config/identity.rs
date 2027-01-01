//! Fail configuration before either store can create a file at the other's destination.
use super::{IdentitySettings, OnlineError};
use crate::service::distinct_store_paths;
use std::collections::BTreeSet;

impl IdentitySettings {
    pub(super) fn validate(&self) -> Result<(), OnlineError> {
        let mut names = BTreeSet::new();
        if self
            .providers
            .iter()
            .any(|provider| !names.insert(&provider.name))
        {
            return Err(OnlineError::Config("duplicate provider name".into()));
        }
        match distinct_store_paths(&self.identity_file, &self.sanctions_file) {
            Ok(true) => Ok(()),
            Ok(false) => Err(OnlineError::Config(
                "identity_file and sanctions_file must be distinct".into(),
            )),
            Err(_) => Err(OnlineError::Config(
                "cannot verify identity_file and sanctions_file destinations".into(),
            )),
        }
    }
}
