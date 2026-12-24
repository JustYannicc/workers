//! Where the person put their conversations: snooze and chat groups. Both are
//! metadata keys on root sessions that only these methods write
//! ([`crate::reserved`]), under the session's write lock and without bumping
//! `updated_at`, as the archive does.

use std::collections::HashSet;

use super::{ServiceResult, SessionService};
use crate::archive;
use crate::error::SessionError;
use crate::events::{EmittableEvent, MetaUpdatedEvent, SessionEvent};
use crate::functions::groups_assign::{AssignRequest, AssignResponse};
use crate::functions::groups_delete::{DeleteGroupRequest, DeleteGroupResponse};
use crate::functions::groups_save::{SaveGroupRequest, SaveGroupResponse};
use crate::groups::{self, ChatGroup, GROUP_KEY, GroupMembers};
use crate::snooze::{SNOOZED_KEY, Snooze, snooze_in};
use crate::types::{JsonMap, SessionMeta};

/// The most sessions one call moves.
pub const MAX_MOVED: usize = 500;

impl SessionService {
    /// `session::snooze`: put a root conversation to sleep until `until`, or
    /// for good. Asleep already: the new time counts, from now.
    pub async fn snooze(&self, session_id: &str, until: Option<i64>) -> ServiceResult<SessionMeta> {
        let _guard = self.lock_session(session_id).await;
        let now = self.clock.now_ms();
        if until.is_some_and(|until| until <= now) {
            return Err(SessionError::InvalidRequest(format!(
                "until must be an epoch-ms date after now ({now})"
            )));
        }
        let mut meta = self.meta_or_not_found(session_id).await?;
        refuse_child(&meta, "snoozed")?;
        if archive::archived_at(&meta).is_some() {
            return Err(SessionError::InvalidRequest(format!(
                "{session_id} is archived; an archived conversation can't be snoozed"
            )));
        }
        let snooze = serde_json::json!(Snooze { at: now, until });
        meta.metadata
            .get_or_insert_with(Default::default)
            .insert(SNOOZED_KEY.to_string(), snooze);
        self.store.put_meta(&meta).await?;
        let event = meta_updated(&meta, now);
        Ok((meta, vec![event]))
    }

    /// `session::unsnooze`: wake a root conversation. With `since`, only when
    /// it was put to sleep at or before that time.
    pub async fn unsnooze(
        &self,
        session_id: &str,
        since: Option<i64>,
    ) -> ServiceResult<(SessionMeta, bool)> {
        let _guard = self.lock_session(session_id).await;
        let mut meta = self.meta_or_not_found(session_id).await?;
        refuse_child(&meta, "woken")?;
        let changed = meta.metadata.as_mut().is_some_and(|metadata| {
            let later = |at: i64| since.is_some_and(|since| at > since);
            if snooze_in(metadata).is_some_and(|snooze| later(snooze.at)) {
                return false;
            }
            metadata.remove(SNOOZED_KEY).is_some()
        });
        if !changed {
            return Ok(((meta, false), vec![]));
        }
        let now = self.clock.now_ms();
        self.store.put_meta(&meta).await?;
        let event = meta_updated(&meta, now);
        Ok(((meta, true), vec![event]))
    }

    /// `session::groups::list`: every group with its members.
    pub async fn list_groups(&self) -> Result<Vec<GroupMembers>, SessionError> {
        Ok(groups::collect(&self.store.list_metas().await?))
    }

    /// `session::groups::save`: make a group, or change it for all members.
    pub async fn save_group(&self, req: SaveGroupRequest) -> ServiceResult<SaveGroupResponse> {
        let name = groups::checked_name(&req.name)?;
        let icon = groups::checked_icon(req.icon)?;
        let color = groups::checked_color(req.color)?;
        if let Some(id) = &req.group_id {
            groups::checked_id(id)?;
        }
        if req.position.is_some_and(|position| !position.is_finite()) {
            return Err(SessionError::InvalidRequest(
                "position must be a number".into(),
            ));
        }
        let _groups = self.groups_lock.lock().await;
        let metas = self.store.list_metas().await?;
        let all = groups::collect(&metas);
        let id = req
            .group_id
            .unwrap_or_else(|| format!("grp_{}", uuid::Uuid::new_v4().simple()));
        let current = all.iter().find(|entry| entry.group.id == id);
        let revision = current.map_or(0, |entry| entry.group.revision);
        if req.revision.is_some_and(|expected| expected != revision) {
            return Err(SessionError::Conflict(format!(
                "group {id} is at revision {revision}; read it again"
            )));
        }
        let wanted = name.to_lowercase();
        if let Some(taken) = all
            .iter()
            .find(|entry| entry.group.id != id && entry.group.name.to_lowercase() == wanted)
        {
            return Err(SessionError::InvalidRequest(format!(
                "there is a group with this name: {}",
                taken.group.id
            )));
        }
        let joining = req.session_ids.unwrap_or_default();
        let (joining, missing) = members_to_be(&metas, &joining)?;
        let mut group = ChatGroup {
            id,
            name,
            icon,
            color,
            // A new group goes on top.
            position: req.position.unwrap_or_else(|| match current {
                Some(entry) => entry.group.position,
                None => all.first().map_or(0.0, |first| first.group.position - 1.0),
            }),
            revision,
        };
        if current.is_none_or(|entry| entry.group != group) {
            group.revision += 1;
        }
        let mut ids: Vec<String> = current.map_or_else(Vec::new, |entry| entry.session_ids.clone());
        ids.extend(joining.into_iter().filter(|id| !in_group(current, id)));
        if ids.is_empty() {
            return Err(SessionError::InvalidRequest(
                "a group needs at least one conversation".into(),
            ));
        }
        let (moved, events) = self.write_group(&ids, Some(&group)).await?;
        if current.is_none() && moved.is_empty() {
            return Err(SessionError::NotFound(
                "none of the conversations exists any more".into(),
            ));
        }
        Ok((SaveGroupResponse { group, missing }, events))
    }

