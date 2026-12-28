//! Original year progression, season curves and load-cached day boundaries.
use serde::{Deserialize, Serialize};
pub const YEAR_DAYS: [f32; 9] = [8., 12., 16., 20., 24., 32., 48., 64., 96.];
pub const MAX_YEAR: f32 = 0.999;

fn norm(x: f32) -> f32 {
    x - x.floor()
}
fn interval(a: f32, b: f32) -> f32 {
    norm(b - a)
}
fn midpoint(a: f32, b: f32) -> f32 {
    norm(a + interval(a, b) * 0.5)
}
fn starts(year: f32) -> [f32; 4] {
    let season = norm(year - 0.125);
    let angle = std::f32::consts::PI * 2. * season;
    let cosine = f64::from(angle).cos() as f32;
    let daylight = 0.2 + (0.4 - 0.2) * (0.5 + 0.5 * cosine);
    let transition = (1. - (daylight + 0.4)) / 2.;
    let day = 0.3;
    let dusk = norm(day + daylight);
    [norm(day - transition), day, dusk, norm(dusk + transition)]
}
fn curve(year: f32) -> i32 {
    let points = [
        [0., 0.],
        [0.125, 0.],
        [0.25, 0.],
        [0.375, -4.],
        [0.5, -12.],
        [0.625, -24.],
        [0.75, -12.],
        [0.875, -4.],
        [1., 0.],
    ];
    let i = points
        .iter()
        .position(|p| p[0] > year)
        .unwrap_or(points.len());
    let v = if i == 0 {
        points[0][1]
    } else if i == points.len() {
        points[8][1]
    } else {
        let a = points[i - 1];
        let b = points[i];
        a[1] + (b[1] - a[1]) * ((year - a[0]) / (b[0] - a[0])).clamp(0., 1.)
    };
    v.round_ties_even() as i32
}
pub fn season_progress(year: f32) -> (u8, f32) {
    let phase = norm(year) * 4.;
    (phase as u8, phase.fract())
}
fn season(year: f32) -> (u8, f32, String) {
    let (season, fraction) = season_progress(year);
    let prefix = if fraction < 0.25 {
        "Early "
    } else if fraction >= 0.75 {
        "Late "
    } else {
        ""
    };
    (
        season,
        fraction,
        format!(
            "{prefix}{}",
            ["Summer", "Autumn", "Winter", "Spring"][season as usize]
        ),
    )
}
fn day_time(elapsed: f64, bounds: [f32; 4], offset: f64, mode: u8, enabled: bool) -> (f64, f32) {
    let [dawn, day, dusk, night] = bounds;
    let age = (elapsed + (offset + f64::from(day)) * 1200.) / 1200.;
    let time = if !enabled {
        midpoint(day, dusk)
    } else {
        match mode {
            0 => (age - age.floor()) as f32,
            1 => midpoint(day, dusk),
            2 => midpoint(night, dawn),
            3 => midpoint(dawn, day),
            4 => midpoint(dusk, night),
            _ => midpoint(day, dusk),
        }
    };
    (age, time)
}
pub fn light(time: f32, bounds: [f32; 4]) -> f32 {
    let [dawn, day, dusk, night] = bounds;
    if interval(night, time) < interval(night, dawn) {
        0.
    } else if interval(dawn, time) < interval(dawn, day) {
        interval(dawn, time) / interval(dawn, day)
    } else if interval(day, time) < interval(day, dusk) {
        1.
    } else {
        1. - interval(dusk, time) / interval(dusk, night)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Period {
    Dawn,
    Noon,
    Dusk,
    Midnight,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct View {
    pub year: f32,
    pub season: u8,
    pub time_of_season: f32,
    pub name: String,
    pub season_temperature: i32,
    pub season_humidity: i32,
    pub day: f64,
    pub time_of_day: f32,
    pub sky: f32,
    pub moon: i32,
    pub starts: [f32; 4],
    pub offset: f64,
    pub mode: u8,
    pub time_enabled: bool,
}
impl Default for View {
    fn default() -> Self {
        State::default().view(0.)
    }
}
impl View {
    pub fn sky_at(&self, elapsed: f64) -> f32 {
        light(
            day_time(
                elapsed,
                self.starts,
                self.offset,
                self.mode,
                self.time_enabled,
            )
            .1,
            self.starts,
        )
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub year: f32,
    pub year_days: f32,
    pub changing: bool,
    pub mode: u8,
    pub offset: f64,
    pub time_enabled: bool,
    #[serde(skip)]
    pub starts: [f32; 4],
    #[serde(skip)]
    pub game_time: f64,
}
impl Default for State {
    fn default() -> Self {
        Self {
            year: 0.125,
            year_days: 24.,
            changing: true,
            mode: 0,
            offset: 0.,
            time_enabled: true,
            starts: starts(0.125),
            game_time: 0.,
        }
    }
}
impl State {
    pub fn apply_seasons(&mut self, rules: &crate::world_rules::Rules) {
        self.changing = rules.changing_seasons;
        self.year_days = rules.year_days;
        self.year = rules.year;
        self.starts = starts(self.year);
    }

    pub fn next_period(&mut self, elapsed: f64) -> Period {
        let time = self.view(elapsed).time_of_day;
        let [dawn, day, dusk, night] = self.starts;
        let targets = [
            midpoint(dawn, day),
            midpoint(day, dusk),
            midpoint(dusk, night),
            midpoint(night, dawn),
        ];
        let distances = targets.map(|target| interval(time, target));
        let mut index = 0;
        let mut minimum = f32::INFINITY;
        for (i, distance) in distances.iter().enumerate() {
            if *distance < minimum {
                minimum = *distance;
                index = i;
            }
        }
        self.offset += f64::from(distances[index]);
        [Period::Dawn, Period::Noon, Period::Dusk, Period::Midnight][index]
    }
    pub fn valid(&self) -> bool {
        self.year.is_finite()
            && (0. ..=1.).contains(&self.year)
            && self.year_days.is_finite()
            && self.year_days > 0.
            && self.offset.is_finite()
            && self.mode <= 4
    }
    /// Loading time-of-day recomputes day starts; simulation clock is session-local.
    pub fn reload(&mut self) {
        self.starts = starts(self.year);
        self.game_time = 0.;
    }
    pub fn advance(&mut self, dt: f32) {
        self.game_time += f64::from(dt);
        self.update_at(self.game_time, dt);
    }
    fn update_at(&mut self, time: f64, dt: f32) {
        if self.changing && sc_core::periodic(time, dt, 10., 5.) {
            let duration = self.year_days * 1200.;
            self.year = norm(self.year + 10. / duration);
        }
    }
    pub fn view(&self, elapsed: f64) -> View {
        let (season, time_of_season, name) = season(self.year);
        let (day, time_of_day) = day_time(
            elapsed,
            self.starts,
            self.offset,
            self.mode,
            self.time_enabled,
        );
        let moon = ((day - 0.5 + 5.).floor() as i32).rem_euclid(8);
        View {
            year: self.year,
            season,
            time_of_season,
            name,
            season_temperature: curve(self.year),
            season_humidity: 0,
            day,
            time_of_day,
            sky: light(time_of_day, self.starts),
            moon,
            starts: self.starts,
            offset: self.offset,
            mode: self.mode,
            time_enabled: self.time_enabled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify() -> Result<serde_json::Value, String> {
        #[derive(Deserialize)]
        struct Lookup {
            elapsed: f64,
            state: View,
        }
        #[derive(Deserialize)]
        struct Frame {
            game_time: f64,
            elapsed: f64,
            state: View,
        }
        #[derive(Deserialize)]
        struct Trace {
            name: String,
            initial_year: f32,
            year_days: f32,
            changing: bool,
            dt: f32,
            frames: Vec<Frame>,
        }
        #[derive(Deserialize)]
        struct Cached {
            elapsed: f64,
            before_reload: View,
            after_reload: View,
        }
        #[derive(Deserialize)]
        struct Reference {
            grid: Vec<View>,
            lookups: Vec<Lookup>,
            traces: Vec<Trace>,
            cached: Vec<Cached>,
        }
        let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
            sc_core::test_fixtures::include_fixture_bytes!("calendar24/reference.json.gz"),
        ))
        .map_err(|e| e.to_string())?;
        let mut differences = Vec::new();
        let mut frames = 0;
        for (i, v) in data.grid.iter().enumerate() {
            let mut s = State {
                year: v.year,
                ..Default::default()
            };
            s.reload();
            if s.view(0.) != *v {
                differences.push(format!("grid {i}: {:?} vs {v:?}", s.view(0.)));
            }
        }
        for (i, l) in data.lookups.iter().enumerate() {
            let v = &l.state;
            let mut s = State {
                year: v.year,
                mode: v.mode,
                offset: v.offset,
                time_enabled: v.time_enabled,
                ..Default::default()
            };
            s.reload();
            if s.view(l.elapsed) != *v {
                differences.push(format!("lookup {i}: {:?} vs {v:?}", s.view(l.elapsed)));
            }
        }
        for t in &data.traces {
            let mut s = State {
                year: t.initial_year,
                year_days: t.year_days,
                changing: t.changing,
                ..Default::default()
            };
            s.reload();
            let mut elapsed = 0.;
            for (i, f) in t.frames.iter().enumerate() {
                elapsed += f64::from(t.dt);
                s.update_at(f.game_time, t.dt);
                if elapsed != f.elapsed || s.view(elapsed) != f.state {
                    differences.push(format!(
                        "trace {} frame {i}: {:?} vs {:?}",
                        t.name,
                        s.view(elapsed),
                        f.state
                    ));
                }
                frames += 1;
            }
        }
        for (i, c) in data.cached.iter().enumerate() {
            let mut s = State {
                year: 0.625,
                ..Default::default()
            };
            if s.view(c.elapsed) != c.before_reload {
                differences.push(format!("cached {i} before"));
            }
            s.reload();
            if s.view(c.elapsed) != c.after_reload {
                differences.push(format!("cached {i} after"));
            }
        }
        Ok(
            serde_json::json!({"grid":data.grid.len(),"lookups":data.lookups.len(),"traces":data.traces.len(),"frames":frames,"reload_pairs":data.cached.len(),"differences":differences}),
        )
    }

    #[test]
    fn original_year_climate_clock_and_load_cache() {
        let r = verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
