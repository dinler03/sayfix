// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Error type shared by every operation. Messages are English; the app maps
//! [`Error::code`] to localized text.

use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("PDF engine could not start: {0}")]
    Engine(String),
    #[error("could not read or write {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("I/O error: {0}")]
    IoPlain(#[from] std::io::Error),
    #[error("this file is not a readable PDF ({0})")]
    Unreadable(String),
    #[error("this PDF is password protected")]
    PasswordRequired,
    #[error("the password is not correct")]
    WrongPassword,
    #[error("there are no pages in this PDF")]
    NoPages,
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("the file is too large or too complex: {0}")]
    TooLarge(String),
    #[error("cancelled")]
    Cancelled,
    #[error("{0}")]
    Other(String),
}

impl Error {
    /// Stable identifier for localization.
    pub fn code(&self) -> &'static str {
        match self {
            Error::Engine(_) => "engine",
            Error::Io { .. } | Error::IoPlain(_) => "io",
            Error::Unreadable(_) => "unreadable",
            Error::PasswordRequired => "password_required",
            Error::WrongPassword => "wrong_password",
            Error::NoPages => "no_pages",
            Error::Invalid(_) => "invalid",
            Error::Unsupported(_) => "unsupported",
            Error::TooLarge(_) => "too_large",
            Error::Cancelled => "cancelled",
            Error::Other(_) => "other",
        }
    }

    pub fn invalid(msg: impl Into<String>) -> Self {
        Error::Invalid(msg.into())
    }

    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io {
            path: path.into(),
            source,
        }
    }
}

impl From<lopdf::Error> for Error {
    fn from(error: lopdf::Error) -> Self {
        match &error {
            lopdf::Error::Decryption(_) | lopdf::Error::InvalidPassword => Error::WrongPassword,
            _ => Error::Unreadable(error.to_string()),
        }
    }
}

impl From<pdfium_render::prelude::PdfiumError> for Error {
    fn from(error: pdfium_render::prelude::PdfiumError) -> Self {
        use pdfium_render::prelude::{PdfiumError, PdfiumInternalError};
        match error {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                Error::WrongPassword
            }
            other => Error::Unreadable(other.to_string()),
        }
    }
}

impl From<image::ImageError> for Error {
    fn from(error: image::ImageError) -> Self {
        Error::Invalid(format!("image: {error}"))
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(error: zip::result::ZipError) -> Self {
        Error::Invalid(format!("archive: {error}"))
    }
}
