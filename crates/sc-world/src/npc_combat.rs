//! NPC source geometry.
use crate::creatures::chase;
pub struct Source<'a> {
    pub body: &'a chase::Body,
    pub mass: f32,
    pub template: &'a str,
}
