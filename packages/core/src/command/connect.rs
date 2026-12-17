use crate::Sign::{Negative, Positive};
use crate::command::{Nil, UncheckedCommandExecutor};
use crate::error::{EithErr, KeyedError, KeyedSnafu};
use crate::error::{LeftSnafu, RightSnafu};
use crate::query::KeyResolver;
use crate::query::{Qry, Query, QueryKinds};
use crate::{
    Axis, Cardinal, CaretQuery, Graph, InteriorQuery, QueryFactory, SidedQuery, Sign, Surface,
};
use geotm_macros::Shorthand;
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::error::Error;
use std::fmt::{Debug, Display};
use std::ops::{Index, IndexMut};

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
pub enum ConnectError {
    /// The target surfaces are already connected.
    AlreadyConnected,
    /// The target surfaces are  already connected not connected along this access. Note: A similar command, with the targets swapped, would have worked
    AlreadyConnectedWrongOrder,
}

#[derive(Debug, Snafu)]
pub enum DisconnectError {
    /// The target surfaces are not connected.
    NotConnected,
    /// The target surfaces are not connected. Note: A similar command, with the targets swapped, would have worked
    NotConnectedWrongOrder,
}

impl<K> Connect<K> {
    pub fn new(negative: K, positive: K, axis: Axis) -> Self {
        Self {
            negative,
            positive,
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

impl<C, K, Q, E> KeyResolver<Connect<K>> for C
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    Self: QueryFactory + KeyResolver<K, Resolved = Q, Error = E>,
    for<'a> Qry<'a, Q>: Into<Qry<'a, Surface>>,
{
    type Resolved = Connect<Surface>;
    type Error = KeyedError<Connect<K>, EithErr<E, KeyedError<Connect<Surface>, ConnectError>>>;

    fn resolve(&self, key: Connect<K>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let result = (|| {
                Ok(Connect::new(
                    *self.try_to(key[Negative])?.into(),
                    *self.try_to(key[Positive])?.into(),
                    key.axis,
                ))
            })()
                .context(LeftSnafu)?;
            (if !self
                .to(result[Negative])
                .to_side(Cardinal::new(result.axis, Positive))
                .to_neighbours()
                .into_iter()
                .any(|caret| caret.node == result[Positive])
            {
                Ok(result)
            } else if !self
                .to(result[Positive])
                .to_side(Cardinal::new(result.axis, Negative))
                .to_neighbours()
                .into_iter()
                .any(|caret| caret.node == result[Negative])
            {
                AlreadyConnectedWrongOrderSnafu.fail()
            } else {
                AlreadyConnectedSnafu.fail()
            })
            .with_context(|_| KeyedSnafu { key: result })
            .context(RightSnafu)
        })()
            .with_context(|_| KeyedSnafu { key })
    }
}

impl<C, K, Q, E> KeyResolver<Disconnect<K>> for C
where
    K: Copy + Display + Debug + 'static,
    E: Error + 'static,
    Self: QueryFactory + KeyResolver<K, Resolved = Q, Error = E>,
    for<'a> Qry<'a, Q>: Into<Qry<'a, Surface>>,
{
    type Resolved = Disconnect<Surface>;
    type Error =
        KeyedError<Disconnect<K>, EithErr<E, KeyedError<Disconnect<Surface>, DisconnectError>>>;

    fn resolve(&self, key: Disconnect<K>) -> Result<Self::Resolved, Self::Error> {
        (|| {
            let result = (|| {
                Ok(Disconnect::new(
                    *self.try_to(key[Negative])?.into(),
                    *self.try_to(key[Positive])?.into(),
                    key.axis,
                ))
            })()
            .context(LeftSnafu)?;

            (if self
                .to(result[Negative])
                .to_side(Cardinal::new(result.axis, Positive))
                .to_neighbours()
                .into_iter()
                .any(|caret| caret.node == result[Positive])
            {
                Ok(result)
            } else if self
                .to(result[Positive])
                .to_side(Cardinal::new(result.axis, Negative))
                .to_neighbours()
                .into_iter()
                .any(|caret| caret.node == result[Negative])
            {
                NotConnectedWrongOrderSnafu.fail()
            } else {
                NotConnectedSnafu.fail()
            })
            .with_context(|_| KeyedSnafu { key: result })
            .context(RightSnafu)
        })()
        .with_context(|_| KeyedSnafu { key })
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
