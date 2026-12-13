use crate::query::{Query, UncheckedQueryFactory};

pub trait ToVariantsQuery: Query {
    type Variants;
    fn variants(self) -> Self::Variants;
}

pub trait ToEnumQuery: Query {
    type Enum: Copy;
    fn wrap(self) -> <Self::Graph as UncheckedQueryFactory>::Query<Self::Enum>;
}
