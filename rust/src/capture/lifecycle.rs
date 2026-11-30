use std::time::{Duration, Instant};

pub(super) const SHOT_TIMEOUT: Duration = Duration::from_secs(8);

/// Matches a game's queued render command to one shutter invocation.
pub(super) struct DispatchTicket {
    expires_at: Instant,
    submitted: Option<u64>,
    early: Vec<EarlyDispatch>,
    claimed: bool,
    preview_submitting: bool,
}

struct EarlyDispatch {
    command: u64,
    returned: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ShotId(u64);

enum Render<D> {
    Reserved,
    Queued {
        context: usize,
        draw: D,
        ticket: DispatchTicket,
    },
    Drawing,
    Complete(bool),
}

#[derive(PartialEq)]
enum Save {
    Waiting,
    Saving,
    Returned,
}

struct Shot<D, E> {
    id: ShotId,
    scene: usize,
    owner: usize,
    texture: usize,
    save: Save,
    effects: Option<E>,
    render: Render<D>,
}

pub(crate) enum Readback<E> {
    Unrelated,
    Uncorrected,
    Corrected(E),
}

/// A native save owns the reusable texture until its callback has returned.
/// A render timeout only stops matching commands. It cannot cancel a native save.
pub(crate) struct ShotLifecycle<D, E> {
    next: u64,
    active: Option<Shot<D, E>>,
}

impl<D, E> Default for ShotLifecycle<D, E> {
    fn default() -> Self {
        Self {
            next: 0,
            active: None,
        }
    }
}

impl<D: Copy, E> ShotLifecycle<D, E> {
    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub(crate) fn readback_is_safe(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|shot| matches!(shot.render, Render::Reserved | Render::Complete(_)))
    }

    pub(crate) fn cancel_unsubmitted(&mut self) -> bool {
        if self
            .active
            .as_ref()
            .is_some_and(|shot| matches!(shot.render, Render::Reserved))
        {
            self.active = None;
            return true;
        }
        false
    }

    pub(crate) fn finish_submission(&mut self) {
        if let Some(shot) = self.active.as_mut()
            && matches!(&shot.render, Render::Queued { ticket, .. } if ticket.submitted.is_none())
        {
            shot.render = Render::Complete(false);
        }
    }

    pub(crate) fn awaiting_uncorrected_dispatch(&self) -> bool {
        self.active.as_ref().is_some_and(|shot| {
            matches!(&shot.render, Render::Queued { ticket, .. } if ticket.submitted.is_some() || ticket.preview_submitting)
        })
    }

    pub(crate) fn track_preview_submission(&mut self, id: ShotId) {
        if let Some(shot) = self.active.as_mut().filter(|shot| shot.id == id)
            && let Render::Queued { ticket, .. } = &mut shot.render
        {
            ticket.preview_submitting = true;
        }
    }

    pub(crate) fn begin_uncorrected_dispatch(&mut self, command: u64) -> Option<ShotId> {
        let shot = self.active.as_mut()?;
        if !matches!(&shot.render, Render::Queued { ticket, .. } if ticket.submitted == Some(command))
        {
            return None;
        }
        shot.render = Render::Drawing;
        Some(shot.id)
    }

    pub(crate) fn observe_early_dispatch(&mut self, command: u64) -> Option<ShotId> {
        let shot = self.active.as_mut()?;
        let Render::Queued { ticket, .. } = &mut shot.render else {
            return None;
        };
        if !ticket.preview_submitting || ticket.submitted.is_some() {
            return None;
        }
        ticket.observe_early(command);
        Some(shot.id)
    }

    pub(crate) fn finish_early_dispatch(&mut self, id: ShotId, command: u64) {
        if let Some(shot) = self.active.as_mut().filter(|shot| shot.id == id)
            && let Render::Queued { ticket, .. } = &mut shot.render
            && let Some(early) = ticket
                .early
                .iter_mut()
                .find(|early| early.command == command)
        {
            early.returned = true;
            if ticket.submitted == Some(command) {
                shot.render = Render::Complete(false);
            }
        }
    }

    pub(crate) fn reserve(
        &mut self,
        scene: usize,
        owner: usize,
        texture: usize,
        effects: E,
    ) -> Option<ShotId> {
        if self.active.is_some() {
            return None;
        }
        self.next = self.next.wrapping_add(1);
        let id = ShotId(self.next);
        self.active = Some(Shot {
            id,
            scene,
            owner,
            texture,
            save: Save::Waiting,
            effects: Some(effects),
            render: Render::Reserved,
        });
        Some(id)
    }

    pub(crate) fn effects(&self, scene: usize, texture: usize) -> Option<&E> {
        let shot = self.active.as_ref()?;
        (shot.scene == scene && shot.texture == texture && matches!(shot.render, Render::Reserved))
            .then_some(shot.effects.as_ref()?)
    }

