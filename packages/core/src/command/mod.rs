use crate::error::KeyedError;
use crate::graph::Graph;
use crate::resolve::QueryResolver;
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use std::error::Error;
use std::fmt::{Debug, Display};
use geotm_macros::Encode;
use crate::AreaBounds;

pub mod add;
pub mod transform;
pub mod delete;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Encode)]
#[encode("Response({resolved_key}, {outcome})")]
pub struct Response<K, O> {
    #[serde(bound = "K: Serialize")]
    pub resolved_key: K,
    #[serde(bound = "O: Serialize")]
    pub outcome: O,
}

impl<K, O> Response<K, O> {
    pub fn new(resolved_key: K, outcome: O) -> Self {
        Self { resolved_key, outcome }
    }
}

// guides are a todo: demo first.
// A guide for how to execute certain commands. Can be either strict or hint;
// If hint, the algorithm will try to resolve it into a more reasonable selection if possible.
// Additionally, commands will fail if a strict guide is invalid, but proceed if a hint is invalid.
// Guides are mostly lines but may later be extended to include bounding boxes for limiting a resize?
// A good example of the importance of hinting is deleting a tile:
// - If there is a guide selection/line that doesn't need to be expanded to be usable, it should usually be preferred, as expanding carries a risk of pancaking another tile into invisibility.
// pub enum Guide<T>()

pub trait RawCommandExecutor<C>
{
    type Outcome: Serialize;
    fn execute(&mut self, command: C) -> Self::Outcome;
}

pub trait CommandExecutor<C>
where
    C: Display + Debug,
{
    type Response: Serialize;
    type ErrorDetail: Error + 'static;
    fn try_execute(
        &mut self,
        command: C,
    ) -> Result<Self::Response, KeyedError<C, Self::ErrorDetail>>;
}

impl<C, R, O> CommandExecutor<C> for Graph
where
    R: Copy + Serialize,
    O: Serialize,
    C: Copy + Display + Debug,
    Self:
        QueryResolver<C, OutKey=R> + RawCommandExecutor<R, Outcome=O>,
{
    type Response = Response<R, O>;
    type ErrorDetail = <Self as QueryResolver<C>>::ErrorDetail;

    fn try_execute(
        &mut self,
        command: C,
    ) -> Result<Self::Response, KeyedError<C, Self::ErrorDetail>> {
        let resolved = *(*self).resolve(command)?;
        Ok(Response::new(resolved, self.execute(resolved)))
    }
}
