use crate::{Graph, Node, Qry};
use crate::query::{Query, QueryFactory};

pub trait ToVariantsQuery: Query {
    type Variants;
    fn variants(self) -> Self::Variants;
}

pub trait ToEnumQuery: Query {
    type Enum: Copy;
    fn wrap(self) -> <Self::Context as QueryFactory>::Query<Self::Enum>;
}