//! Strongly typed database ids.

use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub i64);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl From<i64> for $name {
            fn from(v: i64) -> Self {
                Self(v)
            }
        }
    };
}

id_type!(
    /// Id of a meeting.
    MeetingId
);
id_type!(
    /// Id of a history entry.
    HistoryId
);
id_type!(
    /// Id of a prompt.
    PromptId
);
id_type!(
    /// Id of a vocabulary entry.
    VocabId
);
id_type!(
    /// Id of a meeting segment.
    SegmentId
);
id_type!(
    /// Id of a meetings folder (a subject, a client…).
    FolderId
);
id_type!(
    /// Id of a moment marked important in a meeting.
    MarkId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_and_serde_are_transparent() {
        let id = MeetingId(42);
        assert_eq!(id.to_string(), "42");
        assert_eq!(serde_json::to_string(&id).unwrap(), "42");
        let back: MeetingId = serde_json::from_str("42").unwrap();
        assert_eq!(back, id);
    }

    #[test]
    fn ordering_and_hash() {
        assert!(HistoryId(1) < HistoryId(2));
        let set: std::collections::HashSet<_> = [PromptId(1), PromptId(1)].into();
        assert_eq!(set.len(), 1);
        assert_eq!(VocabId::from(3), VocabId(3));
        assert_eq!(SegmentId(7).to_string(), "7");
    }
}
