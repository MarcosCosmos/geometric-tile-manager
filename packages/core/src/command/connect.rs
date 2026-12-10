use crate::Sign::{Negative, Positive};
use crate::command::RawCommandExecutor;
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::error::{LookupSnafu, ValidationError, ValidationSnafu};
use crate::query::{Qry, Query, TryToQuery};
use crate::{
    Axis, Cardinal, CaretQuery, Graph, SidedQuery, Sign, StandardizableQuery, Surface,
    SurfaceShape, ToQuery,
};
use geotm_macros::{Shorthand, ValidationError};
use serde::{Deserialize, Serialize};
use snafu::{ResultExt, Snafu};
use std::ops::{Index, IndexMut};

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("Connect({negative}, {positive}, {axis})")]
pub struct Connect<T = Surface> {
    pub negative: T,
    pub positive: T,
    pub axis: Axis,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Shorthand)]
#[fmt("Disconnect({negative}, {positive}, {axis})")]
pub struct Disconnect<T = Surface> {
    pub negative: T,
    pub positive: T,
    pub axis: Axis,
}

#[derive(Debug, Snafu, ValidationError)]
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

impl<T> Connect<T> {
    pub fn new(a: T, b: T, axis: Axis) -> Self {
        Self {
            negative: a,
            positive: b,
            axis,
        }
    }
}

impl<T> Index<Sign> for Connect<T> {
    type Output = T;

    fn index(&self, index: Sign) -> &Self::Output {
        match index {
            Negative => &self.negative,
            Positive => &self.positive,
        }
    }
}

impl<T> IndexMut<Sign> for Connect<T> {
    fn index_mut(&mut self, index: Sign) -> &mut Self::Output {
        match index {
            Negative => &mut self.negative,
            Positive => &mut self.positive,
        }
    }
}

impl<T> Disconnect<T> {
    pub fn new(negative: T, positive: T, axis: Axis) -> Self {
        Self {
            negative,
            positive,
            axis,
        }
    }
}

impl<T> Index<Sign> for Disconnect<T> {
    type Output = T;

    fn index(&self, index: Sign) -> &Self::Output {
        match index {
            Negative => &self.negative,
            Positive => &self.positive,
        }
    }
}

impl<T> IndexMut<Sign> for Disconnect<T> {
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
        (|| {
            if !self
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
            }
        })()
        .with_context(|_| KeyedSnafu { key: *self })
    }
}

impl StandardizableQuery for Qry<'_, Disconnect<Surface>> {
    type Error = KeyedError<Disconnect<Surface>, ConnectivityError>;

    fn to_validated(self) -> Result<Self, Self::Error> {
        (|| {
            if self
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
            }
        })()
        .with_context(|_| KeyedSnafu { key: *self })
    }
}

impl TryToQuery<Connect<Surface>> for Graph {
    type OutKey = Connect<Surface>;
    type Error = QueryError<
        KeyedError<Connect<Surface>, <Self as TryToQuery<Surface>>::Error>,
        <Qry<'static, Connect<Surface>> as StandardizableQuery>::Error,
    >;

    fn try_to(&self, key: Connect<Surface>) -> Result<Qry<Self::OutKey>, Self::Error> {
        (|| {
            Ok(self.to(Connect::new(
                *self.try_to(key.negative)?,
                *self.try_to(key.positive)?,
                key.axis,
            )))
        })()
        .with_context(|_| KeyedSnafu { key })
        .context(LookupSnafu)?
        .to_normalized()
        .to_validated()
        .context(ValidationSnafu)
    }
}

impl TryToQuery<Disconnect<Surface>> for Graph {
    type OutKey = Disconnect<Surface>;
    type Error = QueryError<
        KeyedError<Disconnect<Surface>, <Self as TryToQuery<Surface>>::Error>,
        <Qry<'static, Disconnect<Surface>> as StandardizableQuery>::Error,
    >;

    fn try_to(&self, key: Disconnect<Surface>) -> Result<Qry<Self::OutKey>, Self::Error> {
        (|| {
            Ok(self.to(Disconnect::new(
                *self.try_to(key.negative)?,
                *self.try_to(key.positive)?,
                key.axis,
            )))
        })()
        .with_context(|_| KeyedSnafu { key })
        .context(LookupSnafu)?
        .to_normalized()
        .to_validated()
        .context(ValidationSnafu)
    }
}

impl RawCommandExecutor<Connect<Surface>> for Graph {
    type Outcome = ();

    fn execute(&mut self, command: Connect<Surface>) -> Self::Outcome {
        self.connect(
            *self
                .to(command[Negative])
                .to_side(Cardinal::new(command.axis, Positive)),
            *self
                .to(command[Positive])
                .to_side(Cardinal::new(command.axis, Negative)),
        )
    }
}

impl RawCommandExecutor<Disconnect<Surface>> for Graph {
    type Outcome = ();

    fn execute(&mut self, command: Disconnect<Surface>) -> Self::Outcome {
        self.disconnect(
            *self
                .to(command[Negative])
                .to_side(Cardinal::new(command.axis, Positive)),
            *self
                .to(command[Positive])
                .to_side(Cardinal::new(command.axis, Negative)),
        )
    }
}
