//! How an app that ended by itself is judged: closed by the user, or anything else.
/// An app that ended by itself, in an orderly way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Exit {
    /// With success: the user closed it.
    Closed,
    /// Only dx knows whether with success. A panic also removes the session manifest.
    Unconfirmed,
}

impl Exit {
    /// `None` for anything that is not certainly the user's own close, such as a crash, so
    /// that recovery stays the default. An orderly shutdown removes the session manifest.
    pub fn of(
        confirmed: bool,
        asked: bool,
        manifest: bool,
        succeeded: Option<bool>,
    ) -> Option<Self> {
        if !confirmed || asked || manifest {
            return None;
        }
        match succeeded {
            Some(true) => Some(Self::Closed),
            Some(false) => None,
            None => Some(Self::Unconfirmed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Exit;

    #[test]
    fn only_an_orderly_successful_exit_that_nobody_asked_for_is_the_users_close() {
        assert_eq!(Exit::of(true, false, false, Some(true)), Some(Exit::Closed));
        // dx started the app, so its log has the last word.
        assert_eq!(Exit::of(true, false, false, None), Some(Exit::Unconfirmed));
        for (confirmed, asked, manifest, succeeded, why) in [
            (
                true,
                false,
                false,
                Some(false),
                "a panic removes the manifest too",
            ),
            (
                true,
                false,
                true,
                Some(true),
                "the session was not shut down",
            ),
            (
                true,
                false,
                true,
                None,
                "a crash under dx leaves the manifest",
            ),
            (true, true, false, Some(true), "the runner closed it"),
            (true, true, false, None, "the runner closed it under dx"),
            (false, false, false, Some(true), "it ended during startup"),
        ] {
            assert_eq!(
                Exit::of(confirmed, asked, manifest, succeeded),
                None,
                "{why}"
            );
        }
    }
}
