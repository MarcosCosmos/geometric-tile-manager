use crate::key::Key;
use crate::query::ToQuery;

pub trait ToVariantsQuery: ToQuery {
    type Variants;
    fn variants(self) -> Self::Variants;
}

pub trait ToEnumQuery: ToQuery {
    type Enum: Key;
    fn wrap(self) -> Self::Query<Self::Enum>;
}