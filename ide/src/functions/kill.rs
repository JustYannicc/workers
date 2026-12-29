use std::time::Duration;

use crate::exec::error::ExecError;
use crate::functions::types::{
    KillRequest, KillResponse, KillSessionJobsRequest, KillSessionJobsResponse,
};
use crate::jobs::{self, JobStatus};

/// The most a job may take to end by itself.
const MAX_GRACE_MS: u64 = 30_000;

pub async fn handle(req: KillRequest) -> Result<KillResponse, ExecError> {
    // Return the TYPED ExecError (not its JSON string): main.rs's
    // `.map_err(Error::from)` lifts it to `Error::Remote`, so the S-code
    // lands as the top-level wire `code` and an agent's single shell:: error
    // handler works here too. job-not-found maps to S211; operational kill
    // failures below use S216 (the exec/fs "other io" code).
    let handle = jobs::get(&req.job_id)
        .await
        .ok_or_else(|| crate::functions::status::no_such_job(&req.job_id))?;

    let grace = Duration::from_millis(req.grace_ms.unwrap_or(0).min(MAX_GRACE_MS));
    let mut h = handle.lock().await;
    let signal = jobs::kill_signal_for(&req.job_id);
    if h.record.status != JobStatus::Running {
        // One that was asked to end and still does can be given less time.
        let is_ending = jobs::has_process(&h);
        if is_ending && let Some(signal) = &signal {
            signal.end_within(grace);
        }
        let reason = if is_ending {
            "already ending"
        } else {
            "not running"
        };
        return Ok(KillResponse {
            job_id: req.job_id,
            killed: false,
            status: h.record.status.clone(),
            reason: Some(reason.into()),
        });
    }

    // Branch 1: the in-handle Child is still present (job spawned but its drain
    // task has not yet taken the Child). We still own the un-reaped Child, so
    // the pid cannot have been recycled — SIGKILL the whole process group
    // (it leads its session from spawn) so a command that already forked cannot leave
    // descendants running after we report killed: true. The group SIGKILL is
    // the authoritative kill; start_kill() is best-effort on the leader (it can
    // race the group signal and find the leader already a zombie — that error
    // is not a kill failure, so don't surface it). Reaping is left to the drain
    // task's wait(). A job that may end by itself is left to the drain task,
    // which takes the Child any moment now and finds the request waiting, unless
    // the job is so new that there is no channel to leave it in.
    if (grace.is_zero() || signal.is_none())
        && let Some(child) = h.child.as_mut()
    {
        crate::exec::host::kill_process_group(child.id());
        let _ = child.start_kill();
        h.record.status = JobStatus::Killed;
        h.record.finished_at_ms = Some(jobs::now_ms());
        return Ok(KillResponse {
            job_id: req.job_id,
            killed: true,
            status: h.record.status.clone(),
            reason: None,
        });
    }

    // Branch 2: a RUNNING host bg job whose drain task already took the Child out
    // of the handle (the common case — child is None almost immediately after
    // spawn). We do NOT signal a bare pid here: the drain task may be between its
    // `wait()` reaping the child and acquiring the lock to flip status, so the pid
    // could already be free for OS reuse — signalling it could hit an unrelated
    // process (and the worker may run as root). Instead, mark the job Killed and
    // notify its kill-signal channel; the drain task, which still owns the
    // un-reaped Child, kills the process group safely while the pid is guaranteed
    // live, and its finalize-once guard preserves this Killed status + timestamp.
    if h.host_pid.is_some() {
        h.record.status = JobStatus::Killed;
        h.record.finished_at_ms = Some(jobs::now_ms());
        let status = h.record.status.clone();
        // Release the handle lock BEFORE notifying so the woken drain task can
        // acquire it immediately to perform the group-kill and finalize.
        drop(h);
        if let Some(signal) = signal {
            signal.end_within(grace);
        }
        return Ok(KillResponse {
            job_id: req.job_id,
            killed: true,
            status,
            reason: None,
        });
    }

    // Branch 3: true sandbox-backed job (host_pid None) — no host child process at
    // all. The in-VM process is reachable only through `sandbox::exec`, which has
    // no cancel hook. Mark the record Killed so shell::status / shell::list reflect
    // the cancellation; the late call response captures stdout/stderr but won't
    // overwrite this status (see the `already_killed` guard in
    // functions::exec_bg::spawn_sandbox_job).
    h.record.status = JobStatus::Killed;
    h.record.finished_at_ms = Some(jobs::now_ms());
    Ok(KillResponse {
        job_id: req.job_id,
        killed: true,
        status: h.record.status.clone(),
        reason: Some(
            "sandbox::exec has no cancel hook; the in-VM process will run \
             until its timeout_ms expires"
                .into(),
        ),
    })
}

