use geotm_macros::{Encode, Key};
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display};
use uuid::Uuid;

pub trait Key: Sized + Copy + Clone + Debug + Display + Eq + PartialEq {}

impl Key for Uuid {}

/// a special empty struct to be used to fill out non-values in keys that kind of expect a value (mostly add surface)
#[derive(Copy, Clone, Default, Eq, PartialEq, Hash, Key, Serialize, Deserialize, Encode)]
#[encode("N/A")]
pub struct Nil;
