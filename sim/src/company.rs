//! The company: name, logo and signature (the screens that edit them are in the game).

use bevy_ecs::prelude::*;
use bevy_math::*;

use bevy_asset::Handle;
use bevy_image::Image;

pub const NAME_MAX: usize = 28;

/// How many built-in logo glyphs there are.
pub const LOGO_COUNT: usize = 6;

#[derive(Resource, Clone, Default)]
pub struct Company {
    pub name: String,
    /// "d0" .. "d5" for a built-in logo, otherwise the path of the player's own image.
    pub logo: String,
    pub custom: Option<Handle<Image>>,
    /// Drawn signature (canvas pixels, empty = none) and its texture.
    pub signature: Vec<u8>,
    pub sig_handle: Option<Handle<Image>>,
    /// Sign contracts with the drawn signature instead of the name in handwriting.
    pub sign_drawn: bool,
}

impl Company {
    /// Keeps a drawn signature (canvas pixels); the game makes the texture. False when the size is wrong.
    pub fn set_signature_pixels(&mut self, px: Vec<u8>) -> bool {
        if px.len() != busmanager_proto::SIGNATURE_W * busmanager_proto::SIGNATURE_H * 4 {
            return false;
        }
        self.signature = px;
        self.sig_handle = None;
        true
    }

    pub fn clear_signature(&mut self) {
        self.signature.clear();
        self.sig_handle = None;
        self.sign_drawn = false;
    }

    pub fn default_logo(&self) -> Option<usize> {
        self.logo
            .strip_prefix('d')
            .and_then(|n| n.parse().ok())
            .filter(|n| *n < LOGO_COUNT)
    }
}
