use crate::WelcomeDid;

/// How far it is with going away. Each step is told once, however often and from wherever it is asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Life {
    #[default]
    Lives,
    /// The last chapter is on.
    Ends,
    Leaves,
    Gone,
}

impl Life {
    pub fn is_here(self) -> bool {
        self < Self::Leaves
    }

    /// What is to be told now, in order: empty if it was already that far.
    pub fn go(&mut self, to: Self) -> impl Iterator<Item = WelcomeDid> + use<> {
        let was = std::mem::replace(self, to.max(*self));
        [(Self::Ends, WelcomeDid::Ending), (Self::Leaves, WelcomeDid::Leaving), (Self::Gone, WelcomeDid::Gone)]
            .into_iter()
            .filter(move |(step, _)| was < *step && *step <= to)
            .map(|(_, did)| did)
    }
}
