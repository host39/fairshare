//! The server as clients see it: the whole router with its guards and limits, on a database of
//! its own for each test. Emails, AI and push services are fakes.

mod access;
mod assistant;
mod encryption;
mod expenses;
mod limits;
mod mcp;
mod people;
mod push;
mod support;
mod web;