    pub(crate) fn queue(
        &mut self,
        scene: usize,
        texture: usize,
        context: usize,
        now: Instant,
        draw: D,
    ) -> Option<ShotId> {
        self.effects(scene, texture)?;
        let shot = self.active.as_mut()?;
        shot.render = Render::Queued {
            context,
            draw,
            ticket: DispatchTicket::new(now),
        };
        Some(shot.id)
    }

    pub(crate) fn submit(&mut self, id: ShotId, now: Instant, context: usize, command: u64) {
        if let Some(shot) = self.active.as_mut().filter(|shot| shot.id == id)
            && let Render::Queued {
                context: expected,
                ticket,
                ..
            } = &mut shot.render
            && context == *expected
        {
            ticket.submit(now, command);
            ticket.preview_submitting = false;
            // After receiving the exact native ticket, only that ticket's
            // early dispatch could settle the target's ownership.
            ticket.early.retain(|entry| entry.command == command);
            if ticket.submitted == Some(command)
                && ticket
                    .early
                    .iter()
                    .any(|early| early.command == command && early.returned)
            {
                shot.render = Render::Complete(false);
            }
        }
    }

    pub(crate) fn awaiting_dispatch(&self, now: Instant) -> bool {
        self.active.as_ref().is_some_and(
            |shot| matches!(&shot.render, Render::Queued { ticket, .. } if ticket.can_match(now)),
        )
    }

    pub(crate) fn begin_dispatch(
        &mut self,
        scene: usize,
        now: Instant,
        command: u64,
    ) -> Option<(ShotId, D)> {
        let shot = self.active.as_mut().filter(|shot| shot.scene == scene)?;
        let Render::Queued { draw, ticket, .. } = &mut shot.render else {
            return None;
        };
        if !ticket.claim(now, command, false) {
            return None;
        }
        let draw = *draw;
        shot.render = Render::Drawing;
        Some((shot.id, draw))
    }

    pub(crate) fn finish_dispatch(&mut self, id: ShotId, corrected: bool) {
        if let Some(shot) = self.active.as_mut().filter(|shot| shot.id == id)
            && matches!(shot.render, Render::Drawing)
        {
            shot.render = Render::Complete(corrected);
            if shot.save == Save::Returned {
                self.active = None;
            }
        }
    }

    pub(crate) fn begin_save(&mut self, owner: usize) -> Option<ShotId> {
        let shot = self
            .active
            .as_mut()
            .filter(|shot| shot.owner == owner && shot.save == Save::Waiting)?;
        shot.save = Save::Saving;
        Some(shot.id)
    }

    pub(crate) fn readback(&mut self, id: ShotId, texture: usize) -> Readback<E> {
        let Some(shot) = self
            .active
            .as_mut()
            .filter(|shot| shot.id == id && shot.save == Save::Saving && shot.texture == texture)
        else {
            return Readback::Unrelated;
        };
        let Some(effects) = shot.effects.take() else {
            return Readback::Unrelated;
        };
        if matches!(shot.render, Render::Complete(true)) {
            Readback::Corrected(effects)
        } else {
            Readback::Uncorrected
        }
    }

    pub(crate) fn finish_save(&mut self, id: ShotId) {
        let Some(shot) = self
            .active
            .as_mut()
            .filter(|shot| shot.id == id && shot.save == Save::Saving)
        else {
            return;
        };
        if matches!(shot.render, Render::Drawing) {
            shot.save = Save::Returned;
        } else {
            self.active = None;
        }
    }
}

impl DispatchTicket {
    pub fn new(now: Instant) -> Self {
        Self {
            expires_at: now + SHOT_TIMEOUT,
            submitted: None,
            early: Vec::new(),
            claimed: false,
            preview_submitting: false,
        }
    }

    pub fn expired(&self, now: Instant) -> bool {
        now >= self.expires_at
    }

    pub(crate) fn can_match(&self, now: Instant) -> bool {
        !self.claimed && !self.expired(now)
    }

    pub fn submit(&mut self, now: Instant, ticket: u64) {
        if ticket & 0x8000_0000 != 0 {
            return;
        }
        if self.submitted.is_some() {
            self.claimed = true;
            return;
        }
        if self.early.iter().any(|early| early.command == ticket) || now >= self.expires_at {
            self.claimed = true;
        }
        self.submitted = Some(ticket);
    }

    pub fn claim(&mut self, now: Instant, ticket: u64, restore_pending: bool) -> bool {
        if !self.can_match(now) {
            return false;
        }
        match self.submitted {
            None => {
                self.observe_early(ticket);
                false
            }
            Some(submitted) if submitted == ticket && !restore_pending => {
                self.claimed = true;
                true
            }
            Some(_) => false,
        }
    }

    fn observe_early(&mut self, command: u64) -> bool {
        if self.early.iter().any(|early| early.command == command) {
            return true;
        }
        if !self.preview_submitting && self.early.len() >= 64 {
            self.claimed = true;
            return false;
        }
        self.early.push(EarlyDispatch {
            command,
            returned: false,
        });
        true
    }
}
