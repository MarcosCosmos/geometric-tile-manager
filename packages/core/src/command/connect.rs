use crate::Sign::{Negative, Positive};
use crate::command::RawCommandExecutor;
use crate::error::ValidationError;
use crate::error::{KeyedError, KeyedSnafu, QueryError};
use crate::query::{GroupInformation, Qry, TryToQuery};
use crate::{
    Axis, Cardinal, CaretQuery, Graph, SidedQuery, Sign, StandardizableQuery, Surface, ToQuery,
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

impl GroupInformation for Qry<'_, Disconnect<Surface>> {
    fn is_connected(&self) -> bool {
        self.to(self[Negative])
            .to_side(Cardinal::new(self.axis, Positive))
            .to_neighbours()
            .into_iter()
            .any(|surface| *surface == self[Positive])
    }
}

impl StandardizableQuery for Qry<'_, Connect<Surface>> {
    type Error = ConnectivityError;

    fn to_validated(self) -> Result<Self, Self::Error> {
        if !self
            .to(self[Negative])
            .to_side(Cardinal::new(self.axis, Positive))
            .to_neighbours()
            .into_iter()
            .any(|surface| *surface == self[Positive])
        {
            Ok(self)
        } else if !self
            .to(self[Positive])
            .to_side(Cardinal::new(self.axis, Negative))
            .to_neighbours()
            .into_iter()
            .any(|surface| *surface == self[Negative])
        {
            Err(ConnectivityError::AlreadyConnectedWrongOrder)
        } else {
            Err(ConnectivityError::AlreadyConnected)
        }
    }
}

impl StandardizableQuery for Qry<'_, Disconnect<Surface>> {
    type Error = ConnectivityError;

    fn to_validated(self) -> Result<Self, Self::Error> {
        if self
            .to(self[Negative])
            .to_side(Cardinal::new(self.axis, Positive))
            .to_neighbours()
            .into_iter()
            .any(|surface| *surface == self[Positive])
        {
            Ok(self)
        } else if self
            .to(self[Positive])
            .to_side(Cardinal::new(self.axis, Negative))
            .to_neighbours()
            .into_iter()
            .any(|surface| *surface == self[Negative])
        {
            Err(ConnectivityError::NotConnectedWrongOrder)
        } else {
            Err(ConnectivityError::NotConnected)
        }
    }
}

impl TryToQuery<Connect<Surface>> for Graph {
    type OutKey = Connect<Surface>;
    type ErrorDetail =
        QueryError<Surface, <Self as TryToQuery<Surface>>::ErrorDetail, ConnectivityError>;

    fn try_to(
        &self,
        key: Connect<Surface>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Connect<Surface>, Self::ErrorDetail>> {
        (|| {
            Ok(self
                .to(Connect::new(
                    *self.try_to(key.negative)?,
                    *self.try_to(key.positive)?,
                    key.axis,
                ))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
    }
}

impl TryToQuery<Disconnect<Surface>> for Graph {
    type OutKey = Disconnect<Surface>;
    type ErrorDetail =
        QueryError<Surface, <Self as TryToQuery<Surface>>::ErrorDetail, ConnectivityError>;

    fn try_to(
        &self,
        key: Disconnect<Surface>,
    ) -> Result<Qry<'_, Self::OutKey>, KeyedError<Disconnect<Surface>, Self::ErrorDetail>> {
        (|| {
            Ok(self
                .to(Disconnect::new(
                    *self.try_to(key[Negative])?,
                    *self.try_to(key[Positive])?,
                    key.axis,
                ))
                .to_normalized()
                .to_validated()?)
        })()
        .with_context(|_| KeyedSnafu { key })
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
