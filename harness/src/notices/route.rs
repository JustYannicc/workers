//! Who gets told, and how it goes on until somebody has seen it: one sound, on
//! one device, and never left to a guess. A device that was asked has to say
//! that it showed the notice; what the person did not react to goes to the
//! phone too; and what nobody could be told rings on the first device that is
//! there again.

use super::Kind;
use super::decide::{Action, DAY_MS, Device, IN_USE_MS, MARGIN_MS, Presence, State, THERE_MS};
use super::open::{Asked, Open};
use super::phone::{self, Answer, Behind, Line, Op};

/// How long a console has to say that it showed a notice.
pub(crate) const SHOWN_MS: i64 = 10_000;
/// The phone gets what nobody reacted to for this long.
pub(crate) const REACTION_MS: i64 = 120_000;
/// How long "done" is worth sending to the phone. The rest is for a day.
pub(crate) const DONE_WORTH_MS: i64 = 600_000;

enum Way {
    Device(String),
    Phone,
    Nobody,
}

impl State {
    /// Tell of a notice nobody was told of yet (this revision).
    pub(super) fn tell(&mut self, open: usize, now: i64, actions: &mut Vec<Action>) {
        let notice = self.open[open].notice.clone();
        // A conversation that is done and on screen makes none at all.
        let on_screen: Vec<(String, i64)> = if notice.kind.needs_person() {
            self.looking_at(&notice.session_id, now)
        } else {
            Vec::new()
        };
        let Some(last) = on_screen.iter().map(|(_, used)| *used).max() else {
            return self.ring(open, now, actions);
        };
        let at = notice.at_ms;
        let open_notice = &mut self.open[open];
        open_notice
            .shown
            .extend(on_screen.into_iter().map(|(device, _)| (device, at)));
        if open_notice.out {
            // It replaces one that is shown elsewhere.
            actions.push(Action::Show {
                notice,
                ring: None,
                all: false,
            });
        }
        self.open[open].look_at = Some(last + IN_USE_MS + 1);
        if last > at + MARGIN_MS {
            self.was_noticed(open, now, actions);
        }
    }

    /// The devices in use that have `chat` on screen, and when each was used.
    fn looking_at(&self, chat: &str, now: i64) -> Vec<(String, i64)> {
        self.devices
            .iter()
            .filter(|(_, device)| device.in_use(now) && device.chats.iter().any(|on| on == chat))
            .filter_map(|(id, device)| Some((id.clone(), device.used_at?)))
            .collect()
    }

    pub(super) fn is_on_screen(&self, chat: &str, now: i64) -> bool {
        !self.looking_at(chat, now).is_empty()
    }

    /// The person knows: the phone needn't ring for it. How a turn ended is
    /// settled with that; what waits stays until it is answered.
    fn was_noticed(&mut self, open: usize, now: i64, actions: &mut Vec<Action>) {
        let notice = &mut self.open[open];
        notice.noticed = true;
        notice.phone_at = None;
        let looked_at = notice.look_at.take().is_some() || !notice.out;
        if let Some(line) = self.phone.get_mut(&notice.notice.id) {
            line.not_needed();
        }
        let ended = matches!(notice.notice.kind, Kind::Failed | Kind::Limit);
        if ended && looked_at {
            self.close(open, now, actions);
        }
    }

    /// The phone can still be told of this revision.
    fn phone_is_a_way(&self, open: usize) -> bool {
        let open = &self.open[open];
        self.rules.there && self.rules.takes(open.notice.kind) && !self.phone_failed(open)
    }

    /// It was asked for this revision, and it is not sure to have it.
    fn phone_failed(&self, open: &Open) -> bool {
        open.phoned
            && self
                .phone
                .get(&open.notice.id)
                .is_none_or(|line| line.failed)
    }

    fn way(&self, open: usize, now: i64) -> Way {
        let notice = &self.open[open];
        let kind = notice.notice.kind;
        let last_used = |in_use: bool| {
            self.devices
                .iter()
                .filter(|(id, device)| {
                    device.shows.any(kind)
                        && !notice.tried.contains(*id)
                        && (!in_use || device.in_use(now))
                })
                .max_by_key(|(_, device)| device.used_at)
                .map(|(id, _)| id.clone())
        };
        if let Some(device) = last_used(true) {
            return Way::Device(device);
        }
        if !notice.phoned && self.phone_is_a_way(open) {
            return Way::Phone;
        }
        // Not heard of lately isn't gone: an idle console says nothing. If it
        // is gone after all, it won't say that it showed the notice.
        last_used(false)
            .or_else(|| {
                let unknown =
                    |id: &&String| !notice.tried.contains(*id) && !self.devices.contains_key(*id);
                notice.shown.keys().find(unknown).cloned()
            })
            .map_or(Way::Nobody, Way::Device)
    }

