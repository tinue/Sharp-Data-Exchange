//! Sharp PC-1360 (and PC-1360K, PC-1365, PC-1365K): BASIC lines. The tape format is the
//! PC-1403's ([`crate::pc1403::tape`]) with the IDs 72/73: see
//! [`crate::pc1403::basic_tape_for`] and [`crate::pc1403::machine_tape`].

pub mod basic;
