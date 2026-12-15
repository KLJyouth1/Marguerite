//! SessionRefPackage v1：协议、通用导入解析、内容寻址存储、授权与 RPC。

pub mod model;
pub mod parser;
pub mod rpc;
pub mod sources;
pub mod store;

pub use rpc::{dispatch, render_turn_refs};
