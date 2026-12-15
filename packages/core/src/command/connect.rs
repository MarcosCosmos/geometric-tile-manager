use crate::Sign::{Negative, Positive};
use crate::command::{Nil, UncheckedCommandExecutor};
use crate::error::{EitherError, KeyedError, KeyedSnafu};
use crate::error::{LeftSnafu, RightSnafu};
use crate::query::KeyResolver;
use crate::query::{Qry, Query, QueryFactory};
use crate::{
    Axis, Cardinal, CaretQuery, Graph, SidedQuery, Sign, StandardizableQuery, Surface, Tile,
};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::error::Error;
use std::fmt::{Debug, Display};
use std::ops::{Index, IndexMut};
use uuid::Uuid;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("Connect({negative:?}, {positive:?}, {axis:?})")]
pub struct Connect<K = Surface> {
    pub negative: K,
    pub positive: K,
    pub axis: Axis,
}

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("Disconnect({negative:?}, {positive:?}, {axis:?})")]
pub struct Disconnect<K = Surface> {
    pub negative: K,
    pub positive: K,
    pub axis: Axis,
}

#[derive(Debug, Snafu)]
pub enum ConnectivityError {
    /// The target surfaces are not connected.
    NotConnected,
    /// The target surfaces are already connected.
    AlreadyConnected,
    /// The target surfaces are not connected. Note: A similar command, with the targets swapped, would have worked
    NotConnectedWrongOrder,
    /// The target surfaces are  already connected not connected along this access. Note: A similar command, with the targets swapped, would have worked
    AlreadyConnectedWrongOrder,
}

impl<K> Connect<K> {
    pub fn new(a: K, b: K, axis: Axis) -> Self {
        Self {
            negative: a,
            positive: b,
            axis,
        }
    }
}

impl<K> Index<Sign> for Connect<K> {
    type Output = K;

    fn index(&self, index: Sign) -> &Self::Output {
        match index {
            Negative => &self.negative,
            Positive => &self.positive,
        }
    }
}

impl<K> IndexMut<Sign> for Connect<K> {
    fn index_mut(&mut self, index: Sign) -> &mut Self::Output {
        match index {
            Negative => &mut self.negative,
            Positive => &mut self.positive,
        }
    }
}

impl<K> Disconnect<K> {
    pub fn new(negative: K, positive: K, axis: Axis) -> Self {
        Self {
            negative,
            positive,
            axis,
        }
    }
}

impl<K> Index<Sign> for Disconnect<K> {
    type Output = K;

    fn index(&self, index: Sign) -> &Self::Output {
        match index {
            Negative => &self.negative,
            Positive => &self.positive,
        }
    }
}

impl<K> IndexMut<Sign> for Disconnect<K> {
    fn index_mut(&mut self, index: Sign) -> &mut Self::Output {
        match index {
            Negative => &mut self.negative,
            Positive => &mut self.positive,
        }
    }
}

impl StandardizableQuery for Qry<'_, Connect<Surface>> {
    type Error = KeyedError<Connect<Surface>, ConnectivityError>;

    fn to_validated(self) -> Result<Self, Self::Error> {
        (if !self
            .to(self[Negative])
            .to_side(Cardinal::new(self.axis, Positive))
            .to_neighbours()
            .into_iter()
            .any(|caret| caret.node == self[Positive])
        {
            Ok(self)
        } else if !self
            .to(self[Positive])
            .to_side(Cardinal::new(self.axis, Negative))
            .to_neighbours()
            .into_iter()
            .any(|caret| caret.node == self[Negative])
        {
            AlreadyConnectedWrongOrderSnafu.fail()
        } else {
            AlreadyConnectedSnafu.fail()
        })
        .with_context(|_| KeyedSnafu { key: *self })
    }
}

impl StandardizableQuery for Qry<'_, Disconnect<Surface>> {
    type Error = KeyedError<Disconnect<Surface>, ConnectivityError>;

    fn to_validated(self) -> Result<Self, Self::Error> {
        (if self
            .to(self[Negative])
            .to_side(Cardinal::new(self.axis, Positive))
            .to_neighbours()
            .into_iter()
            .any(|caret| caret.node == self[Positive])
        {
            Ok(self)
        } else if self
            .to(self[Positive])
            .to_side(Cardinal::new(self.axis, Negative))
            .to_neighbours()
            .into_iter()
            .any(|caret| caret.node == self[Negative])
        {
            NotConnectedWrongOrderSnafu.fail()
        } else {
            NotConnectedSnafu.fail()
        })
        .with_context(|_| KeyedSnafu { key: *self })
    }
}

impl<C, K, E, F> KeyResolver<Connect<K>> for C
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    F: Error + 'static,
    Self: KeyResolver<K, Error = E>,
    for<'a> &'a Self: QueryFactory<
            Query<<Self as KeyResolver<K>>::Resolved>: Into<
                <&'a Self as QueryFactory>::Query<Surface>,
            >,
            Query<Connect<Surface>>: StandardizableQuery<Error = F>,
        >,
{
    type Resolved = Connect<Surface>;
    type Error = KeyedError<Connect<K>, EitherError<E, F>>;

    fn resolve(&self, key: Connect<K>) -> Result<Self::Resolved, Self::Error> {
        let qry = (|| {
            (|| {
                Ok(self.to(Connect::new(
                    *self.try_to(key[Negative])?.into(),
                    *self.try_to(key[Positive])?.into(),
                    key.axis,
                )))
            })().context(LeftSnafu)?
                .to_normalized()
                .to_validated()
                .context(RightSnafu)
        })().with_context(|_| KeyedSnafu { key })?;
        Ok(*qry)
    }
}

impl<C, K, E, F> KeyResolver<Disconnect<K>> for C
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    F: Error + 'static,
    Self: KeyResolver<K, Error = E>,
    for<'a> &'a Self: QueryFactory<
        Query<<Self as KeyResolver<K>>::Resolved>: Into<
            <&'a Self as QueryFactory>::Query<Surface>,
        >,
        Query<Disconnect<Surface>>: StandardizableQuery<Error = F>,
    >,
{
    type Resolved = Disconnect<Surface>;
    type Error = KeyedError<Disconnect<K>, EitherError<E, F>>;

    fn resolve(&self, key: Disconnect<K>) -> Result<Self::Resolved, Self::Error> {
        let qry = (|| {
            (|| {
                Ok(self.to(Disconnect::new(
                    *self.try_to(key[Negative])?.into(),
                    *self.try_to(key[Positive])?.into(),
                    key.axis,
                )))
            })().context(LeftSnafu)?
                .to_normalized()
                .to_validated()
                .context(RightSnafu)
        })().with_context(|_| KeyedSnafu { key })?;
        Ok(*qry)
    }
}

impl UncheckedCommandExecutor<Connect<Surface>> for Graph {
    type Outcome = Nil;

    fn execute(&mut self, command: Connect<Surface>) -> Self::Outcome {
        self.connect(
            *self
                .to(command[Negative])
                .to_side(Cardinal::new(command.axis, Positive)),
            *self
                .to(command[Positive])
                .to_side(Cardinal::new(command.axis, Negative)),
        );

        Nil
    }
}

impl UncheckedCommandExecutor<Disconnect<Surface>> for Graph {
    type Outcome = Nil;

    fn execute(&mut self, command: Disconnect<Surface>) -> Self::Outcome {
        self.disconnect(
            *self
                .to(command[Negative])
                .to_side(Cardinal::new(command.axis, Positive)),
            *self
                .to(command[Positive])
                .to_side(Cardinal::new(command.axis, Negative)),
        );

        Nil
    }
}
