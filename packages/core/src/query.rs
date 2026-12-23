use crate::graph::Graph;
use std::error::Error;

use crate::Cardinal;
use std::fmt::{Debug, Display, Formatter};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};

pub trait Query: Sized + Copy {
    type Kinds: QueryKinds;
    fn graph(&self) -> &Graph;

    fn to<K>(self, key: K) -> <Self::Kinds as QueryKinds>::Query<K>
    where
        K: Copy;
}

/// Interestingly this small amount of indirection helps the compiler to resolve the return type of trait methods (e.g. [`SidedQuery::to_side`]),
/// I.e. such that it recognises e.g. `Qry<'a, Tile>::to_side(&self) -> Qry<'a, Caret<Tile>>`, without embedding the lifetime into the trait.
pub trait QueryKinds {
    type Query<K>: Query<Kinds = Self> + Deref<Target = K>
    where
        K: Copy;
}

pub trait QueryFactory {
    fn to<K>(&self, key: K) -> Qry<'_, K>
    where
        K: Copy;

    fn try_to<K>(&self, key: K) -> Result<Qry<'_, Self::Resolved>, Self::Error>
    where
        K: Copy + Display + Debug,
        Self: KeyResolver<K>,
    {
        let resolved = self.resolve(key)?;
        Ok(self.to(resolved))
    }
}

pub trait SidedQuery: Query {
    type Side: Copy;
    fn to_side(self, direction: Cardinal) -> <Self::Kinds as QueryKinds>::Query<Self::Side>;
}

pub trait BoundedInformation {
    type Bounds;

    /// For group objects, this is a conservative a determininstic approximation of bounds of the object.
    /// The approximation is always deliberate and algorithmic implications, so precision should not be 'improved'.
    /// Note: The resulting bounds have specific algorithmic meaning, so   
    fn bounds(&self) -> Self::Bounds;
}

pub trait GroupInformation {
    /// is_connected is usually implied by is_straight and has_valid_bounds, but it's tested via actual iteration for soundness reasons.
    /// currently
    fn is_connected(&self) -> bool;

    /// Checks that all components of the shape are aligned neatly. E.g. for a line, all carets have the same side_location. For an area, all sides are individually straight.
    /// O(n) operation so should be used sparingly.
    fn is_straight(&self) -> bool;
    fn has_valid_bounds(&self) -> bool;

    /// the default bounds for a group is generally conservative and 'innermost' interpretation, based largely on how that would work for the corresponding area bounds).
    /// E.g. a negative line will conserve the side-location to the positive-most of two defining carets's side locations and vice versa.
    /// However, we very occasionally need to know the actual outermost possible - usually when computing the nested affected bounds for a transform, in order to honour manually selected affected bounds provided at an outer level.
    /// This involves a more expensive computation  
    fn outer_bounds(&self) -> <Self as BoundedInformation>::Bounds
    where
        Self: BoundedInformation;
}

pub trait GroupQuery: Query {
    type Component: Copy;
    /// Some group queries (i.e. area, line) are re-representations of a singular, but not always.
    /// This returns false if self is not actually singular, rather than an error.
    fn to_singular(self) -> Option<<Self::Kinds as QueryKinds>::Query<Self::Component>>;
}

pub trait GroupableQuery: Query {
    type Group: Copy;
    fn to_group(self) -> <Self::Kinds as QueryKinds>::Query<Self::Group>;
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
    pub(crate) graph: &'a Graph,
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
    pub fn new(graph: &'a Graph, key: K) -> Self {
        Self { graph, key }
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

pub struct Qryz<'a>(PhantomData<&'a ()>);
impl<'a> QueryKinds for Qryz<'a> {
    type Query<K>
        = Qry<'a, K>
    where
        K: Copy;
}

impl<'a, K> Query for Qry<'a, K>
where
    K: Copy,
{
    type Kinds = Qryz<'a>;

    fn graph(&self) -> &'a Graph {
        self.graph
    }

    fn to<Q>(self, key: Q) -> Qry<'a, Q>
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
