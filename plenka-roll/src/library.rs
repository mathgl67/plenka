// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What the user keeps for all their rolls, in their configuration folder:
//! the export recipes, the signatures and the borders a roll names.

use crate::borders::{self, Borders};
use crate::recipes::{self, Recipes};
use crate::signatures::{self, Signatures};
use anyhow::Result;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub recipes: Recipes,
    pub signatures: Signatures,
    pub borders: Borders,
}

impl Library {
    /// The user's files.
    pub fn load() -> Result<Library> {
        Ok(Library { recipes: Recipes::load(&recipes::user_path()?)?, signatures: Signatures::load(&signatures::user_path()?)?, borders: Borders::load(&borders::user_path()?)? })
    }
}
