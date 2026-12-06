use crate::geometry::{AxisBounds, LineBounds, Sign};
use crate::graph::Graph;

use std::cmp::Ordering;
use std::fmt::{Debug, Display, Formatter};
use std::ops::{Deref, DerefMut, Not};
use crate::InteriorQuery;

// todo: consider moving to_normalized entirely into utils e.g. as the replacement for desugaring.
/// Implementation details for normalization and validation to ensure that keys are safe to query.
/// Warning: these methods may panic for outer keys e.g. Caret<Tile> whose inner keys are invalid.
/// In general, this trait only normalizes or validates the key against requirements specific to the outermost type.
/// [`QueryResolver`]s are the correct way to process untrusted keys, as they responsible for composing whole key standardization. 
pub trait StandardizableQuery: Sized {
    type Error;
    fn to_normalized(self) -> Self {
        self
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        Ok(self)
    }
}

// todo: add serialisation requirement to output the results once other testing has started.
pub trait ToQuery: Copy {
    type Graph;
    type Query<K>: Query<K> where K: Copy;
    fn to<K>(self, key: K) -> Self::Query<K> where K: Copy;
    fn graph(&self) -> Self::Graph;
}

pub trait Query<K>: Deref<Target = K> + Copy
where
    K: Copy,
{
}

pub trait BoundedQuery<B> {
    fn bounds(&self) -> B;
}

pub trait GapBoundedQuery<B> {
    fn gapped_bounds(&self) -> B;
}

impl<'a, K> GapBoundedQuery<AxisBounds> for Qry<'a, K>
where Self: BoundedQuery<LineBounds> + ToQuery<Graph = &'a Graph> + InteriorQuery,
{
    fn gapped_bounds(&self) -> AxisBounds {
        let mut result = self.bounds().axis_bounds;
        for sign in Sign::ALL {
            let surface = *self.to_surface();
            result[sign] += sign * self.graph().gaps[surface.as_ref()];
        }
        result
    }
}

pub trait GroupInformation {
    fn is_connected(&self) -> bool;
}

pub trait GroupQuery: ToQuery {
    type Component: Copy;
    /// Some group queries (i.e. area, line) are re-representations of a singular, but not always.
    /// This returns false if self is not actually singular, rather than an error.
    fn to_singular(self) -> Option<Self::Query<Self::Component>>;
}

pub trait GroupableQuery: ToQuery {
    type Group: Copy;
    fn to_group(self) -> Self::Query<Self::Group>;
}

pub trait Navigation: Deref<Target: Copy> {
    type Direction: Copy + Not<Output = Self::Direction>;

    fn peek(&self, direction: Self::Direction) -> Option<Self::Target>;
}

pub trait NavigationMut: Navigation {
    fn next(&mut self, direction: Self::Direction) -> Option<&mut Self>;
    fn set_target(&mut self, target: Self::Target);
}

/// A transparent wrapper struct containing a key and a context that facilitates a (pure) functional query language for describing the graph.
/// There are 4 main motivations for this architecture:
/// 1. It lends itself to both serialization and borrow-checker-friendly code, since the graph `&` can be dropped freely.
/// 2. It facilitates an implementation validation and dry-runs of commands that is fully unified with the actual manipulation logic.
/// 3. It insulates the notional representation of the Graph from the implementation details of how it is stored.
/// 2. It minimizes the core logic changes required for incremental feature build-out, as many features can be described in terms of a functional composition of more instrinsic/canonical features.
///
/// The general idea is to key type `K: Key`  is a POD struct with no natural member methods (they may implement traits like from/into/deref for coercive purposes, etc, as long as they don't conflict with Query<K>).
/// The actual details related to the keyed element are instead implemented on the Query wrapper:
/// - Each key `K` should correspond to some serializable struct (`XInformation`) which describes the data about that element.
/// - Implement, for `Query<K>`, an `XProvider` trait which constructs each of the `XInformation` fields on the fly, via a method of the form `field_name(&self)`.
/// - Optionally implement, for `Query<K>`, some `XQuery` trait providing utility methods for arriving at some related query: `into_y(self, args) -> YQuery`. Collectively, these XQuery traits are induce a domain-specific query language for navigating the graph.
///   - By convention, From/Into should be implemented instead of into_y when there are 0 args, since y is generally always going to relate to some concrete key type.
///   - Note: in principle, `Query<K>` should also mirror all `(Try)From/Into` traits of K that exist, mainly for convenience. A query_impl macro is provided for this, but it is not a procedural macro (yet).
/// - `GraphQuery` implements Deref<K> and DerefMut, rather than exposing the key directly, so that it acts more like a smart `K` and there is less
#[derive(Copy, Clone)]
pub struct Qry<'a, K>
{
    pub graph: &'a Graph,
    key: K,
}

impl<K> Debug for Qry<'_, K>
where
    K: Debug,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Qry")
            .field("graph", &std::ptr::from_ref(self.graph))
            .field("key", &self.key)
            .finish()
    }
}

impl<'a, K> Qry<'a, K>
{
    pub fn new(context: &'a Graph, key: K) -> Self {
        Self {
            graph: context,
            key,
        }
    }
}

impl<K> Deref for Qry<'_, K>
{
    type Target = K;

    fn deref(&self) -> &Self::Target {
        &self.key
    }
}

impl<K> DerefMut for Qry<'_, K>
{
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.key
    }
}

impl<'a, K> ToQuery for Qry<'a, K>
where K: Copy
{
    type Graph = &'a Graph;
    type Query<Q>
        = Qry<'a, Q> where Q: Copy;

    fn to<Q>(self, key: Q) -> Qry<'a, Q> where Q: Copy
    {
        self.graph.to(key)
    }

    fn graph(&self) -> Self::Graph {
        self.graph
    }
}

impl<K> Display for Qry<'_, K>
where
    K: Debug,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self, f)
    }
}

impl<'a, K> Query<K> for Qry<'a, K> where K: Copy {}

impl<K> PartialEq<Self> for Qry<'_, K>
where
    K: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl<K> Eq for Qry<'_, K> where K: PartialEq {}
