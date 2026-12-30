#!/usr/bin/env nu
# Host-side editor correctness only: no iOS/Android UI or device acceptance.
# Cargo dependencies and Linux platform packages are provisioned by the caller.

export def commands []: nothing -> list<record> {
    let ui = [
        editor_transactions_reject_stale_focus_invalid_boundaries_and_partial_input
        editor_marked_selection_checks_boundaries_and_commits_once
        marked_selection_caret_and_rectangles_use_shaped_run_and_refuse_stale_updates
        marked_selection_geometry_refuses_span_overflow
        regression_preedit_virtually_replaces_selected_committed_range
        virtual_document_geometry_uses_painted_runs_and_rejects_stale_requests
        virtual_geometry_refuses_visual_bidi_join_ambiguity
        editor_generation_rejects_restored_text_selection_and_composition
        editor_generation_exhaustion_fails_closed
    ]
    let ios = [
        utf16_boundaries_refuse_surrogate_and_invalid_utf8_byte_splits
        marked_backspace_updates_preedit_without_deleting_committed_selection
        virtual_composition_replaces_selection_and_commits_once
        stale_focus_and_selection_refuse_transactions
        marked_selection_changes_do_not_change_committed_text
    ]
    let transport = [
        guarded_composition_and_commit_reject_stale_focus
        host_publishes_current_snapshot_when_generation_or_focus_epoch_is_stale
        split_utf8_preedit_refused_without_losing_previous_state
        queue_is_bounded_and_closed_host_refuses
        suspended_host_disconnects_pending_and_old_clients_before_fresh_session
        native_close_wins_before_admission_and_old_request_cannot_mutate
        cloneable_cancellation_prevents_dispatch_without_reply_ownership
    ]
    let base = [cargo test --locked --offline --jobs 2 --color never]
    let fixed = ($ui | each {|name| {kind: fixed, name: $'textinput::tests::($name)', args: [-p fusuma-ui --lib]} })
    let alloc = ($ui | each {|name| {kind: alloc, name: $'textinput::tests::($name)', args: [-p fusuma-ui --lib --features alloc]} })
    let shaped = [{kind: shaped, name: 'textinput::tests::marked_internal_caret_and_selection_use_parley_bidi_geometry', args: [-p fusuma-ui --lib --features 'alloc,q5-shaped-caret-test']}]
    let ios_tests = ($ios | each {|name| {kind: ios-adapter, name: $'editor::tests::($name)', args: [-p fusuma-gallery-ios --lib]} })
    let bridge = ($transport | each {|name| {kind: transport, name: $name, args: [-p fusuma-platform-desktop --test editor_bridge]} })
    let android = ([virtual_document_retains_selection_direction_and_utf16 composing_cursor_and_commit_are_fail_closed finish_preserves_guard_and_only_commits_an_end_caret bad_byte_offsets_never_produce_a_document deletion_respects_utf16_codepoints_graphemes_and_guard deletion_shortens_marked_text_without_touching_original_selection] | each {|name|
        {kind: android-adapter, name: $'editor_bridge::android::tests::($name)', args: [-p fusuma-platform-desktop --lib]}
    })
    let ios_native = ([byte_ranges_preserve_surrogates_and_virtual_replacement snapshot_ffi_exposes_virtual_utf16_selection_and_marked_range null_handles_do_not_expose_or_edit_a_document] | each {|name|
        {kind: ios-native-ffi, name: $'text_input::tests::($name)', args: [-p fusuma-gallery-ios --lib]}
    })
    let cancellable = ([cancelled_native_request_cannot_modify_the_editor dropped_native_ticket_cancels_before_app_thread_dispatch cancellation_after_execution_starts_never_claims_no_mutation] | each {|name|
        {kind: transport, name: $name, args: [-p fusuma-platform-desktop --test editor_bridge]}
    })
    let doctor = ([mobile_areas_are_distinct_and_named_incompatible_hosts_fail android_requires_both_abis_and_does_not_claim_a_verified_device a_synthetic_ready_click_host_still_does_not_claim_build_or_device project_targets_override_user_and_command_overrides_project invalid_target_layers_are_named_and_never_ignored_even_when_overridden] | each {|name|
        {kind: doctor, name: $name, args: [-p fusuma-doctor --test doctor]}
    })
    let declarative = [{kind: declarative, name: declarative_text_round_trip_invalidates_guard_in_same_focus_session, args: [-p fusuma --test editor_generation]}]
    let focus = [{kind: transport, name: 'wake_tests::android_editor_focus_transitions_track_owner_epoch_blur_and_resume', args: [-p fusuma-platform-desktop --lib]}]
    let gallery = ([mobile_gallery_pages_and_parts_are_reachable_in_phone_viewports mobile_gallery_page_scrolls_by_pointer_drag mobile_gallery_focused_field_survives_keyboard_inset] | each {|name|
        {kind: gallery, name: $'tests::($name)', args: [-p fusuma-gallery --lib]}
    })
    [...$fixed ...$alloc ...$shaped ...$ios_tests ...$bridge ...$android ...$ios_native ...$cancellable ...$doctor ...$declarative ...$focus ...$gallery] | each {|entry|
        $entry | upsert command [...$base ...$entry.args -- --exact $entry.name]
    }
}

# Reject zero, ignored, duplicate, contradictory and truncated libtest output.
export def passed [output: string, name: string]: nothing -> bool {
    let lines = ($output | lines | each {|line| $line | str trim })
    let running = ($lines | where {|line| $line =~ '^running [0-9]+ tests?$' })
    let names = ($lines | where {|line| ($line | str starts-with 'test ') and not ($line | str starts-with 'test result:') })
    let summaries = ($lines | where {|line| $line | str starts-with 'test result:' })
    if ($running != ['running 1 test']) or ($names != [$'test ($name) ... ok']) or ($summaries | length) != 1 { return false }
    $summaries.0 =~ '^test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; [0-9]+ filtered out; finished in [0-9.]+s$'
}

def main [] {
    for test in (commands) {
        print $'▶ mobile editor ($test.kind): ($test.name)'
        let cmd = $test.command
        let result = (do { run-external $cmd.0 ...($cmd | skip 1) } | complete)
        if ($result.stdout | is-not-empty) { print $result.stdout }
        if ($result.stderr | is-not-empty) { print --stderr $result.stderr }
        if $result.exit_code != 0 or not (passed $result.stdout $test.name) {
            error make {msg: $'mobile editor test did not execute exactly once and pass: ($test.name)'}
        }
    }
    print 'Host editor fixtures passed; no native IME, device, or presentation acceptance is implied.'
}
