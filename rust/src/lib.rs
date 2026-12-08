//! cJSON 1.7.18, ported to safe Rust one piece at a time. Every function must give byte-for-byte the answers of the
//! C original in reference/ (the checker compares them on thousands of cases). PROTECTED: tasks fill in the modules,
//! never this file or json.rs.
#![forbid(unsafe_code)]

pub mod json;

pub mod compare;
pub mod merge_apply;
pub mod merge_generate;
pub mod minify;
pub mod object_item;
pub mod parse_number;
pub mod parse_string;
pub mod parse_value;
pub mod patch_apply;
pub mod patch_generate;
pub mod pointer;
pub mod print_number;
pub mod print_string;
pub mod print_value;
pub mod sort;
