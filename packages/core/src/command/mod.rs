use crate::graph::Graph;
use crate::query::KeyResolver;
use geotm_macros::Shorthand;
use serde::Serialize;
use std::error::Error;
use std::fmt::{Debug, Display, Formatter};

pub mod add;
pub mod connect;
pub mod delete;
pub mod select;
pub mod transform;

/// A displayable version of Option
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Shorthand)]
#[fmt("\u{2205}")]
pub struct Nil;

#[derive(Copy, Clone, Eq, PartialEq, Serialize, Shorthand)]
#[fmt("Response({resolved_key:?}, {outcome:?})")]
pub struct Response<K, O> {
    #[serde(bound = "K: Serialize")]
    pub resolved_key: K,
    #[serde(bound = "O: Serialize")]
    pub outcome: O,
}

impl<K, O> Response<K, O> {
    pub fn new(resolved_key: K, outcome: O) -> Self {
        Self {
            resolved_key,
            outcome,
        }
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

pub trait UncheckedCommandExecutor<C> {
    type Outcome: Serialize;
    fn execute(&mut self, command: C) -> Self::Outcome;
}

pub trait CommandExecutor<C>
where
    C: Display + Debug,
{
    type Response: Serialize;
    type Error: Error + 'static;
    fn try_execute(&mut self, command: C) -> Result<Self::Response, Self::Error>;
}

impl<C, R, O> CommandExecutor<C> for Graph
where
    R: Copy + Serialize,
    O: Serialize,
    C: Copy + Display + Debug,
    Self: KeyResolver<C, Resolved = R> + UncheckedCommandExecutor<R, Outcome = O>,
{
    type Response = Response<R, O>;
    type Error = <Self as KeyResolver<C>>::Error;

    fn try_execute(&mut self, command: C) -> Result<Self::Response, Self::Error> {
        let resolved = (*self).resolve(command)?;
        Ok(Response::new(resolved, self.execute(resolved)))
    }
}
