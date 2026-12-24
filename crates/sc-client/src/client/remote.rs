use super::*;
use crate::visits::{Tiles, Visits};
use sc_world::horizon::{COMPRESSED_LIMIT, FRAGMENT, IN_FLIGHT, Reply, Samples, Tile, TileKey};
use std::{collections::HashSet, sync::Arc};

struct Pending {
    key: TileKey,
    start: Instant,
    cached: Option<Arc<Tile>>,
    revision: u64,
    total: u16,
    data: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Remote {
    next: u64,
    window: Vec<TileKey>,
    pending: HashMap<u64, Pending>,
    verified: Tiles,
    changed: bool,
    revision: u64,
    wake: Option<Instant>,
    retry: HashMap<TileKey, Instant>,
    starts: VecDeque<Instant>,
}

impl Remote {
    fn mark_changed(&mut self, changed: bool) {
        if changed {
            self.changed = true;
            self.revision = self.revision.wrapping_add(1);
        }
    }
    pub(super) fn reset(&mut self) {
        self.window.clear();
        self.pending.clear();
        let had = !self.verified.is_empty();
        self.verified.clear();
        self.mark_changed(had);
        self.wake = None;
        self.retry.clear();
    }
    fn request(
        &mut self,
        keys: &[TileKey],
        warm: &Tiles,
        ready: bool,
        now: Instant,
    ) -> Option<ClientMessage> {
        let mut cancel = Vec::new();
        if self.window != keys {
            self.wake = None;
            self.window.clear();
            self.window.extend_from_slice(keys);
            let wanted: HashSet<_> = keys.iter().copied().collect();
            let before = self.verified.len();
            self.verified.retain(|key, _| wanted.contains(key));
            self.mark_changed(self.verified.len() != before);
            self.retry.retain(|key, _| wanted.contains(key));
            self.pending.retain(|&id, p| {
                if wanted.contains(&p.key) {
                    return true;
                }
                cancel.push(id);
                false
            });
        }
        if self.wake.is_some_and(|deadline| now < deadline) {
            return None;
        }
        self.pending.retain(|&id, p| {
            if now.duration_since(p.start) < Duration::from_secs(10) {
                return true;
            }
            cancel.push(id);
            false
        });
        let mut requests = Vec::new();
        while self
            .starts
            .front()
            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(1))
        {
            self.starts.pop_front();
        }
        if ready && self.starts.len() < 64 && self.pending.len() < IN_FLIGHT {
            self.retry.retain(|_, until| *until > now);
            for &key in keys {
                if self.pending.len() >= IN_FLIGHT || self.starts.len() >= 64 {
                    break;
                }
                if self.retry.contains_key(&key) || self.pending.values().any(|p| p.key == key) {
                    continue;
                }
                self.next += 1;
                let cached = self.verified.get(&key).or_else(|| warm.get(&key)).cloned();
                let revision = cached
                    .as_ref()
                    .and_then(|t| t.samples.content_revision().ok())
                    .unwrap_or(0);
                self.pending.insert(
                    self.next,
                    Pending {
                        key,
                        start: now,
                        cached,
                        revision: 0,
                        total: 0,
                        data: Vec::new(),
                    },
                );
                self.starts.push_back(now);
                requests.push((self.next, key, revision));
            }
            // No replies can arrive while the entire window is on cooldown.
            if self.pending.is_empty() && self.retry.len() == keys.len() {
                self.wake = self.retry.values().min().copied();
            }
        }
        (!requests.is_empty() || !cancel.is_empty())
            .then_some(ClientMessage::HorizonRequest { requests, cancel })
    }
    pub(super) fn receive(&mut self, id: u64, reply: Reply, visits: &mut Visits, now: Instant) {
        let Some(mut p) = self.pending.remove(&id) else {
            return;
        };
        let key = p.key;
        self.retry.insert(key, now + Duration::from_secs(2));
        let tile = match reply {
            Reply::Busy => return,
            Reply::Missing => {
                let removed = self.verified.remove(&key).is_some();
                self.mark_changed(removed);
                self.retry.insert(key, now + Duration::from_secs(10));
                return;
            }
            Reply::Unchanged if p.data.is_empty() => p.cached,
            Reply::Unchanged => return,
            Reply::Part {
                revision,
                total,
                offset,
                bytes,
            } => {
                if revision == 0
                    || bytes.is_empty()
                    || bytes.len() > FRAGMENT
                    || usize::from(total) > COMPRESSED_LIMIT
                    || usize::from(offset) != p.data.len()
                    || p.data.len() + bytes.len() > usize::from(total)
                    || (offset != 0 && (revision, total) != (p.revision, p.total))
                {
                    return;
                }
                p.data.extend(bytes);
                if p.data.len() < usize::from(total) {
                    p.revision = revision;
                    p.total = total;
                    self.pending.insert(id, p);
                    return;
                }
                let Ok(samples) = Samples::decompress(&p.data) else {
                    return;
                };
                if samples.content_revision().ok() != Some(revision) {
                    return;
                }
                let tile = Arc::new(Tile {
                    key,
                    revision,
                    samples,
                });
                visits.remember(tile.clone());
                Some(tile)
            }
        };
        if let Some(tile) = tile {
            let rev = tile.revision;
            let updated = self
                .verified
                .insert(key, tile)
                .is_none_or(|old| old.revision != rev);
            self.mark_changed(updated);
            self.retry.insert(key, now + Duration::from_secs(30));
        }
    }
}

