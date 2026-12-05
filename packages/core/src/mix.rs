use crate::key::Key;
use crate::query::ToQuery;

pub trait ToVariantsQuery: ToQuery {
    type Variants;
    fn to_variants(self) -> Self::Variants;
}

pub trait ToEnumQuery: ToQuery {
    type Enum: Key;
    fn to_enum(self) -> Self::Query<Self::Enum>;
}