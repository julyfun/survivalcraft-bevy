//! Native point-item notifications enter the shared ECS perception phase.
impl crate::authority::Core {
    pub(crate) fn dispatch_animal_food_events(&mut self) {
        let events = std::mem::take(&mut self.pickables.events);
        if !events.is_empty() {
            self.reaction_request(crate::simulation::reactions::Operation::Food(events), None);
        }
    }
}
