//! A tab that is opened for an agent, or by a worker that calls for others, can be
//! taken before the opening is over: that is a step in the tab, from before the
//! tab is listed. Once a person has it the opening stops there.

use std::sync::Arc;

use iii_sdk::errors::Error;

use super::{SESSIONS_START_ID, handler_err};
use crate::control::{Caller, step};
use crate::person::{self, Asking};
use crate::session::{OpenRequest, Session, Sessions};

/// A tab that was opened, as its opener is told of it.
pub struct Opened {
    pub session: Arc<Session>,
    /// Empty when a person took the tab meanwhile.
    pub url: String,
    pub error: Option<String>,
    pub timed_out: bool,
}

/// The address the tab shows.
pub async fn address(session: &Session) -> String {
    let url = session.page.url().await.ok().flatten();
    url.unwrap_or_else(|| "about:blank".to_string())
}

pub async fn open(
    sessions: &Arc<Sessions>,
    by: &Asking,
    request: OpenRequest,
) -> Result<Opened, Error> {
    let from = by.caller(&sessions.iii).await;
    let control = request.control.clone();
    let opening = async {
        let (session, error, timed_out) = sessions.open(request).await.map_err(handler_err)?;
        Ok::<_, Error>(Opened {
            url: address(&session).await,
            session,
            error,
            timed_out,
        })
    };
    if from == person::Caller::Other {
        return opening.await;
    }
    let caller = Caller { from, holder: None };
    let (step, _) = control
        .begin(&caller, SESSIONS_START_ID)
        .map_err(handler_err)?;
    let step = Arc::new(step);
    let mut opened = step::run(step.clone(), opening).await?;
    if let Err(taken) = step.may_tell() {
        opened.url = String::new();
        opened.error = Some(taken.to_string());
        opened.timed_out = false;
    }
    drop(step);
    if caller.is_agent() {
        sessions.tell_quiet(&opened.session.tab);
    }
    Ok(opened)
}
