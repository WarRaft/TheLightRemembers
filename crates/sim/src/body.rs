//! Слоты тела: чем человек делает дело. Дела с разными слотами идут разом.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slots(u8);

impl Slots {
    pub const LEGS: Slots = Slots(1);
    pub const HANDS: Slots = Slots(2);
    pub const HEAD: Slots = Slots(4);
    pub const ALL: Slots = Slots(7);

    pub const fn and(self, other: Slots) -> Slots {
        Slots(self.0 | other.0)
    }

    pub const fn overlaps(self, other: Slots) -> bool {
        self.0 & other.0 != 0
    }
}
