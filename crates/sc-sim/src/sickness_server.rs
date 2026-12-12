//! Transport-facing intents and effects for ECS-owned feeding and disease.
use crate::authority::Core;
use sc_world::inventory::Slot;
impl Core {
    #[expect(
        clippy::too_many_arguments,
        reason = "existing observed-slot clothing intent envelope"
    )]
    pub fn clothing_move(
        &mut self,
        id: u64,
        from: u8,
        to: u8,
        source: Slot,
        target: Slot,
        single: bool,
        split: bool,
    ) -> Result<(), String> {
        self.run_gear(crate::simulation::physiology::Request {
            player: id,
            operation: crate::simulation::physiology::Operation::Transfer(
                crate::simulation::physiology::Transfer {
                    from: usize::from(from),
                    to: usize::from(to),
                    source,
                    target,
                    single,
                    split,
                },
            ),
        })?;
        self.simulation.request_save(true);
        Ok(())
    }
}
