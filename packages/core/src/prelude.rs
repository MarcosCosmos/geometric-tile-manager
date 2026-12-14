pub use crate::area::AreaQuery;
pub use crate::caret::{CaretNavigationMut, CaretQuery};
pub use crate::command::transform::area::GapBoundedQuery;
pub use crate::command::{
    CommandExecutor,
    transform::{ShapeResolver, TransformQuery},
};
pub use crate::coord::{ClosestSideExt, CoordQuery};
pub use crate::line::{LineNavigationMut, LineQuery};
pub use crate::links::LinksQuery;
pub use crate::navigation::IterableQuery;
pub use crate::navigation::Navigation;
pub use crate::navigation::NavigationMut;
pub use crate::query::Query;
pub use crate::query::QueryFactory;
pub use crate::query::SidedQuery;
pub use crate::query::UncheckedQueryFactory;
pub use crate::query::{
    BoundedQuery, GroupQuery, GroupableQuery, KeyResolver, StandardizableQuery,
};
pub use crate::surface::{InteriorQuery, SentinelQuery, SurfaceQuery};
pub use crate::wrap::{ToEnumQuery, ToVariantsQuery};
