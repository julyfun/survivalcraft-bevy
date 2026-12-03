//! Native wing events use the shared authoritative sound stream.
impl crate::authority::Core {
    pub(crate) fn creature_wings(&mut self, position: bevy::math::Vec3, pitch: f32) {
        self.reaction_request(
            crate::simulation::reactions::Operation::Wings { position, pitch },
            None,
        );
    }
}
