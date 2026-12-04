//! NPC source geometry.
use crate::creature_chase;
pub(crate) struct Source<'a> {
    pub body: &'a creature_chase::Body,
    pub mass: f32,
    pub template: &'a str,
}
