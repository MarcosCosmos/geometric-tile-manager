use crate::query::{Query, QueryKinds};

pub trait ToVariantsQuery: Query {
    type Variants;
    fn variants(self) -> Self::Variants;
}

pub trait ToEnumQuery: Query {
    type Enum: Copy;
    fn wrap(self) -> <Self::Kinds as QueryKinds>::Query<Self::Enum>;
}