    /// Have one of them make the sound: the device in use, else the phone, else
    /// the device used last.
    pub(super) fn ring(&mut self, open: usize, now: i64, actions: &mut Vec<Action>) {
        let way = self.way(open, now);
        let kind = self.open[open].notice.kind;
        // Without a phone, what needs the person is on every console.
        let all = kind.needs_person() && !self.phone_is_a_way(open);
        let is_phone = matches!(way, Way::Phone);
        // One that is only away for now gets it when it is back. With somebody
        // at a device, that waits for them to react.
        let at_hand = matches!(&way, Way::Device(id)
            if self.devices.get(id).is_some_and(|device| device.in_use(now)));
        let phone_away = kind.needs_person()
            && self.rules.takes(kind)
            && !self.rules.there
            && !self.open[open].phoned
            && !at_hand;
        let notice = &mut self.open[open];
        notice.out = true;
        let ring = match way {
            Way::Device(device) => {
                notice.rang = true;
                notice.asked = Some(Asked {
                    device: device.clone(),
                    until: now + SHOWN_MS,
                });
                if kind.needs_person() && !notice.phoned {
                    notice.phone_at.get_or_insert(now + REACTION_MS);
                }
                Some(device)
            }
            Way::Phone | Way::Nobody => {
                notice.rang = false;
                None
            }
        };
        actions.push(Action::Show {
            notice: notice.notice.clone(),
            ring,
            all,
        });
        if is_phone || phone_away {
            self.to_phone(open, now);
        }
    }

    fn to_phone(&mut self, open: usize, now: i64) {
        let open = &mut self.open[open];
        open.phoned = true;
        open.phone_at = None;
        let notice = &open.notice;
        let worth = match notice.kind {
            Kind::Done => DONE_WORTH_MS,
            _ => DAY_MS,
        };
        self.phone
            .entry(notice.id.clone())
            .or_insert_with(|| Line::new(notice.kind, &notice.session_id))
            .send(
                notice.kind,
                &notice.session_id,
                notice.revision,
                now,
                notice.at_ms + worth,
            );
    }

    /// The waits of the open notices.
    pub(super) fn go_on(&mut self, now: i64, actions: &mut Vec<Action>) {
        let due = |at: Option<i64>| at.is_some_and(|at| at <= now);
        for open in (0..self.open.len()).rev() {
            let notice = &mut self.open[open];
            let kind = notice.notice.kind;
            if kind != Kind::NeedsYou && notice.notice.at_ms + DAY_MS <= now {
                self.close(open, now, actions);
                continue;
            }
            if due(notice.asked.as_ref().map(|asked| asked.until))
                && let Some(asked) = notice.asked.take()
            {
                notice.tried.insert(asked.device);
                self.ring(open, now, actions);
            }
            let notice = &mut self.open[open];
            if due(notice.look_at) {
                // It was on screen, and nobody was there.
                notice.look_at = None;
                let reaction = notice.notice.at_ms + REACTION_MS;
                let somebody = self.devices.values().any(|device| device.in_use(now));
                if self.phone_is_a_way(open) && !somebody {
                    self.open[open].phone_at = Some(reaction);
                } else {
                    self.ring(open, now, actions);
                }
            }
            if due(self.open[open].phone_at) {
                self.open[open].phone_at = None;
                if self.rules.takes(kind) {
                    self.to_phone(open, now);
                    let notice = &mut self.open[open];
                    if !std::mem::replace(&mut notice.out, true) {
                        actions.push(Action::Show {
                            notice: notice.notice.clone(),
                            ring: None,
                            all: false,
                        });
                    }
                }
            }
        }
    }

    /// Make the calls to the phone that are due, each with what is so now.
    pub(super) fn call_phone(&mut self, now: i64, actions: &mut Vec<Action>) {
        let ids: Vec<String> = self.phone.keys().cloned().collect();
        for id in ids {
            let rules = self.rules;
            let Some(line) = self.phone.get_mut(&id) else {
                continue;
            };
            let Some((op, revision)) = line.next(now, &rules) else {
                continue;
            };
            let (kind, session_id) = (line.kind, line.session_id.clone());
            let notice = self
                .open
                .iter()
                .map(|open| &open.notice)
                .find(|notice| op == Op::Send && notice.id == id);
            let count = notice.map(|notice| notice.members().len());
            let items = notice
                .filter(|notice| notice.kind == Kind::NeedsYou)
                .and_then(|notice| self.waits_in(&notice.session_id))
                .map(|items| {
                    let behind = items.iter().map(|(id, waiting)| Behind {
                        id: id.clone(),
                        kind: waiting.kind,
                        raised_at: waiting.raised_at,
                    });
                    behind.collect()
                });
            actions.push(Action::Phone(phone::Call {
                op,
                id,
                revision,
                kind,
                session_id,
                count: count.filter(|count| *count > 1),
                items,
            }));
        }
    }

