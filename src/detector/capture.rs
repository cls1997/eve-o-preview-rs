use crate::{
    pipeline::Slot,
    platform::{Desktop, Source, WindowCapturer},
    runtime::State,
};
use parking_lot::Mutex;
use std::collections::HashMap;

struct Session {
    device: Desktop,
    slot: Slot,
    users: usize,
}
#[derive(Default)]
pub struct Pool(Mutex<HashMap<String, Session>>);
pub struct Lease {
    state: State,
    id: String,
    pub slot: Slot,
}
impl Lease {
    pub fn acquire(state: &State, s: &Source, fps: u32) -> Result<Self, String> {
        let mut pool = state.pool.0.lock();
        if !pool.contains_key(&s.id) {
            let slot = Slot::default();
            let device = Desktop::start(s, slot.clone(), fps)?;
            pool.insert(
                s.id.clone(),
                Session {
                    device,
                    slot,
                    users: 0,
                },
            );
            state
                .data
                .lock()
                .captures
                .insert(s.id.clone(), "WGC".into());
        }
        let entry = pool.get_mut(&s.id).unwrap();
        entry.users += 1;
        Ok(Self {
            state: state.clone(),
            id: s.id.clone(),
            slot: entry.slot.clone(),
        })
    }
    pub fn finished(&self) -> bool {
        self.state.pool.0.lock()[&self.id].device.finished()
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        let mut pool = self.state.pool.0.lock();
        let session = pool.get_mut(&self.id).unwrap();
        session.users -= 1;
        if session.users == 0 {
            pool.remove(&self.id);
            self.state.data.lock().captures.remove(&self.id);
        }
    }
}
