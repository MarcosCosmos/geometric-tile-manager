use crate::query::ToQuery;

pub trait ToVariantsQuery: ToQuery {
    type Variants;
    fn variants(self) -> Self::Variants;
}

pub trait ToEnumQuery: ToQuery {
    type Enum: Copy;
    fn wrap(self) -> Self::Query<Self::Enum>;
}
