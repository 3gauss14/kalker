#![allow(clippy::unused_unit)]
#![allow(clippy::float_cmp)]
#![allow(clippy::clone_on_copy)] // the float type needs explicit cloning if the rug feature is enabled
mod analysis;
mod answer_signature;
pub mod ast;
pub mod calculation_result;
mod dimensions;
pub mod errors;
mod exact;
pub mod help;
mod integration_testing;
mod interpreter;
mod intervals;
mod inverter;
pub mod kalk_value;
mod lexer;
pub mod locale;
mod numerical;
pub mod parser;
mod prelude;
mod radix;
mod real_simplify;
pub mod script_namespace;
mod symbol_table;
mod symbolic;
pub mod symbolic_calculus;
mod test_helpers;
pub mod text_utils;
