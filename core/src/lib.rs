//! Amigas: the emulation core of MacAmiga.
//!
//! It has no clocks, threads or UI. `Amiga` is the machine; whoever hosts
//! it says how long to run for and takes the picture and sound.

pub mod agnus;
pub mod akiko;
pub mod blitter;
pub mod board;
pub mod cia;
pub mod cpu;
pub mod denise;
pub mod expansion;
pub mod floppy;
pub mod hd;
pub mod ide;
pub mod isa;
pub mod disasm;
pub mod asm;
pub mod expr;
pub mod controller;
pub mod names;
pub mod symbols;
pub mod rewind;
pub mod debug;
pub mod inspect;
pub mod media;
pub mod keys;
pub mod session;
pub mod fs;
pub mod archive;
pub mod hunk;
pub mod rom;
pub mod roms;
pub mod keyboard;
pub mod machine;
pub mod paula;
pub mod png;
pub mod rdb;
pub mod state;

pub use machine::{Amiga, Config, Stop};
