//! Native phase/publication boundary for shared authority time schedules.
use crate::{
    authority::Core,
    simulation::{
        Frame,
        timeflow::{self, Operation},
    },
};
use std::collections::BTreeMap;
impl Core {
    fn time_action(&mut self, operation: Operation) -> Result<timeflow::Events, String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let mut players = BTreeMap::new();
        if operation.needs_players() {
            for id in &self.connected {
                players.insert(
                    *id,
                    self.players
                        .remove(id)
                        .ok_or("Connected time participant is missing")?,
                );
            }
        }
        let output = self.simulation.timeflow(timeflow::Batch {
            operation,
            players,
            frame: Frame {
                tick: self.tick,
                age: self.elapsed,
                game_time: self.calendar.game_time,
                dt: self.sim_dt,
            },
            state: timeflow::WorldTime {
                elapsed: self.elapsed,
                calendar: std::mem::take(&mut self.calendar),
                weather: std::mem::replace(&mut self.weather, crate::weather::State::new(0)),
                policy: std::mem::take(&mut self.clock),
            },
        })?;
        self.players.extend(output.players);
        self.tick = output.frame.tick;
        self.elapsed = output.state.elapsed;
        self.sim_dt = output.frame.dt;
        self.calendar = output.state.calendar;
        self.weather = output.state.weather;
        self.clock = output.state.policy;
        if let Some(error) = output.events.error {
            return Err(error);
        }
        Ok(output.events)
    }
    pub(crate) fn advance_tick(&mut self) -> Result<Vec<u64>, String> {
        self.time_action(Operation::Tick)
            .map(|events| events.expired)
    }
    pub(crate) fn world_active(&mut self) -> Result<bool, String> {
        self.time_action(Operation::Activity)
            .map(|events| events.active)
    }
    pub(crate) fn next_clock_step(&mut self, completed: u32) -> Result<bool, String> {
        self.time_action(Operation::Next { completed })
            .map(|events| events.simulate)
    }
    pub(crate) fn prepare_environment(&mut self) -> Result<crate::calendar::View, String> {
        self.time_action(Operation::PrepareEnvironment)?
            .environment
            .ok_or_else(|| "Environment projection is missing".into())
    }
    pub(crate) fn finish_environment(&mut self, season: u8) -> Result<(), String> {
        self.time_action(Operation::FinishEnvironment { season })
            .map(|_| ())
    }
    pub(crate) fn cycle_period(&mut self) -> Result<crate::calendar::Period, String> {
        self.time_action(Operation::CyclePeriod)?
            .period
            .ok_or_else(|| "Calendar period result is missing".into())
    }
}
