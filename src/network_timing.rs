//! Measured echo RTT, independent of snapshot age, simulation ticks or clock sync.
use bevy::platform::time::Instant;
pub struct RoundTrip {
    origin: Instant,
    next: f64,
    serial: u64,
    pending: Option<(u64, f64)>,
    sample: Option<(f64, f64)>,
}
impl Default for RoundTrip {
    fn default() -> Self {
        Self {
            origin: Instant::now(),
            next: 0.,
            serial: 0,
            pending: None,
            sample: None,
        }
    }
}
impl RoundTrip {
    pub fn now(&self) -> f64 {
        self.origin.elapsed().as_secs_f64()
    }
    pub fn probe(&mut self, now: f64) -> Option<u64> {
        if now < self.next || self.pending.is_some_and(|(_, sent)| now - sent < 3.) {
            return None;
        }
        self.serial = self.serial.wrapping_add(1);
        self.pending = Some((self.serial, now));
        self.next = now + 1.;
        Some(self.serial)
    }
    pub fn receive(&mut self, nonce: u64, now: f64) {
        if let Some((id, sent)) = self.pending
            && id == nonce
        {
            self.pending = None;
            let elapsed = now - sent;
            if (0. ..=3.).contains(&elapsed) {
                self.sample = Some((elapsed * 1000., now));
            }
        }
    }
    pub fn milliseconds(&self, now: f64) -> Option<f64> {
        self.sample
            .filter(|(_, at)| now - at < 5.)
            .map(|(ms, _)| ms)
    }
}
#[cfg(test)]
#[test]
fn echo_measurement_is_bounded_rejects_old_nonces_and_expires() {
    let mut r = RoundTrip::default();
    let first = r.probe(0.).unwrap();
    assert_eq!(r.probe(0.5), None);
    r.receive(first + 1, 0.1);
    assert_eq!(r.milliseconds(0.1), None);
    r.receive(first, 0.133);
    assert!((r.milliseconds(0.2).unwrap() - 133.).abs() < 1e-9);
    let second = r.probe(1.).unwrap();
    r.receive(first, 1.5);
    assert_eq!(r.probe(2.), None);
    r.receive(second, 1.2);
    assert!((r.milliseconds(1.3).unwrap() - 200.).abs() < 1e-9);
    assert_eq!(r.milliseconds(6.3), None);
}
