use crate::graph::Graph;
use std::error::Error;

use crate::Cardinal;
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display, Formatter};
use std::ops::{Deref, DerefMut};

/// Some part of a command that should be automatically inferred
/// The main example of this in core is the shape for [`AddTile<Caret<Surface>, Auto>`](crate::AddTile),
/// where the shape has to be exactly that of containing surface.
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("*")]
pub struct Auto;

pub trait Query: Sized + Copy {
    type Context: UncheckedQueryFactory + Deref<Target = Graph>;
    fn graph(&self) -> Self::Context;
    fn to<'a, K>(self, key: K) -> <Self::Context as UncheckedQueryFactory>::Query<K>
    where
        K: Copy;
}

// todo: add serialisation requirement to output the results once other testing has started.
pub trait UncheckedQueryFactory {
    type Query<K>: Query + Deref<Target = K>
    where
        K: Copy;
    fn to<K>(self, key: K) -> Self::Query<K>
    where
        K: Copy;
}

// todo: consider moving to_normalized entirely into utils e.g. as the replacement for desugaring.
/// Implementation details for normalization and validation to ensure that keys are safe to query.
/// Warning: these methods may panic for outer keys e.g. Caret<Tile> whose inner keys are invalid.
/// In general, this trait only normalizes or validates the key against requirements specific to the outermost type.
/// [`KeyResolver::resolve`]s are the correct way to process untrusted keys, as they responsible for composing whole key standardization.
pub trait StandardizableQuery: Sized {
    type Error: Error;
    fn to_normalized(self) -> Self {
        self
    }

    fn to_validated(self) -> Result<Self, Self::Error> {
        Ok(self)
    }
}

pub trait SidedQuery: Query {
    type Side: Copy;
    fn to_side(self, side: Cardinal)
    -> <Self::Context as UncheckedQueryFactory>::Query<Self::Side>;
}

pub trait BoundedQuery<B> {
    fn bounds(&self) -> B;
}

pub trait GroupInformation {
    fn is_connected(&self) -> bool;
}

pub trait GroupQuery: Query {
    type Component: Copy;
    /// Some group queries (i.e. area, line) are re-representations of a singular, but not always.
    /// This returns false if self is not actually singular, rather than an error.
    fn to_singular(
        self,
    ) -> Option<<Self::Context as UncheckedQueryFactory>::Query<Self::Component>>;
}

pub trait GroupableQuery: Query {
    type Group: Copy;
    fn to_group(self) -> <Self::Context as UncheckedQueryFactory>::Query<Self::Group>;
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
pub struct Qry<'a, K> {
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

impl<'a, K> Qry<'a, K> {
    pub fn new(context: &'a Graph, key: K) -> Self {
        Self {
            graph: context,
            key,
        }
    }
}

impl<K> Deref for Qry<'_, K> {
    type Target = K;

    fn deref(&self) -> &Self::Target {
        &self.key
    }
}

impl<K> DerefMut for Qry<'_, K> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.key
    }
}

impl<'a, K> Query for Qry<'a, K>
where
    K: Copy,
    &'a Graph: UncheckedQueryFactory<Query<K> = Self>,
{
    type Context = &'a Graph;
    fn graph(&self) -> Self::Context {
        self.graph
    }

    fn to<Q>(self, key: Q) -> <Self::Context as UncheckedQueryFactory>::Query<Q>
    where
        Q: Copy,
    {
        self.graph.to(key)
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

impl<K> PartialEq<Self> for Qry<'_, K>
where
    K: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl<K> Eq for Qry<'_, K> where K: PartialEq {}

pub trait KeyResolver<K>
where
    K: Display + Debug,
{
    type Resolved: Copy;
    type Error: Error + 'static;

    /// A safe method for creating a Query: unlike direct instantiation this method validates that the key is correct and resolves it into some potentially more primitive/canonical Query.
    /// In general, this method should be preferred for all user inputs, and direct instantiation should only be used with data that has already been through validation.
    /// None of the core crate's methods are guaranteed to panic otherwise fail gracefully if called from a manually constructed Query.
    /// Note: for now this specifically allows arbitrary contexts to resolve into an inner query contextualised by the actual graph.
    /// That's because this trait is mostly for creating alias keys that
    /// Examples of how this can be used include:
    /// - e.g. assigning tags/names to node ids (without storing that in the core graph)
    /// - grid snapping, by creating a command/key that resolves to look internally for a nearby line and outputs that instead.
    fn resolve(&self, key: K) -> Result<Self::Resolved, Self::Error>;
}

pub trait QueryFactory<K> {
    type Resolved: Copy;
    type Error: Error + 'static;

    fn try_to(&self, key: K) -> Result<Qry<'_, Self::Resolved>, Self::Error>
    where
        K: Copy;
}

impl<K> QueryFactory<K> for Graph
where
    K: Copy + Display + Debug,
    Self: KeyResolver<K>,
{
    type Resolved = <Self as KeyResolver<K>>::Resolved;
    type Error = <Self as KeyResolver<K>>::Error;

    fn try_to(&self, key: K) -> Result<Qry<'_, Self::Resolved>, Self::Error>
    where
        K: Copy,
    {
        Ok(self.to(self.resolve(key)?))
    }
}
