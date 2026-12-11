mod bodies;
mod client;
mod multistatus;
mod paths;

pub(crate) use bodies::{CALENDARS, PRINCIPAL, events_query, tasks_query};
pub(crate) use client::{Account, Dav};
pub(crate) use multistatus::{Entry, parse as parse_multistatus};
pub(crate) use paths::{CalendarRef, is_object_id};
#[cfg(test)]
mod tests;
