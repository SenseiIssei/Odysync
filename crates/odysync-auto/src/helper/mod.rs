//! Programs that are installed for every user, updated or installed anew, with
//! one question from Windows for all of them and without restarting the app.
//!
//! The app starts `odysync-background helper <name>` with administrator rights
//! and talks to it over a named pipe. The helper lives for one batch.
//!
//! ## Whom the helper trusts
//!
//! Nobody. Every program of the user could have started it or could have made
//! the app ask for something. So a request can only say *which* programs of
//! the built-in catalog to bring to *which* version, see [`protocol`]. There is
//! no field for a path, an address or a command. The helper itself finds the
//! installed program, asks the publisher, downloads into a directory only
//! administrators can write to, and checks checksum, signer and version. The
//! worst a hostile caller gets, after the user has said yes to Windows, is a
//! current version of a program of the catalog, signed by its publisher.
//!
//! Updating and installing anew are two different requests. An update never
//! installs a program that is not there, and a first install never touches one
//! that is.
//!
//! It reads no settings of the user, and writes nothing to the user's profile:
//! the history is kept by the caller.

pub mod call;
pub mod protocol;
pub mod serve;
#[cfg(test)]
mod tests;
#[cfg(windows)]
pub mod windows;
