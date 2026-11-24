//! The homes of a decision the app logs — directive B's audit table, `spec/12-decisions.md` §1.

/// One of §1's homes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Home {
    /// "is told what the app made of its answer; may act on it in the same conversation".
    ToolResult,
    /// "is told what is still wrong with the whole; may fix it".
    FinishAnswer,
    WalkBack,
}

impl Home {
    /// The home as §1 names it.
    pub fn label(self) -> &'static str {
        match self {
            Self::ToolResult => "tool result",
            Self::FinishAnswer => "`finish` answer",
            Self::WalkBack => "the walk-back",
        }
    }

    /// Whether the model may react to this in the same conversation.
    pub fn may_act_in_same_conversation(self) -> bool {
        matches!(self, Self::ToolResult | Self::FinishAnswer)
    }

    pub fn scope(self) -> &'static str {
        match self {
            Self::ToolResult => "one item",
            Self::FinishAnswer => "the whole answer",
            Self::WalkBack => "after the answer",
        }
    }
}

/// Whether a decision may live in the walk-back.
pub fn walk_back_admits(
    mechanical: bool,
    explainable_in_one_sentence: bool,
    visible_afterwards: bool,
) -> bool {
    mechanical && explainable_in_one_sentence && visible_afterwards
}

/// Whether a change made at this home reaches the model's ears.
pub fn change_is_announced(home: Home) -> bool {
    matches!(home, Home::ToolResult | Home::FinishAnswer)
}
