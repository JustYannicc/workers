//! The checked-in integration fixtures.

mod account_usage_limit_retry;
mod acp_side_chat;
mod adversarial_content_rendering;
mod agent_functions_policy;
mod agent_identity;
mod agent_preloaded_functions;
mod agent_preloaded_skills;
mod agent_send_names_its_chat;
mod agent_shared_prompt_prefix;
mod ask_answer_files;
mod ask_bypasses_approval_hook;
mod ask_ends_turn;
mod ask_keep_working;
mod ask_open_answer;
mod ask_secret_unavailable;
mod ask_without_entry;
mod attachment_names;
mod autocompact_turn_end;
mod background_summary;
mod binding_prefix_append_only;
mod call_argument_contract;
mod call_argument_diagnosis;
mod call_argument_reconciliation;
mod chat_account_limits;
mod child_discovery_granted;
mod child_failure_notifies_barrier_parent;
mod child_report_notifies_parent;
mod compaction_anchor;
mod compaction_keeps_question;
mod condition_failure_notice;
mod console_account_usage_limit;
mod console_fork;
mod console_fresh_session;
mod console_kept_over_a_reload;
mod console_several_models;
mod console_side_chat;
mod console_streamed_text;
mod console_waiting_row;
mod cross_session_isolation;
mod database_row_observer;
mod direct_spawn_leaf_pipeline;
mod dsl;
mod engine_restart_recovery;
mod exactly_once_function;
mod fork_goes_on;
mod function_call_id_collision;
mod function_contract_reuse;
mod go_back;
mod harness_crash_recovery;
mod held_queue_after_restart;
mod hook_refuses_other_harness;
mod idempotency_key_collision;
mod leaf_denied_control_plane;
mod linked_items_branch;
mod linked_items_created;
mod linked_items_own_chat;
mod linked_items_refresh;
mod linked_items_shell;
mod linked_items_told;
mod merge_fork;
mod multi_turn_traces;
mod observer_after_spawn_silences_report;
mod observer_expiry_notice;
mod observer_settles;
mod oversized_function_result;
mod post_call_batch_appends_message;
mod post_model_switch_hears_of_switch;
mod pre_model_switch_denies_send;
mod pre_subagent_appends_task;
mod pre_subagent_denies_spawn;
mod provider_family_errors;
mod provider_recovery_exhausted;
mod provider_refused_picture;
mod provider_startup_timeout;
mod provider_wait_carries_on;
mod queued_message_edit_unqueue;
mod quiet_schedule;
mod quiet_schedule_own_agent;
mod recordings;
mod repeated_failed_call_breaker;
mod reseed_parked_message;
mod router_midstream_terminal_error;
mod schedule_in_other_harness;
mod schedule_waits_for_limit;
mod schedule_waits_for_sign_in;
mod side_chat_same_prefix;
mod snooze_ends;
mod snoozed_wakes;
mod spawn_reuse_guard;
mod standing_observer_delivery;
mod state_worker_sidecar;
mod stop_cancel_cascade;
mod stop_held_call;
mod stop_parent_waiting_on_child;
mod stop_parked;
mod stop_while_preparing;
mod stopped_child_notifies_parent;
mod streamed_text;
mod switched_off;
mod timer_observer;
mod todo_after_compaction;
mod todo_deny_removes_tool;
mod todo_ends_turn;
mod todo_write_update_status;
mod truncated_function_call_stream;
mod usage_limit_carries_on;
mod waiting_list;

use crate::evidence_data::RunEvidence;
use crate::fixtures::ScenarioFixture;

pub type VerifyFn = fn(&RunEvidence) -> anyhow::Result<()>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioDriver {
    Direct,
    Playground,
}