    /// `session::groups::assign`: move conversations into a group, or out.
    pub async fn assign_group(&self, req: AssignRequest) -> ServiceResult<AssignResponse> {
        let _groups = self.groups_lock.lock().await;
        let metas = self.store.list_metas().await?;
        let group = match &req.group_id {
            None => None,
            Some(id) => Some(find(groups::collect(&metas), id)?.group),
        };
        let (ids, missing) = members_to_be(&metas, &req.session_ids)?;
        let (moved, events) = self.write_group(&ids, group.as_ref()).await?;
        Ok((AssignResponse { moved, missing }, events))
    }

    /// `session::groups::delete`: take the label off every member.
    pub async fn delete_group(
        &self,
        req: DeleteGroupRequest,
    ) -> ServiceResult<DeleteGroupResponse> {
        let _groups = self.groups_lock.lock().await;
        let metas = self.store.list_metas().await?;
        let entry = find(groups::collect(&metas), &req.group_id)?;
        let (session_ids, events) = self.write_group(&entry.session_ids, None).await?;
        let group = entry.group;
        Ok((DeleteGroupResponse { group, session_ids }, events))
    }

    /// Give each session `group`, or take its group away. The ids that
    /// changed; one deleted meanwhile is passed over.
    async fn write_group(
        &self,
        ids: &[String],
        group: Option<&ChatGroup>,
    ) -> ServiceResult<Vec<String>> {
        let value = group.map(|group| serde_json::json!(group));
        let mut changed = Vec::new();
        let mut events = Vec::new();
        for id in ids {
            let _guard = self.lock_session(id).await;
            let Some(mut meta) = self.store.get_meta(id).await? else {
                continue;
            };
            let metadata: &mut JsonMap = meta.metadata.get_or_insert_with(Default::default);
            if metadata.get(GROUP_KEY) == value.as_ref() {
                continue;
            }
            match &value {
                Some(value) => metadata.insert(GROUP_KEY.to_string(), value.clone()),
                None => metadata.remove(GROUP_KEY),
            };
            self.store.put_meta(&meta).await?;
            events.push(meta_updated(&meta, self.clock.now_ms()));
            changed.push(id.clone());
        }
        Ok((changed, events))
    }
}

fn in_group(group: Option<&GroupMembers>, session_id: &str) -> bool {
    group.is_some_and(|entry| entry.session_ids.iter().any(|id| id == session_id))
}

fn find(groups: Vec<GroupMembers>, id: &str) -> Result<GroupMembers, SessionError> {
    groups
        .into_iter()
        .find(|entry| entry.group.id == id)
        .ok_or_else(|| SessionError::NotFound(format!("group {id} does not exist")))
}

/// The conversations of `ids` that exist, each once, and those that don't. A
/// sub-agent or a side chat among them refuses the whole call.
fn members_to_be(
    metas: &[SessionMeta],
    ids: &[String],
) -> Result<(Vec<String>, Vec<String>), SessionError> {
    if ids.len() > MAX_MOVED {
        return Err(SessionError::InvalidRequest(format!(
            "at most {MAX_MOVED} session ids, got {}",
            ids.len()
        )));
    }
    let mut seen = HashSet::new();
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for id in ids {
        if !seen.insert(id.as_str()) {
            continue;
        }
        match metas.iter().find(|meta| meta.session_id == *id) {
            None => missing.push(id.clone()),
            Some(meta) => {
                refuse_child(meta, "grouped")?;
                found.push(id.clone());
            }
        }
    }
    Ok((found, missing))
}

fn refuse_child(meta: &SessionMeta, what: &str) -> Result<(), SessionError> {
    if !archive::is_child(meta) {
        return Ok(());
    }
    Err(SessionError::InvalidRequest(format!(
        "only a root conversation can be {what}; {} is a sub-agent or a side chat (it goes with \
         its root)",
        meta.session_id
    )))
}

fn meta_updated(meta: &SessionMeta, now: i64) -> EmittableEvent {
    EmittableEvent {
        event: SessionEvent::MetaUpdated(MetaUpdatedEvent {
            session_id: meta.session_id.clone(),
            title: meta.title.clone(),
            description: meta.description.clone(),
            metadata: meta.metadata.clone(),
            harness: meta.harness.clone(),
            timestamp: now,
        }),
        session_metadata: meta.metadata.clone(),
    }
}
