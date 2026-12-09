use crate::query::Query;
use crate::ToQuery;

pub trait ToVariantsQuery: Query {
    type Variants;
    fn variants(self) -> Self::Variants;
}

pub trait ToEnumQuery: Query {
    type Enum: Copy;
    fn wrap(self) -> <Self::Graph as ToQuery>::Query<Self::Enum>;
}
