pub use crate::area::AreaQuery;
pub use crate::caret::{CaretNavigationMut, CaretQuery};
pub use crate::command::transform::area::GapBoundedQuery;
pub use crate::command::{
    CommandExecutor,
    transform::{ShapeResolver, TransformQuery},
};
pub use crate::coord::{ClosestSideExt, CoordQuery};
pub use crate::integrity::Validate;
pub use crate::line::{LineNavigationMut, LineQuery};
pub use crate::links::LinksQuery;
pub use crate::navigation::IterableQuery;
pub use crate::navigation::Navigation;
pub use crate::navigation::NavigationMut;
pub use crate::query::Query;
pub use crate::query::QueryFactory;
pub use crate::query::SidedQuery;
pub use crate::query::{
    BoundedInformation, GroupQuery, GroupableQuery, KeyResolver,
};
pub use crate::surface::{DirectedInteriorQuery, InteriorQuery, SentinelQuery, SurfaceQuery};
pub use crate::wrap::{ToEnumQuery, ToVariantsQuery};