    pub(super) fn phone_said(
        &mut self,
        id: &str,
        call: (Op, u64),
        answer: Answer,
        now: i64,
        actions: &mut Vec<Action>,
    ) {
        let Some(line) = self.phone.get_mut(id) else {
            return;
        };
        // The consoles were told when it failed first.
        let known = line.failed;
        if !line.answered(call, answer, now) || answer == Answer::Sent || known {
            return;
        }
        // What needs the person must not end in silence with a console open.
        let open = self.open.iter().position(|open| {
            open.notice.id == id
                && open.phoned
                && open.notice.kind.needs_person()
                && !open.noticed
                && !open.rang
        });
        if let Some(open) = open
            && self.phone_failed(&self.open[open])
        {
            self.ring(open, now, actions);
        }
    }

    pub(super) fn shown(
        &mut self,
        device: String,
        id: &str,
        revision: u64,
        now: i64,
        actions: &mut Vec<Action>,
    ) {
        let Some(at) = self
            .open
            .iter()
            .position(|open| open.notice.id == id && open.notice.revision == revision)
        else {
            return;
        };
        let open = &mut self.open[at];
        open.shown.insert(device.clone(), now);
        if open
            .asked
            .as_ref()
            .is_some_and(|asked| asked.device == device)
        {
            open.asked = None;
        }
        // It is on a console nobody knew was there, and nobody made a sound:
        // after a restart, say.
        let on_the_phone = open.phoned && !self.phone_failed(&self.open[at]);
        let open = &self.open[at];
        if !open.rang && !on_the_phone && open.notice.kind.needs_person() && !open.noticed {
            self.ring(at, now, actions);
        }
    }

    pub(super) fn present(&mut self, said: Presence, now: i64, actions: &mut Vec<Action>) {
        let id = said.device;
        if said.gone {
            self.devices.remove(&id);
            for open in &mut self.open {
                if let Some(asked) = open.asked.as_mut().filter(|asked| asked.device == id) {
                    asked.until = now;
                }
                if open.look_at.is_some() && open.shown.contains_key(&id) {
                    open.look_at = Some(now);
                }
            }
            return;
        }
        let before = self.devices.get(&id);
        let arrived = before.is_none_or(|device| now - device.heard_at > THERE_MS);
        let used_at = said
            .used_ago
            .map(|ago| now - ago)
            .max(before.and_then(|device| device.used_at));
        let device = Device {
            used_at,
            heard_at: now,
            chats: said.chats,
            shows: said.shows,
        };
        self.devices.insert(id.clone(), device.clone());
        for open in (0..self.open.len()).rev() {
            let notice = &self.open[open];
            let since = notice.shown.get(&id).copied().or_else(|| {
                // They opened it, from the list or from the phone.
                let on_screen = device.chats.contains(&notice.notice.session_id);
                (on_screen && notice.notice.kind == Kind::NeedsYou).then_some(notice.notice.at_ms)
            });
            if !notice.noticed && since.is_some_and(|since| device.used_since(since)) {
                self.was_noticed(open, now, actions);
            }
        }
        if let Some(used_at) = device.used_at.filter(|_| device.in_use(now)) {
            for chat in &device.chats {
                self.seen(chat, used_at - MARGIN_MS - 1, now, actions);
            }
        }
        if arrived {
            self.catch_up(&id, &device, now, actions);
        }
    }

    /// A device is there again: what nobody could be told rings now, with one
    /// sound for all of it.
    fn catch_up(&mut self, id: &str, device: &Device, now: i64, actions: &mut Vec<Action>) {
        let mut rang = false;
        for open in 0..self.open.len() {
            let on_the_phone = self.open[open].phoned && !self.phone_failed(&self.open[open]);
            let notice = &mut self.open[open];
            let untold = notice.out && !notice.rang && !notice.noticed && !on_the_phone;
            if !untold || !device.shows.any(notice.notice.kind) {
                continue;
            }
            notice.tried.remove(id);
            if rang {
                notice.rang = true;
                actions.push(Action::Show {
                    notice: notice.notice.clone(),
                    ring: None,
                    all: true,
                });
            } else {
                self.ring(open, now, actions);
                rang = self.open[open].rang;
            }
        }
    }

    /// Nothing rings again. A call that was on its way may have rung; a console
    /// that was asked gets its time to say so once more.
    pub(super) fn restarted(&mut self, now: i64, actions: &mut Vec<Action>) {
        for open in &mut self.open {
            if let Some(asked) = &mut open.asked {
                asked.until = asked.until.max(now + SHOWN_MS);
            }
        }
        let cut_off: Vec<(String, (Op, u64))> = self
            .phone
            .iter()
            .filter_map(|(id, line)| Some((id.clone(), line.on_its_way()?)))
            .collect();
        for (id, call) in cut_off {
            self.phone_said(&id, call, Answer::Unknown, now, actions);
        }
    }
}