/// `shell::kill-session-jobs`: kill every running job the given harness
/// sessions own, through the same per-job paths as `shell::kill`.
pub async fn handle_session(req: KillSessionJobsRequest) -> KillSessionJobsResponse {
    let mut killed = Vec::new();
    for job_id in jobs::running_owned_by(&req.session_ids).await {
        // A job that finished or was pruned since the scan has nothing to kill.
        let kill = KillRequest {
            job_id,
            grace_ms: None,
        };
        if let Ok(resp) = handle(kill).await
            && resp.killed
        {
            killed.push(resp.job_id);
        }
    }
    KillSessionJobsResponse { killed }
}

#[cfg(test)]
fn kill_now(job_id: &str) -> KillRequest {
    KillRequest {
        job_id: job_id.to_string(),
        grace_ms: None,
    }
}

#[cfg(test)]
mod missing_job_tests {
    use super::*;

    #[tokio::test]
    async fn killing_missing_job_returns_typed_s211() {
        let err = handle(kill_now("job-does-not-exist"))
            .await
            .expect_err("missing job must error");
        // Assert the TYPED ExecError carries the S-code, not a JSON string.
        assert_eq!(err.code, "S211");
        assert!(err.message.contains("no such job"));
        // Same text as shell::status: says where the record went.
        assert_eq!(
            err.message,
            crate::functions::status::no_such_job("job-does-not-exist").message
        );
    }

    /// Pin the wire contract: the handler's `Err` lifts to
    /// `Error::Remote { code: "S211", .. }`, which the engine SDK maps to
    /// the wire `code` verbatim — NOT the `invocation_failed`/Handler collapse.
    #[tokio::test]
    async fn killing_missing_job_lifts_to_remote_s211() {
        let err = handle(kill_now("job-does-not-exist"))
            .await
            .expect_err("missing job must error");
        match iii_sdk::errors::Error::from(err) {
            iii_sdk::errors::Error::Remote { code, message, .. } => {
                assert_eq!(code, "S211");
                assert!(message.contains("no such job"));
            }
            other => panic!("expected Error::Remote, got {other:?}"),
        }
    }
}

#[cfg(test)]
mod sandbox_kill_tests {
    use super::*;
    use crate::jobs::{self, JobHandle, JobRecord};
    use std::sync::Arc;
    use tokio::sync::Mutex;

    #[tokio::test]
    async fn killing_sandbox_job_returns_caveat_reason() {
        // Insert a Running sandbox-backed job (child=None) directly into JOBS.
        let id = format!("job-{}", uuid::Uuid::new_v4());
        let record = JobRecord {
            id: id.clone(),
            argv: vec!["echo".into(), "x".into()],
            started_at_ms: jobs::now_ms(),
            finished_at_ms: None,
            status: JobStatus::Running,
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            stdout_truncated: false,
            stderr_truncated: false,
        };
        jobs::JOBS.map.lock().await.insert(
            id.clone(),
            Arc::new(Mutex::new(JobHandle {
                record,
                finalized: false,
                child: None,
                host_pid: None,
                owner_session_id: None,
            })),
        );

        let resp = handle(kill_now(&id)).await.unwrap();
        assert!(resp.killed);
        assert_eq!(resp.status, JobStatus::Killed);
        let reason = resp
            .reason
            .expect("sandbox kill must include caveat reason");
        assert!(reason.contains("sandbox::exec"));
        assert!(reason.contains("timeout_ms"));

        // Cleanup.
        jobs::JOBS.map.lock().await.remove(&id);
    }
}

#[cfg(test)]
mod host_kill_tests {
    use super::*;
    use crate::config::ShellConfig;
    use crate::exec::host::build_command;
    use crate::exec::policy::ExecOverrides;
    use crate::jobs::{self, JobHandle, JobRecord};
    use std::sync::Arc;
    use tokio::sync::Mutex;

    fn open_cfg() -> ShellConfig {
        let mut c = ShellConfig {
            env: crate::config::EnvConfig::inherit_all(),
            max_output_bytes: 4096,
            ..Default::default()
        };
        c.compile_denylist().unwrap();
        c
    }

    fn pid_alive(pid: u32) -> bool {
        // SAFETY: signal 0 only performs permission/existence checking.
        unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
    }

