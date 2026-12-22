use crate::query::Query;
use std::iter::{Chain, Map, Once};
use std::ops::{Deref, DerefMut, Not};

pub trait Navigation: Deref<Target: Copy> {
    type Direction: Copy + Not<Output = Self::Direction>;

    fn peek(&self, direction: Self::Direction) -> Option<Self::Target>;
}

pub trait NavigationMut: Navigation {
    fn next(&mut self, direction: Self::Direction) -> Option<&mut Self>;
    fn set_target(&mut self, target: Self::Target);
}

pub trait IterableQuery: Navigation + Sized {
    fn to_next(self, direction: Self::Direction) -> Option<Self>;

    fn to_siblings(self, direction: Self::Direction) -> NavIter<Self>
    where
        Self: Copy,
    {
        NavIter::new(self, direction)
    }
}
impl<T> IterableQuery for T
where
    T: Navigation + DerefMut,
{
    fn to_next(mut self, direction: Self::Direction) -> Option<Self> {
        *self = self.peek(direction)?;
        Some(self)
    }
}

#[derive(Copy, Clone, Debug)]
pub struct NavIter<T>
where
    T: IterableQuery,
{
    current: T,
    direction: T::Direction,
}

impl<T> NavIter<T>
where
    T: IterableQuery + Copy,
    <T as Deref>::Target: Sized,
{
    pub fn new(item: T, direction: T::Direction) -> Self {
        Self {
            current: item,
            direction,
        }
    }
    pub fn inclusive(self) -> Chain<Once<T>, Self> {
        std::iter::once(self.current).chain(self)
    }
    pub fn include_if<P>(self, predicate: P) -> impl Iterator<Item = T>
    where
        P: FnMut(&T) -> bool,
    {
        std::iter::once(self.current).filter(predicate).chain(self)
    }
}

impl<T> Iterator for NavIter<T>
where
    T: IterableQuery + Copy,
    <T as Deref>::Target: Sized,
{
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        self.current = self.current.to_next(self.direction)?;
        Some(self.current)
    }
}

#[derive(Copy, Clone, Debug)]
pub struct MapWith<I, C, F>
where
    I: Iterator,
{
    inner: I,
    f: F,
    context: C,
}

impl<I, C, F, K, O> Iterator for MapWith<I, C, F>
where
    F: Fn(C, K) -> O,
    I: Iterator<Item = K>,
    C: Copy,
{
    type Item = O;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|item| (self.f)(self.context, item))
    }
}

impl<I, C, F, K, O> DoubleEndedIterator for MapWith<I, C, F>
where
    F: Fn(C, K) -> O,
    I: DoubleEndedIterator<Item = K>,
    C: Copy,
{
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner
            .next_back()
            .map(|item| (self.f)(self.context, item))
    }
}

/// An artificially constructed double ended iterator over the inclusive range between two locations in the graph.
/// `RangeIter` does not attempt to ensure these points are truly connected, and relies on implemented equality checks to detect them meeting in the middle.
/// So it is a logic error to construct this iter over a range that doesn't connect.
/// Also, this iterator technically evaluates one step ahead of it's return (mainly for inclusivity), but that should be inconsequential for queries.
#[derive(Copy, Clone, Debug)]
pub struct RangeIter<T, D> {
    current: Option<T>,
    back_current: Option<T>,
    direction: D,
}

impl<T, D> RangeIter<T, D> {
    pub fn new(start: T, end: T, direction: D) -> Self {
        Self {
            current: Some(start),
            back_current: Some(end),
            direction,
        }
    }
}

impl<T> Iterator for RangeIter<T, T::Direction>
where
    T: IterableQuery + Copy + Eq,
    <T as Deref>::Target: Sized,
{
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.current?;
        if self
            .back_current
            .is_some_and(|back_current| back_current == current)
        {
            self.current = None;
            self.back_current = None;
        } else {
            self.current = current.to_next(self.direction);
        }
        Some(current)
    }
}

impl<T> DoubleEndedIterator for RangeIter<T, T::Direction>
where
    T: IterableQuery + Copy + Eq,
    <T as Deref>::Target: Sized,
{
    fn next_back(&mut self) -> Option<Self::Item> {
        let back_current = self.back_current?;
        if self.current.is_some_and(|current| current == back_current) {
            self.current = None;
            self.back_current = None;
        } else {
            self.back_current = back_current.to_next(!self.direction);
        }
        Some(back_current)
    }
}

pub trait IterExt
where
    Self: Iterator + Sized,
{
    /// A specialized version of [std::iter::Iterator::map] that allows IntoIterator to be implemented for what would otherwise be a capturing closure.
    /// The moat common usage is wrapping some underlying data into a [`Qry`] for some newtype
    fn map_with<C, F, K, O>(self, context: C, f: F) -> MapWith<Self, C, F>
    where
        F: Fn(C, K) -> O,
        Self: Iterator<Item = K>,
        C: Copy,
    {
        MapWith {
            inner: self,
            context,
            f,
        }
    }
}
impl<T> IterExt for T where T: Iterator + Sized {}

pub trait QueryIterExt<K>: Sized + Iterator<Item: Query + Deref<Target = K>>
where
    K: Copy,
{
    fn keys(self) -> Map<Self, fn(Self::Item) -> K> {
        self.map(|qry| *qry)
    }
}

impl<T, K> QueryIterExt<K> for T
where
    K: Copy,
    Self: Sized + Iterator<Item: Query + Deref<Target = K>>,
{
}

pub trait QueryOptionExt<K> {
    fn key(self) -> Option<K>;
}

impl<Q, K> QueryOptionExt<K> for Option<Q>
where
    K: Copy,
    Q: Query + Deref<Target = K>,
{
    fn key(self) -> Option<K> {
        self.map(|qry| *qry)
    }
}

pub trait QueryResultExt<K, E> {
    fn key(self) -> Result<K, E>;
}

impl<Q, E, K> QueryResultExt<K, E> for Result<Q, E>
where
    K: Copy,
    Q: Query + Deref<Target = K>,
{
    fn key(self) -> Result<K, E> {
        self.map(|qry| *qry)
    }
}
