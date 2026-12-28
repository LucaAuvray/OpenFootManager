use serde::{Deserialize, Serialize};

/// Typed `u32` ids, equal to the row index in their table. Rows are never deleted.
macro_rules! define_id {
    ($($name:ident),* $(,)?) => {$(
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub struct $name(pub u32);

        impl $name {
            pub const fn index(self) -> usize {
                self.0 as usize
            }

            pub fn from_index(i: usize) -> $name {
                $name(u32::try_from(i).expect(concat!(stringify!($name), " overflows u32")))
            }
        }
    )*};
}

define_id!(
    NameId,
    NationId,
    CityId,
    StadiumId,
    ClubId,
    TeamId,
    CompetitionId,
    PersonId,
    ContractId,
    SeasonId,
    EditionId,
    EntryId,
    FixtureId,
    OutcomeId,
    PlayerSeasonId,
    AccountId,
);