/// Every fixture, in stable slug order.
pub fn all() -> Vec<ScenarioFixture> {
    let mut fixtures = vec![
        account_usage_limit_retry::scenario(),
        acp_side_chat::scenario(),
        adversarial_content_rendering::scenario(),
        agent_functions_policy::scenario(),
        agent_identity::scenario(),
        agent_preloaded_functions::scenario(),
        agent_preloaded_skills::scenario(),
        agent_send_names_its_chat::scenario(),
        agent_shared_prompt_prefix::scenario(),
        ask_answer_files::scenario(),
        ask_bypasses_approval_hook::scenario(),
        ask_ends_turn::scenario(),
        ask_keep_working::scenario(),
        ask_open_answer::scenario(),
        ask_secret_unavailable::scenario(),
        ask_without_entry::scenario(),
        autocompact_turn_end::scenario(),
        background_summary::scenario(),
        binding_prefix_append_only::scenario(),
        chat_account_limits::scenario(),
        child_discovery_granted::scenario(),
        child_failure_notifies_barrier_parent::scenario(),
        child_report_notifies_parent::scenario(),
        compaction_anchor::scenario(),
        condition_failure_notice::scenario(),
        console_account_usage_limit::scenario(),
        console_fork::scenario(),
        console_fresh_session::scenario(),
        console_kept_over_a_reload::scenario(),
        console_several_models::scenario(),
        console_side_chat::scenario(),
        console_streamed_text::scenario(),
        console_waiting_row::scenario(),
        cross_session_isolation::scenario(),
        database_row_observer::scenario(),
        direct_spawn_leaf_pipeline::scenario(),
        engine_restart_recovery::scenario(),
        exactly_once_function::scenario(),
        fork_goes_on::scenario(),
        function_call_id_collision::scenario(),
        function_contract_reuse::scenario(),
        harness_crash_recovery::scenario(),
        go_back::scenario(),
        held_queue_after_restart::scenario(),
        idempotency_key_collision::scenario(),
        leaf_denied_control_plane::scenario(),
        linked_items_branch::scenario(),
        linked_items_created::scenario(),
        linked_items_own_chat::scenario(),
        merge_fork::scenario(),
        linked_items_refresh::scenario(),
        linked_items_shell::scenario(),
        linked_items_told::scenario(),
        multi_turn_traces::scenario(),
        oversized_function_result::scenario(),
        post_call_batch_appends_message::scenario(),
        post_model_switch_hears_of_switch::scenario(),
        pre_model_switch_denies_send::scenario(),
        pre_subagent_appends_task::scenario(),
        pre_subagent_denies_spawn::scenario(),
        call_argument_reconciliation::scenario(),
        call_argument_diagnosis::scenario(),
        provider_recovery_exhausted::scenario(),
        provider_refused_picture::scenario(),
        provider_startup_timeout::scenario(),
        standing_observer_delivery::scenario(),
        state_worker_sidecar::scenario(),
        repeated_failed_call_breaker::scenario(),
        reseed_parked_message::scenario(),
        router_midstream_terminal_error::scenario(),
        quiet_schedule::scenario(),
        quiet_schedule_own_agent::scenario(),
        schedule_in_other_harness::scenario(),
        hook_refuses_other_harness::scenario(),
        schedule_waits_for_limit::scenario(),
        schedule_waits_for_sign_in::scenario(),
        side_chat_same_prefix::scenario(),
        snooze_ends::scenario(),
        snoozed_wakes::scenario(),
        spawn_reuse_guard::scenario(),
        stop_cancel_cascade::scenario(),
        stop_parked::quiet_deadlines(),
        stop_parked::agent_stop(),
        stop_parent_waiting_on_child::scenario(),
        stop_held_call::scenario(),
        stop_while_preparing::scenario(),
        stopped_child_notifies_parent::scenario(),
        call_argument_contract::scenario(),
        queued_message_edit_unqueue::scenario(),
        streamed_text::scenario(),
        truncated_function_call_stream::scenario(),
        waiting_list::scenario(),
        observer_after_spawn_silences_report::scenario(),
        observer_expiry_notice::scenario(),
        observer_settles::scenario(),
        timer_observer::scenario(),
        todo_after_compaction::scenario(),
        todo_deny_removes_tool::scenario(),
        attachment_names::scenario(),
        compaction_keeps_question::scenario(),
        switched_off::scenario(),
        recordings::sent_to_the_model(),
        recordings::written_down(),
        recordings::written_down_elsewhere(),
        todo_ends_turn::scenario(),
        todo_write_update_status::scenario(),
        usage_limit_carries_on::scenario(),
        provider_wait_carries_on::scenario(),
    ];
    fixtures.extend(provider_family_errors::scenarios());
    fixtures
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fixture_is_unique_and_valid() {
        let fixtures = all();
        assert_eq!(fixtures.len(), 111);
        let mut slugs = std::collections::BTreeSet::new();
        let mut ids = std::collections::BTreeSet::new();
        for fixture in fixtures {
            fixture.validate().unwrap();
            assert!(slugs.insert(fixture.slug));
            assert!(ids.insert(fixture.scenario.id));
        }
    }
}
