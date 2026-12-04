//! Player physiology is owned by the same fixed-step authority as clothing and bodies.
use crate::authority::Core;
pub fn prepare_course(core: &mut Core) -> Result<(), String> {
    crate::fluid_parity::prepare_course(core);
    if core.simulation.player_count() == 0 {
        let (id, _) = core.join("Player".into(), None)?;
        core.disconnect(id);
        core.local_owner = Some(id);
    }
    core.naked_spawn = false;
    core.edit(bevy::math::IVec3::new(-5, 69, -2), 209 | (15 << 14));
    for player_id in core.simulation.player_ids().collect::<Vec<_>>().into_iter() {
        core.simulation.configure_player(player_id, |a| {
            let mut clothes = crate::clothing::State::starter(a.view.id as u32);
            clothes.set(0, vec![203 | (18 << 14)]);
            let mut torso = clothes.layers[1].clone();
            torso.push(203 | (6 << 14));
            clothes.set(1, torso);
            let mut legs = clothes.layers[2].clone();
            legs.push(203 | (7 << 14));
            clothes.set(2, legs);
            let mut feet = clothes.layers[3].clone();
            feet.pop();
            feet.push(203 | (8 << 14));
            clothes.set(3, feet);
            a.view.clothes = (&clothes).into();
            a.clothing = Some(clothes);
            a.vitals = Default::default();
            a.view.vitals = (&a.vitals).into();
            a.vital_sounds = None;
            a.view.inventory = crate::inventory::Inventory::default();
            a.view.inventory.add_slot(0, 9, 10);
            a.view.yaw = -std::f32::consts::FRAC_PI_2;
            a.view.pitch = -0.15;
        })?;
    }
    core.save()
}
impl Core {
    pub(crate) fn update_vital_notices(&mut self) {
        if let Err(error) =
            self.run_player_update(crate::simulation::physiology::Pass::VitalNotices)
        {
            self.simulation_error = Some(error);
        }
    }
    #[cfg(test)]
    pub(crate) fn update_vitals(&mut self) {
        if let Err(error) = self.run_player_update(crate::simulation::physiology::Pass::Vitals) {
            self.simulation_error = Some(error);
        }
    }
}
