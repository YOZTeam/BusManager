//! What a command answers: a message for the asking player and what their screen does next.

/// What the player's own screen does after a command (it is not part of the shared game).
#[derive(Clone, Debug, PartialEq)]
pub enum After {
    /// Select this bus (or none) in the depot.
    Select(Option<u32>),
    /// The parts order went through: empty the order list.
    PartsOrdered,
    /// The line was built: leave the line planner and forget the draft.
    LineCreated,
    /// A depot was built on the map: leave the placing mode and show the depot list.
    ExtBuilt,
    /// A depot's new name was applied: stop typing.
    ExtRenamed,
    /// A station was built (stop index): it joins the line being drawn.
    StationBuilt(usize),
    /// A stop's new name was applied: stop typing.
    StopRenamed,
    /// A station was demolished: close its card.
    StopDemolished,
}

#[derive(Default, Debug, PartialEq)]
pub struct Reply {
    /// Message for the player who sent the command (nothing = silent).
    pub say: Option<String>,
    pub after: Option<After>,
    /// The rules said no (nothing changed). Early `return`s are refusals; see [`Reply::refuse`].
    pub refused: bool,
}

impl Reply {
    pub fn say(text: impl Into<String>) -> Self {
        Self {
            say: Some(text.into()),
            after: None,
            refused: false,
        }
    }
    /// A refusal: the message says why, nothing in the world changed.
    pub fn refuse(text: impl Into<String>) -> Self {
        Self {
            refused: true,
            ..Self::say(text)
        }
    }
    pub fn silent() -> Self {
        Self::default()
    }
}