    /// A RUNNING host bg job whose drain task already owns the `Child`
    /// (`child: None` in the handle) is terminated by `shell::kill` through the
    /// kill-signal channel: `kill::handle` marks it Killed and notifies; the REAL
    /// drain task (driven here via `spawn_host_job`) group-kills the live process
    /// while it still owns the un-reaped Child. We assert the OS process dies
    /// within a tight 3s deadline and the response carries no sandbox caveat.
    /// (The previous bare-pid SIGKILL was removed: the pid could be reused after
    /// the drain task's `wait()` reaped the child, risking an unrelated kill.)
    #[cfg(unix)]
    #[tokio::test]
    async fn killing_running_host_job_terminates_the_real_child() {
        use crate::jobs::{GAUGE_TEST_GUARD, HOST_SWEEP_TEST_GUARD};
        use std::time::{Duration, Instant};

        // spawn_host_job() reserves a running slot and bumps RUNNING_JOBS, so
        // take the gauge guard FIRST (same order as exec_bg.rs host-path tests)
        // to serialize with the +1/-1 gauge assertions in jobs.rs, then the
        // sweep guard to serialize on the global JOBS map.
        let _gauge_gate = GAUGE_TEST_GUARD.lock().await;
        let _guard = HOST_SWEEP_TEST_GUARD.lock().await;

        let mut cfg = open_cfg();
        cfg.max_timeout_ms = 60_000; // hard cap well past the test window
        cfg.max_concurrent_jobs = 64;
        // Drive the REAL spawn path so a real drain task is listening on the
        // kill-signal channel (a faked handle cannot be killed — by design).
        let resp = crate::functions::exec_bg::spawn_host_job(
            None,
            None,
            Arc::new(cfg),
            vec!["sleep".to_string(), "30".to_string()],
            ExecOverrides::default(),
        )
        .await
        .expect("spawn host bg job");
        let id = resp.job_id;

        // The drain task records the child's pid on the handle (host_pid).
        let pid = jobs::get(&id)
            .await
            .expect("job exists")
            .lock()
            .await
            .host_pid
            .expect("host bg job has a pid");
        assert!(pid_alive(pid), "child should be alive before kill");

        let resp = handle(kill_now(&id)).await.unwrap();
        assert!(resp.killed, "running host job must report killed");
        assert_eq!(resp.status, JobStatus::Killed);
        assert!(
            resp.reason.is_none(),
            "host kill must NOT return the sandbox caveat reason"
        );

        // TIGHT deadline: the notified drain task group-kills the process; a
        // SIGKILL'd `sleep 30` dies within milliseconds.
        let start = Instant::now();
        loop {
            if !pid_alive(pid) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "killed host child (pid {pid}) must die within 3s"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        // Record reflects the cancellation.
        {
            let h = jobs::get(&id).await.expect("job exists");
            let r = h.lock().await;
            assert_eq!(r.record.status, JobStatus::Killed);
            assert!(r.record.finished_at_ms.is_some());
        }

        jobs::JOBS.map.lock().await.remove(&id);
    }

    #[cfg(unix)]
    async fn ask(job_id: &str, grace_ms: u64) -> KillResponse {
        let request = KillRequest {
            job_id: job_id.to_string(),
            grace_ms: Some(grace_ms),
        };
        handle(request).await.unwrap()
    }

    /// A shell job in `dir` that says when it is ready, and what became of it once
    /// it was asked to end with `grace_ms`.
    #[cfg(unix)]
    async fn end_job(dir: &std::path::Path, script: &str, grace_ms: u64) -> (KillResponse, Ended) {
        let id = start_job(dir, script).await;
        let asked = std::time::Instant::now();
        let response = ask(&id, grace_ms).await;
        let ended = ended(&id, asked).await;
        (response, ended)
    }

    #[cfg(unix)]
    async fn start_job(dir: &std::path::Path, script: &str) -> String {
        let mut cfg = open_cfg();
        cfg.max_timeout_ms = 60_000;
        cfg.max_concurrent_jobs = 64;
        let script = format!("cd '{}'; {script}", dir.display());
        let argv = ["sh", "-c", &script].map(str::to_string).to_vec();
        let spawn = crate::functions::exec_bg::spawn_host_job;
        let job = spawn(None, None, Arc::new(cfg), argv, ExecOverrides::default());
        let id = job.await.expect("spawn host bg job").job_id;
        wait_for(|| dir.join("ready").exists()).await;
        id
    }

    #[cfg(unix)]
    async fn ended(id: &str, asked: std::time::Instant) -> Ended {
        let job = jobs::get(id).await.expect("job exists");
        loop {
            let job = job.lock().await;
            if job.finalized {
                break;
            }
            drop(job);
            assert!(asked.elapsed() < Duration::from_secs(20), "it never ended");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        jobs::JOBS.map.lock().await.remove(id);
        let exit_code = job.lock().await.record.exit_code;
        let took = asked.elapsed();
        Ended { exit_code, took }
    }

    #[cfg(unix)]
    struct Ended {
        exit_code: Option<i32>,
        took: Duration,
    }

    #[cfg(unix)]
    async fn wait_for(what: impl Fn() -> bool) {
        let start = std::time::Instant::now();
        while !what() {
            assert!(start.elapsed() < Duration::from_secs(10), "it never came");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_job_with_a_grace_cleans_up_after_itself_and_takes_its_children_along() {
        let _gauge_gate = crate::jobs::GAUGE_TEST_GUARD.lock().await;
        let _guard = crate::jobs::HOST_SWEEP_TEST_GUARD.lock().await;
        let dir = tempfile::tempdir().unwrap();
        // The child ignores the request; the job ends, and leaves it behind.
        let script = "touch lock; (trap '' TERM; touch deaf; exec sleep 30) & echo $! > child; \
             trap 'rm lock; exit 3' TERM; until [ -e deaf ]; do sleep 0.05; done; touch ready; \
             while :; do sleep 0.05; done";
        let (response, ended) = end_job(dir.path(), script, 2_000).await;
        assert!(response.killed);
        assert_eq!(response.status, JobStatus::Killed);
        assert_eq!(ended.exit_code, Some(3), "it ended by itself");
        assert!(!dir.path().join("lock").exists());
        assert!(ended.took < Duration::from_secs(5), "{:?}", ended.took);
        let child = std::fs::read_to_string(dir.path().join("child")).unwrap();
        let child = child.trim().parse().unwrap();
        wait_for(|| !pid_alive(child)).await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_job_that_does_not_end_in_its_grace_is_killed() {
        let _gauge_gate = crate::jobs::GAUGE_TEST_GUARD.lock().await;
        let _guard = crate::jobs::HOST_SWEEP_TEST_GUARD.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let script = "trap 'touch asked' TERM; touch ready; while :; do sleep 0.05; done";
        let (_, ended) = end_job(dir.path(), script, 2_000).await;
        assert!(dir.path().join("asked").exists());
        assert_eq!(ended.exit_code, None, "a signal ended it");
        assert!(
            ended.took >= Duration::from_millis(2_000),
            "{:?}",
            ended.took
        );

        // Without a grace nobody is asked.
        for name in ["asked", "ready"] {
            std::fs::remove_file(dir.path().join(name)).unwrap();
        }
        let (_, ended) = end_job(dir.path(), script, 0).await;
        assert!(!dir.path().join("asked").exists());
        assert_eq!(ended.exit_code, None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn what_a_shell_ran_may_clean_up_after_the_shell_is_gone() {
        let _gauge_gate = crate::jobs::GAUGE_TEST_GUARD.lock().await;
        let _guard = crate::jobs::HOST_SWEEP_TEST_GUARD.lock().await;
        let dir = tempfile::tempdir().unwrap();
        // As in `sh -c 'git commit; …'`: the shell has no trap and goes first.
        let child = "trap 'sleep 1; rm lock; exit' TERM; touch lock ready; \
             while :; do sleep 0.02; done";
        let script = format!("sh -c \"{child}\"; true");
        let (_, ended) = end_job(dir.path(), &script, 10_000).await;
        assert_eq!(ended.exit_code, None, "the shell itself did not wait");
        assert!(!dir.path().join("lock").exists());
        assert!(ended.took < Duration::from_secs(5), "{:?}", ended.took);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_stopped_job_hears_that_it_should_end() {
        let _gauge_gate = crate::jobs::GAUGE_TEST_GUARD.lock().await;
        let _guard = crate::jobs::HOST_SWEEP_TEST_GUARD.lock().await;
        let dir = tempfile::tempdir().unwrap();
        // It stops well after the test has seen it, and well before it is asked.
        let script = "trap 'exit 3' TERM; touch ready; kill -STOP $$; while :; do sleep 0.02; done";
        let id = start_job(dir.path(), script).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        let asked = std::time::Instant::now();
        ask(&id, 10_000).await;
        assert_eq!(ended(&id, asked).await.exit_code, Some(3));
    }

    /// A second request, and the worker's own end, don't wait for the grace.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_grace_can_be_cut_short() {
        let _gauge_gate = crate::jobs::GAUGE_TEST_GUARD.lock().await;
        let _guard = crate::jobs::HOST_SWEEP_TEST_GUARD.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let script = "trap 'touch asked' TERM; touch ready; while :; do sleep 0.05; done";
        for by_shutdown in [false, true] {
            let id = start_job(dir.path(), script).await;
            let asked = std::time::Instant::now();
            assert!(ask(&id, 30_000).await.killed);
            wait_for(|| dir.path().join("asked").exists()).await;
            // More time than it has changes nothing.
            let again = ask(&id, 30_000).await;
            assert!(!again.killed);
            assert_eq!(again.reason.as_deref(), Some("already ending"));
            if by_shutdown {
                assert!(jobs::kill_running_host_jobs().await >= 1);
            } else {
                ask(&id, 0).await;
            }
            let ended = ended(&id, asked).await;
            assert_eq!(ended.exit_code, None);
            assert!(ended.took < Duration::from_secs(15), "{:?}", ended.took);
            for name in ["asked", "ready"] {
                std::fs::remove_file(dir.path().join(name)).unwrap();
            }
        }
    }

    /// MOT-5407: a session sweep kills only the jobs that session owns.
    #[cfg(unix)]
    #[tokio::test]
    async fn session_sweep_kills_only_the_owned_jobs() {
        use crate::jobs::{GAUGE_TEST_GUARD, HOST_SWEEP_TEST_GUARD};
        use std::time::{Duration, Instant};

        let _gauge_gate = GAUGE_TEST_GUARD.lock().await;
        let _guard = HOST_SWEEP_TEST_GUARD.lock().await;

        let mut cfg = open_cfg();
        cfg.max_timeout_ms = 60_000;
        cfg.max_concurrent_jobs = 64;
        let cfg = Arc::new(cfg);
        let spawn = |owner: &str| {
            crate::functions::exec_bg::spawn_host_job(
                Some(owner.to_string()),
                None,
                cfg.clone(),
                vec!["sleep".to_string(), "30".to_string()],
                ExecOverrides::default(),
            )
        };
        let stopped = spawn("session-a").await.expect("spawn a").job_id;
        let other = spawn("session-b").await.expect("spawn b").job_id;
        let pid = |id: String| async move {
            jobs::get(&id).await.unwrap().lock().await.host_pid.unwrap()
        };
        let (stopped_pid, other_pid) = (pid(stopped.clone()).await, pid(other.clone()).await);

        let resp = handle_session(KillSessionJobsRequest {
            session_ids: vec!["session-a".into()],
        })
        .await;
        assert_eq!(resp.killed, vec![stopped.clone()]);

        let start = Instant::now();
        while pid_alive(stopped_pid) {
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "the stopped session's job must die within 3s"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(pid_alive(other_pid), "another session's job must survive");

        handle(kill_now(&other)).await.unwrap();
        let mut map = jobs::JOBS.map.lock().await;
        map.remove(&stopped);
        map.remove(&other);
    }

    /// Coverage for branch 1: a Running host job whose `Child` is still in the
    /// handle (drain task has not yet taken it) is terminated via `start_kill`.
    #[cfg(unix)]
    #[tokio::test]
    async fn killing_host_job_with_in_handle_child_uses_start_kill() {
        let cfg = open_cfg();
        let argv = vec!["sleep".to_string(), "30".to_string()];
        let mut command =
            build_command(&argv, &cfg, &ExecOverrides::default()).expect("build_command");
        let mut child = command.spawn().expect("spawn sleep");
        let pid = child.id().expect("child has pid");

        let _ = child.stdout.take();
        let _ = child.stderr.take();

        assert!(pid_alive(pid), "child should be alive before kill");

        let id = format!("job-{}", uuid::Uuid::new_v4());
        let record = JobRecord {
            id: id.clone(),
            argv,
            started_at_ms: jobs::now_ms(),
            finished_at_ms: None,
            status: JobStatus::Running,
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            stdout_truncated: false,
            stderr_truncated: false,
        };
        jobs::JOBS.map.lock().await.insert(
            id.clone(),
            Arc::new(Mutex::new(JobHandle {
                record,
                finalized: false,
                child: Some(child),
                host_pid: Some(pid),
                owner_session_id: None,
            })),
        );

        let resp = handle(kill_now(&id)).await.unwrap();
        assert!(resp.killed, "running host job must report killed");
        assert_eq!(resp.status, JobStatus::Killed);
        assert!(resp.reason.is_none(), "host kill has no caveat reason");

        // Reap the killed child so the kernel releases the zombie, then prove the
        // pid is gone.
        if let Some(h) = jobs::get(&id).await {
            let mut g = h.lock().await;
            if let Some(child) = g.child.as_mut() {
                let _ = child.wait().await;
            }
        }
        assert!(!pid_alive(pid), "child (pid {pid}) must be dead after kill");

        jobs::JOBS.map.lock().await.remove(&id);
    }
}
