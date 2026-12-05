use geotm_macros::Encode;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display};
use uuid::Uuid;

pub trait Key: Sized + Copy + Clone + Debug + Display + Eq + PartialEq {}

pub trait SerialKey: Key + Serialize + DeserializeOwned {}

impl<T> Key for T where T: Sized + Copy + Clone + Debug + Display + Eq + PartialEq {}

impl <T> SerialKey for T where T: Key + Serialize + DeserializeOwned {}

/// a special empty struct to be used to fill out non-values in keys that kind of expect a value (mostly add surface)
#[derive(Copy, Clone, Default, Eq, PartialEq, Hash, Serialize, Deserialize, Encode)]
#[encode("N/A")]
pub struct Nil;