impl Client {
    pub fn pull_horizon(&mut self, keys: &[TileKey], ready: bool) {
        if let Some(io) = &mut self.io
            && let Some(msg) = self
                .horizon
                .request(keys, &self.visits.warm, ready, Instant::now())
            && let Err(e) = io.send(&msg)
        {
            self.send_error = Some(e);
        }
    }
    pub fn take_horizon_changes(&mut self) -> bool {
        std::mem::take(&mut self.visits.changed) | std::mem::take(&mut self.horizon.changed)
    }

    pub fn server_tiles(&self) -> &Tiles {
        &self.horizon.verified
    }

    pub fn server_tiles_revision(&self) -> u64 {
        self.horizon.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_world::terrain::Chunk;
    #[test]
    fn cold_reassembly_warm_validation_and_cancel_are_isolated() {
        let key = TileKey::at(IVec2::ZERO, 1);
        let mut visits = Visits::default();
        let mut remote = Remote::default();
        let now = Instant::now();
        let samples = Samples::from_chunk(&Chunk::empty());
        let revision = samples.content_revision().unwrap();
        let data = samples.compress().unwrap();
        let part = |a: usize, b: usize| Reply::Part {
            revision,
            total: data.len() as u16,
            offset: a as u16,
            bytes: data[a..b].to_vec(),
        };
        let Some(ClientMessage::HorizonRequest { requests, .. }) =
            remote.request(&[key], &visits.warm, true, now)
        else {
            panic!()
        };
        assert_eq!(requests, [(1, key, 0)]);
        remote.receive(1, part(0, 2), &mut visits, now);
        assert!(remote.verified.is_empty());
        remote.receive(1, part(2, data.len()), &mut visits, now);
        assert_eq!(remote.verified[&key].samples, samples);
        assert_eq!(remote.revision, 1);
        assert!(visits.visible.is_empty() && visits.current.is_empty());
        remote.reset();
        assert_eq!(remote.revision, 2);
        let Some(ClientMessage::HorizonRequest { requests, .. }) =
            remote.request(&[key], &visits.warm, true, now)
        else {
            panic!()
        };
        assert_eq!(requests, [(2, key, revision)]);
        assert!(remote.verified.is_empty());
        remote.receive(2, Reply::Unchanged, &mut visits, now);
        assert!(remote.verified.contains_key(&key));
        assert_eq!(remote.revision, 3);
        assert!(remote.request(&[key], &visits.warm, true, now).is_none());
        assert!(remote.wake.is_some());
        remote.request(&[key], &visits.warm, true, now + Duration::from_secs(31));
        remote.receive(3, Reply::Unchanged, &mut visits, now + Duration::from_secs(31));
        assert_eq!(remote.revision, 3);
        remote.request(&[key], &visits.warm, true, now + Duration::from_secs(62));
        let Some(ClientMessage::HorizonRequest { cancel, .. }) =
            remote.request(&[], &visits.warm, false, now + Duration::from_secs(62))
        else {
            panic!()
        };
        assert_eq!(cancel, [4]);
        assert_eq!(remote.revision, 4);
        remote.receive(4, part(0, data.len()), &mut visits, now);
        assert!(remote.verified.is_empty());
    }
    #[test]
    fn movement_cancels_only_departing_keys_and_reentry_uses_fresh_ids() {
        let mut remote = Remote::default();
        let warm = Tiles::new();
        let now = Instant::now();
        let keys = [
            TileKey::at(IVec2::ZERO, 1),
            TileKey::at(IVec2::splat(16), 1),
        ];
        let msg = remote.request(&keys, &warm, true, now).unwrap();
        let bytes = serde_json::to_vec(&msg).unwrap();
        assert!(
            matches!(serde_json::from_slice(&bytes).unwrap(), ClientMessage::HorizonRequest{requests,..} if requests.len()==2)
        );
        let Some(ClientMessage::HorizonRequest { requests, cancel }) =
            remote.request(&keys[..1], &warm, true, now)
        else {
            panic!()
        };
        assert_eq!(cancel, [2]);
        assert!(requests.is_empty() && remote.pending.contains_key(&1));
        remote.request(&keys, &warm, true, now);
        assert!(remote.pending.contains_key(&3) && !remote.pending.contains_key(&2));
    }

    #[test]
    fn rejects_out_of_order_and_forged_revisions_and_times_out() {
        let mut visits = Visits::default();
        let mut remote = Remote::default();
        let now = Instant::now();
        let key = TileKey::at(IVec2::ZERO, 1);
        let bytes = Samples::default().compress().unwrap();
        for offset in [1, 0] {
            remote.reset();
            remote.request(&[key], &visits.warm, true, now);
            remote.receive(
                remote.next,
                Reply::Part {
                    revision: 1,
                    total: bytes.len() as u16 + offset,
                    offset,
                    bytes: bytes.clone(),
                },
                &mut visits,
                now,
            );
            assert!(remote.verified.is_empty() && visits.warm.is_empty());
        }
        remote.reset();
        remote.request(&[key], &visits.warm, true, now);
        remote.request(&[key], &visits.warm, false, now + Duration::from_secs(11));
        assert!(remote.pending.is_empty());
    }
}
