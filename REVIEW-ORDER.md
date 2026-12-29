# The order of my open pull requests at iii-hq/workers

Made from GitHub and git on 29 December 2026, 17:23 (Swiss time). How to use it: see the guide in the issue. Within a stack, a pull request comes after everything it stands on, and those that let the most others through come early. "Only its own change" compares a branch with the one directly below it; where a pull request stands on several, its description says what is new.

886 open, 62 stacks, 237 single ones.

## Stack 1: 400 parts

1. [#2661](https://github.com/iii-hq/workers/pull/2661) fix(ade): an Enter waits for the list of models instead of failing without one
2. [#2622](https://github.com/iii-hq/workers/pull/2622) fix(ade): Stop brings a queued message back after a break in the connection · stands on [#2661](https://github.com/iii-hq/workers/pull/2661) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/enter-waits-for-the-model...ade/queue-read-again)
3. [#3213](https://github.com/iii-hq/workers/pull/3213) feat(harness): on-pre-call hooks can cover other harnesses' chats
4. [#2674](https://github.com/iii-hq/workers/pull/2674) feat(ade): the text engine for a TipTap composer, reading today's drafts
5. [#2596](https://github.com/iii-hq/workers/pull/2596) refactor(ade): the chat talks to its composer through one typed host
6. [#2705](https://github.com/iii-hq/workers/pull/2705) feat(ade): a TipTap editor for the chat's draft · stands on [#2674](https://github.com/iii-hq/workers/pull/2674) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/text-engine...composer/tiptap-editor)
7. [#2681](https://github.com/iii-hq/workers/pull/2681) fix(ade): the chat list goes on past the newest 200 sessions
8. [#2645](https://github.com/iii-hq/workers/pull/2645) fix(provider-anthropic,provider-openai,provider-openai-codex): "Default" is the model's own effort
9. [#2667](https://github.com/iii-hq/workers/pull/2667) feat(ade): the CI count of a pull request, live
10. [#2646](https://github.com/iii-hq/workers/pull/2646) feat(llm-router,ade): Default says which effort it stands for · stands on [#2645](https://github.com/iii-hq/workers/pull/2645) · [only its own change](https://github.com/JustYannicc/workers/compare/models/default-is-the-models-own...models/default-says-its-level)
11. [#2660](https://github.com/iii-hq/workers/pull/2660) feat(llm-router): the model file is downloaded every hour · stands on [#2646](https://github.com/iii-hq/workers/pull/2646) · [only its own change](https://github.com/JustYannicc/workers/compare/models/default-says-its-level...models/hourly-model-file)
12. [#2804](https://github.com/iii-hq/workers/pull/2804) fix(ade): a chat that finishes out of sight no longer misses its mark
13. [#2680](https://github.com/iii-hq/workers/pull/2680) feat(provider-openai): each GPT model offers its own effort levels, max included · stands on [#2660](https://github.com/iii-hq/workers/pull/2660) · [only its own change](https://github.com/JustYannicc/workers/compare/models/hourly-model-file...models/gpt-efforts)
14. [#2742](https://github.com/iii-hq/workers/pull/2742) feat(ade): a chat's row says in words what the chat does
15. [#2716](https://github.com/iii-hq/workers/pull/2716) feat(ade): link a pull request or an issue to a chat, and take it off again · stands on [#2667](https://github.com/iii-hq/workers/pull/2667) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/live-ci-count...ade/linked-items-panel)
16. [#2686](https://github.com/iii-hq/workers/pull/2686) feat(llm-router,harness): what a model lets you choose, as one list · stands on [#2680](https://github.com/iii-hq/workers/pull/2680) · [only its own change](https://github.com/JustYannicc/workers/compare/models/gpt-efforts...models/model-options-harness)
17. [#2687](https://github.com/iii-hq/workers/pull/2687) feat(provider-claude-code): the picker has Claude Code's own models and efforts · stands on [#2686](https://github.com/iii-hq/workers/pull/2686) · [only its own change](https://github.com/JustYannicc/workers/compare/models/model-options-harness...models/claude-code-models)
18. [#2648](https://github.com/iii-hq/workers/pull/2648) fix(ade): a lost answer while Stop takes a message out no longer loses the message · stands on [#2622](https://github.com/iii-hq/workers/pull/2622) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/queue-read-again...ade/unqueue-lost-answer)
19. [#2709](https://github.com/iii-hq/workers/pull/2709) feat(provider-claude-code): Ultracode, fast mode, thinking and the context window can be picked · stands on [#2687](https://github.com/iii-hq/workers/pull/2687) · [only its own change](https://github.com/JustYannicc/workers/compare/models/claude-code-models...models/claude-code-options)
20. [#2893](https://github.com/iii-hq/workers/pull/2893) fix(ade): "Merge when ready" asks before it merges
21. [#2710](https://github.com/iii-hq/workers/pull/2710) feat(provider-openai-codex): every speed tier of a Codex model, and max · stands on [#2709](https://github.com/iii-hq/workers/pull/2709) · [only its own change](https://github.com/JustYannicc/workers/compare/models/claude-code-options...models/codex-tiers)
22. [#2820](https://github.com/iii-hq/workers/pull/2820) feat(ade): one set of diff settings for every diff, and none freezes the console any more
23. [#2699](https://github.com/iii-hq/workers/pull/2699) feat(harness, ade): what you queued waits after a restart instead of sending itself · stands on [#2648](https://github.com/iii-hq/workers/pull/2648) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/unqueue-lost-answer...queue/hold-after-restart)
24. [#2732](https://github.com/iii-hq/workers/pull/2732) feat(acp-client): each model of an agent lists its options, and a message can pick them · stands on [#2710](https://github.com/iii-hq/workers/pull/2710) · [only its own change](https://github.com/JustYannicc/workers/compare/models/codex-tiers...models/acp-options)
25. [#2858](https://github.com/iii-hq/workers/pull/2858) feat(ade): a new chat asks which project it is for
26. [#3429](https://github.com/iii-hq/workers/pull/3429) test(harness): a hook refuses a call another harness's agent wants to make · stands on [#3213](https://github.com/iii-hq/workers/pull/3213) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/other-harnesses...hooks/scenario-other-harness)
27. [#2749](https://github.com/iii-hq/workers/pull/2749) feat(cron): a saved schedule starts an agent of any harness · stands on [#3429](https://github.com/iii-hq/workers/pull/3429) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/scenario-other-harness...cron/agent-in-any-harness)
28. [#2983](https://github.com/iii-hq/workers/pull/2983) feat(harness): a chat at its usage limit carries on by itself
29. [#3005](https://github.com/iii-hq/workers/pull/3005) feat(cron): a late run tells its agent when it was planned · stands on [#2749](https://github.com/iii-hq/workers/pull/2749) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/agent-in-any-harness...cron/late-run-says-so)
30. [#2698](https://github.com/iii-hq/workers/pull/2698) feat(harness,ade): the pre-turn hook reads the prompt, and its refusal says so · stands on [#3213](https://github.com/iii-hq/workers/pull/3213) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/other-harnesses...hooks/prompt-text)
31. [#2647](https://github.com/iii-hq/workers/pull/2647) feat(writing): one small model writes a title for any text
32. [#2744](https://github.com/iii-hq/workers/pull/2744) feat(harness): hooks before the agent adds or completes a task · stands on [#2698](https://github.com/iii-hq/workers/pull/2698) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/prompt-text...hooks/tasks)
33. [#2949](https://github.com/iii-hq/workers/pull/2949) ci(writing): the prompts run with a real model every Monday · stands on [#2647](https://github.com/iii-hq/workers/pull/2647) · [only its own change](https://github.com/JustYannicc/workers/compare/text/one-small-model...writing/prompts-weekly)
34. [#2877](https://github.com/iii-hq/workers/pull/2877) feat(iii-directory): a skill's row says where it comes from
35. [#2745](https://github.com/iii-hq/workers/pull/2745) feat(harness,ade): a hook before a compaction stops it or says what it keeps · stands on [#2744](https://github.com/iii-hq/workers/pull/2744) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/tasks...hooks/compaction)
36. [#2637](https://github.com/iii-hq/workers/pull/2637) perf(ade): build the console with the React Compiler
37. [#2695](https://github.com/iii-hq/workers/pull/2695) feat(ide): the worker makes git worktrees, from the remote's newest commit
38. [#2880](https://github.com/iii-hq/workers/pull/2880) feat(ade): the slash menu lists everything, and workers bring commands
39. [#2762](https://github.com/iii-hq/workers/pull/2762) feat(harness,ade): a hook after a batch of calls · stands on [#2745](https://github.com/iii-hq/workers/pull/2745) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/compaction...hooks/call-batch)
40. [#2908](https://github.com/iii-hq/workers/pull/2908) feat(ade): one system for messages in the corner
41. [#2635](https://github.com/iii-hq/workers/pull/2635) feat(ade): T3 Code's model picker, on iii's models
42. [#3017](https://github.com/iii-hq/workers/pull/3017) feat(cron): a schedule can start a new chat for each run · stands on [#3005](https://github.com/iii-hq/workers/pull/3005) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/late-run-says-so...cron/new-chat-each-run)
43. [#2683](https://github.com/iii-hq/workers/pull/2683) feat(writing): drafts of any kind of text, in the person's style · stands on [#2949](https://github.com/iii-hq/workers/pull/2949) · [only its own change](https://github.com/JustYannicc/workers/compare/writing/prompts-weekly...text/drafts-and-kinds)
44. [#2969](https://github.com/iii-hq/workers/pull/2969) feat(harness): a hook before a sub-agent starts, and its parent at the end · stands on [#2762](https://github.com/iii-hq/workers/pull/2762) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/call-batch...hooks/before-a-sub-agent)
45. [#2708](https://github.com/iii-hq/workers/pull/2708) fix(harness): a question card without a stored entry is answered once
46. [#2876](https://github.com/iii-hq/workers/pull/2876) fix(acp-client): a Codex chat keeps its session when the adapter changes
47. [#3210](https://github.com/iii-hq/workers/pull/3210) feat(cron): every scheduled run of an agent says what time it is · stands on [#3005](https://github.com/iii-hq/workers/pull/3005) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/late-run-says-so...cron/run-says-when)
48. [#2970](https://github.com/iii-hq/workers/pull/2970) feat(harness): a hook at a session's start · stands on [#2969](https://github.com/iii-hq/workers/pull/2969) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/before-a-sub-agent...hooks/at-a-sessions-start)
49. [#2879](https://github.com/iii-hq/workers/pull/2879) feat(acp-client): a connection to Codex's own app server
50. [#3019](https://github.com/iii-hq/workers/pull/3019) feat(cron): a run that finds nothing says so, and one that waits for a person too · stands on [#3017](https://github.com/iii-hq/workers/pull/3017) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/new-chat-each-run...cron/quiet-runs)
51. [#2746](https://github.com/iii-hq/workers/pull/2746) feat(harness, provider-claude-code): an option of a question can show a preview · stands on [#2708](https://github.com/iii-hq/workers/pull/2708) · [only its own change](https://github.com/JustYannicc/workers/compare/questions/answered-once...questions/option-previews)
52. [#2921](https://github.com/iii-hq/workers/pull/2921) feat(ide): a new worktree shares its files with a kept checkout · stands on [#2695](https://github.com/iii-hq/workers/pull/2695) · [only its own change](https://github.com/JustYannicc/workers/compare/worktrees/create...worktrees/fast-checkout)
53. [#2973](https://github.com/iii-hq/workers/pull/2973) feat(harness): hooks before and after a model switch · stands on [#2970](https://github.com/iii-hq/workers/pull/2970) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/at-a-sessions-start...hooks/around-a-model-switch)
54. [#2943](https://github.com/iii-hq/workers/pull/2943) feat(ide, harness): a chat's running servers, live, and Stop for the right one
55. [#3015](https://github.com/iii-hq/workers/pull/3015) feat(ade): a new chat can get a git worktree of its own · stands on [#2858](https://github.com/iii-hq/workers/pull/2858) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/ask-first...worktrees/first-message)
56. [#3016](https://github.com/iii-hq/workers/pull/3016) fix(harness): the turn loop leaves room on the stack in a debug build
57. [#2993](https://github.com/iii-hq/workers/pull/2993) feat(iii-directory): a skill can be asked for in plain words · stands on [#2877](https://github.com/iii-hq/workers/pull/2877) · [only its own change](https://github.com/JustYannicc/workers/compare/commands/skill-origin...skills/phrases-field)
58. [#2666](https://github.com/iii-hq/workers/pull/2666) perf(ade): a streamed reply redraws only its own row · stands on [#2637](https://github.com/iii-hq/workers/pull/2637) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/react-compiler-on...ade/message-list-redraws)
59. [#3253](https://github.com/iii-hq/workers/pull/3253) fix(cron): what a chat observed before a scheduled run does not hold it · stands on [#3019](https://github.com/iii-hq/workers/pull/3019) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/quiet-runs...cron/standing-reminders-hold-no-run)
60. [#2922](https://github.com/iii-hq/workers/pull/2922) feat(ide): the worker removes the worktrees it made, when nothing gets lost · stands on [#2921](https://github.com/iii-hq/workers/pull/2921) · [only its own change](https://github.com/JustYannicc/workers/compare/worktrees/fast-checkout...worktrees/tidy)
61. [#2976](https://github.com/iii-hq/workers/pull/2976) feat(ade): T3 Code's "Add project" screen · stands on [#2858](https://github.com/iii-hq/workers/pull/2858), [#2908](https://github.com/iii-hq/workers/pull/2908)
62. [#2800](https://github.com/iii-hq/workers/pull/2800) fix(ade): a sent message no longer comes back as a draft
63. [#2644](https://github.com/iii-hq/workers/pull/2644) feat(ade): chats have no description any more
64. [#3189](https://github.com/iii-hq/workers/pull/3189) feat(cron): a chat's side panel lists the schedules that write into it
65. [#3222](https://github.com/iii-hq/workers/pull/3222) feat(harness): hooks for a turn that failed and a call that was refused · stands on [#2973](https://github.com/iii-hq/workers/pull/2973) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/around-a-model-switch...hooks/failed-and-refused)
66. [#3022](https://github.com/iii-hq/workers/pull/3022) fix(ade): a message waits for the chat's permission mode
67. [#3356](https://github.com/iii-hq/workers/pull/3356) feat(cron): a schedule waits while its model is at its limit, then runs once · stands on [#3210](https://github.com/iii-hq/workers/pull/3210), [#3253](https://github.com/iii-hq/workers/pull/3253)
68. [#3125](https://github.com/iii-hq/workers/pull/3125) feat(ade,ide): one shared terminal on Ghostty's engine, and the IDE on it
69. [#3122](https://github.com/iii-hq/workers/pull/3122) feat(iii-directory): the skill list says each skill's name
70. [#3260](https://github.com/iii-hq/workers/pull/3260) feat(harness): the hook list names the events other workers announce · stands on [#3222](https://github.com/iii-hq/workers/pull/3222) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/failed-and-refused...hooks/other-events)
71. [#2924](https://github.com/iii-hq/workers/pull/2924) feat(ide): what a worktree costs in disk space is known before · stands on [#2922](https://github.com/iii-hq/workers/pull/2922) · [only its own change](https://github.com/JustYannicc/workers/compare/worktrees/tidy...worktrees/disk-room)
72. [#3293](https://github.com/iii-hq/workers/pull/3293) feat(harness): skills and MCP servers on or off, per project
73. [#2856](https://github.com/iii-hq/workers/pull/2856) feat(ade): a chat has an address of its own · stands on [#2800](https://github.com/iii-hq/workers/pull/2800) · [only its own change](https://github.com/JustYannicc/workers/compare/fix/sent-message-stays-sent...ade/chat-address)
74. [#2895](https://github.com/iii-hq/workers/pull/2895) feat(ade): a chat opens where you left it, and the line you read stays · stands on [#2666](https://github.com/iii-hq/workers/pull/2666) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/message-list-redraws...chat/reading-place)
75. [#2994](https://github.com/iii-hq/workers/pull/2994) feat(harness, ide, provider-claude-code): one list of what a chat waits for · stands on [#2943](https://github.com/iii-hq/workers/pull/2943) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/running-servers...waiting/list-on-main)
76. [#2988](https://github.com/iii-hq/workers/pull/2988) feat(ide): the writing worker writes the commit message, in your style · stands on [#2683](https://github.com/iii-hq/workers/pull/2683) · [only its own change](https://github.com/JustYannicc/workers/compare/text/drafts-and-kinds...writing/commit-box)
77. [#2654](https://github.com/iii-hq/workers/pull/2654) feat(harness)!: agents write no chat description any more · stands on [#2644](https://github.com/iii-hq/workers/pull/2644) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/no-chat-description...harness/no-chat-description)
78. [#3329](https://github.com/iii-hq/workers/pull/3329) feat(ade): the copy button of your own message stands under the bubble
79. [#3261](https://github.com/iii-hq/workers/pull/3261) feat(harness): a hook before a slash command · stands on [#3260](https://github.com/iii-hq/workers/pull/3260) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/other-events...hooks/pre-command)
80. [#3166](https://github.com/iii-hq/workers/pull/3166) feat(ade): a new chat asks what to build in the project
81. [#3342](https://github.com/iii-hq/workers/pull/3342) feat(harness): ask whether a chat would run into its usage limit · stands on [#2983](https://github.com/iii-hq/workers/pull/2983) · [only its own change](https://github.com/JustYannicc/workers/compare/limits/harness-waits...limits/can-it-run-now)
82. [#2697](https://github.com/iii-hq/workers/pull/2697) feat(harness): a project says whether new chats get a worktree, and holds its scripts
83. [#3378](https://github.com/iii-hq/workers/pull/3378) refactor(cron): the harness says whether a limit is the run's own · stands on [#3356](https://github.com/iii-hq/workers/pull/3356) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/waits-for-its-model...cron/asks-one-function-for-the-limit)
84. [#3323](https://github.com/iii-hq/workers/pull/3323) feat(cron): the page lists the saved schedules and edits them · stands on [#3189](https://github.com/iii-hq/workers/pull/3189) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/schedules-beside-chat...cron/page-saved-schedules)
85. [#3014](https://github.com/iii-hq/workers/pull/3014) feat(acp-client): look through the ACP registry and install an agent from it
86. [#3099](https://github.com/iii-hq/workers/pull/3099) feat(ide): Generate follows the project's and the repository's writing settings · stands on [#2988](https://github.com/iii-hq/workers/pull/2988) · [only its own change](https://github.com/JustYannicc/workers/compare/writing/commit-box...writing/commit-box-project)
87. [#3442](https://github.com/iii-hq/workers/pull/3442) feat: a private repository is cloned with the connected GitHub account · stands on [#2924](https://github.com/iii-hq/workers/pull/2924) · [only its own change](https://github.com/JustYannicc/workers/compare/worktrees/disk-room...projects/clone-with-account)
88. [#3228](https://github.com/iii-hq/workers/pull/3228) feat(ade): a new chat's project is picked in the command palette · stands on [#2976](https://github.com/iii-hq/workers/pull/2976) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/add-project...palette/new-chat-in)
89. [#3079](https://github.com/iii-hq/workers/pull/3079) feat(acp-client): Muse Code is found when it is installed
90. [#2809](https://github.com/iii-hq/workers/pull/2809) feat(ade): a dangerous yes says what it does
91. [#3376](https://github.com/iii-hq/workers/pull/3376) fix(ide): Generate only names protected files
92. [#3263](https://github.com/iii-hq/workers/pull/3263) feat(harness): a hook after a conversation moved to another folder · stands on [#3261](https://github.com/iii-hq/workers/pull/3261) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/pre-command...hooks/folder-change)
93. [#3236](https://github.com/iii-hq/workers/pull/3236) feat(ade): the @ menu finds names with spaces
94. [#3274](https://github.com/iii-hq/workers/pull/3274) feat(acp-client): a library can be installed, and a program of iii's own runs it · stands on [#3014](https://github.com/iii-hq/workers/pull/3014) · [only its own change](https://github.com/JustYannicc/workers/compare/agents/from-the-registry...agents/library-install)
95. [#3284](https://github.com/iii-hq/workers/pull/3284) fix(ade): a chat whose folder is gone stays where it is
96. [#3003](https://github.com/iii-hq/workers/pull/3003) feat(ade): choose which single rows the Context panel shows · stands on [#2716](https://github.com/iii-hq/workers/pull/2716) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/linked-items-panel...ade/panel-choose-rows)
97. [#3229](https://github.com/iii-hq/workers/pull/3229) feat(ade): the command palette finds projects · stands on [#3228](https://github.com/iii-hq/workers/pull/3228) · [only its own change](https://github.com/JustYannicc/workers/compare/palette/new-chat-in...palette/projects-found)
98. [#2920](https://github.com/iii-hq/workers/pull/2920) feat(providers): "Default" is the model's own effort with every provider · stands on [#2732](https://github.com/iii-hq/workers/pull/2732) · [only its own change](https://github.com/JustYannicc/workers/compare/models/acp-options...models/default-in-every-provider)
99. [#3065](https://github.com/iii-hq/workers/pull/3065) feat(ide): env of shell::exec takes fewer variables
100. [#3434](https://github.com/iii-hq/workers/pull/3434) feat(harness, acp-client): a harness can say what to know before its first message
101. [#3226](https://github.com/iii-hq/workers/pull/3226) feat(ade): the chat list starts with one row: Search, view options, New chat
102. [#3264](https://github.com/iii-hq/workers/pull/3264) feat(harness,context-manager): the compaction hook is asked inside a turn too · stands on [#3263](https://github.com/iii-hq/workers/pull/3263) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/folder-change...hooks/pre-compact-everywhere)
103. [#2519](https://github.com/iii-hq/workers/pull/2519) feat(approval-gate): a list of the callers who may decide
104. [#3504](https://github.com/iii-hq/workers/pull/3504) feat(cron): a run whose provider is away or signed out waits, and is tried again without a second prompt · stands on [#3378](https://github.com/iii-hq/workers/pull/3378) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/asks-one-function-for-the-limit...cron/waits-for-a-provider)
105. [#3136](https://github.com/iii-hq/workers/pull/3136) refactor(ade): the console's warnings are drawn by one part · stands on [#2809](https://github.com/iii-hq/workers/pull/2809) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/names-and-marks...ade/one-banner)
106. [#2823](https://github.com/iii-hq/workers/pull/2823) fix(ade): the composer says what really holds for permissions
107. [#2997](https://github.com/iii-hq/workers/pull/2997) feat(ide, provider-claude-code): a background command that a restart ends or loses says so in its chat · stands on [#2994](https://github.com/iii-hq/workers/pull/2994) · [only its own change](https://github.com/JustYannicc/workers/compare/waiting/list-on-main...waiting/lost-on-main)
108. [#2897](https://github.com/iii-hq/workers/pull/2897) feat(ade): the side panel says what a chat is watching, and why it stopped
109. [#3485](https://github.com/iii-hq/workers/pull/3485) feat(harness): a message nobody sits in front of waits for its provider · stands on [#3342](https://github.com/iii-hq/workers/pull/3342) · [only its own change](https://github.com/JustYannicc/workers/compare/limits/can-it-run-now...limits/provider-away)
110. [#2925](https://github.com/iii-hq/workers/pull/2925) feat(ide): the worker clones repositories in the background · stands on [#3442](https://github.com/iii-hq/workers/pull/3442) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/clone-with-account...projects/clone)
111. [#3035](https://github.com/iii-hq/workers/pull/3035) feat(ade): a pull request's row has a button for what comes next · stands on [#2893](https://github.com/iii-hq/workers/pull/2893) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/merge-when-ready-asks...ade/panel-pr-buttons)
112. [#3373](https://github.com/iii-hq/workers/pull/3373) feat(cron): the form offers a new chat for each run, and quiet runs · stands on [#3019](https://github.com/iii-hq/workers/pull/3019), [#3323](https://github.com/iii-hq/workers/pull/3323)
113. [#2901](https://github.com/iii-hq/workers/pull/2901) feat(ade): open a chat in its own browser window · stands on [#2856](https://github.com/iii-hq/workers/pull/2856) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/chat-address...ade/chat-window)
114. [#3287](https://github.com/iii-hq/workers/pull/3287) feat(ide): Generate names branches and stashes, in the person's style · stands on [#3099](https://github.com/iii-hq/workers/pull/3099), [#3376](https://github.com/iii-hq/workers/pull/3376)
115. [#3040](https://github.com/iii-hq/workers/pull/3040) feat(ade): find in the whole chat · stands on [#2895](https://github.com/iii-hq/workers/pull/2895) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/reading-place...chat/find)
116. [#2857](https://github.com/iii-hq/workers/pull/2857) feat(harness): a sub-agent can have a git worktree of its own · stands on [#2697](https://github.com/iii-hq/workers/pull/2697) · [only its own change](https://github.com/JustYannicc/workers/compare/worktrees/setting...worktrees/spawn)
117. [#3526](https://github.com/iii-hq/workers/pull/3526) feat(ade): "Add project" clones with the connected GitHub account · stands on [#2976](https://github.com/iii-hq/workers/pull/2976) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/add-project...projects/clone-with-account-page)
118. [#3289](https://github.com/iii-hq/workers/pull/3289) feat(cron): a schedule's time zone goes to the harness with each run · stands on [#3210](https://github.com/iii-hq/workers/pull/3210) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/run-says-when...cron/passes-its-time-zone)
119. [#3487](https://github.com/iii-hq/workers/pull/3487) fix(claude-code,pi): the terminal waits for output that is only late
120. [#2824](https://github.com/iii-hq/workers/pull/2824) feat(ade): the permissions are in sight on a phone too · stands on [#2823](https://github.com/iii-hq/workers/pull/2823) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/permissions-say-what-holds...ade/permissions-on-the-phone)
121. [#3443](https://github.com/iii-hq/workers/pull/3443) test(writing): branch names and stash messages are among the weekly cases · stands on [#3287](https://github.com/iii-hq/workers/pull/3287) · [only its own change](https://github.com/JustYannicc/workers/compare/writing/more-kinds...writing/kind-cases)
122. [#3265](https://github.com/iii-hq/workers/pull/3265) feat(harness): a hook that sets a folder up once · stands on [#3264](https://github.com/iii-hq/workers/pull/3264) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/pre-compact-everywhere...hooks/folder-opened)
123. [#3623](https://github.com/iii-hq/workers/pull/3623) fix(provider-claude-code): Claude Code goes on in the folder its chat is given
124. [#2894](https://github.com/iii-hq/workers/pull/2894) ci: warn about new long files and new lint findings, not old ones
125. [#3094](https://github.com/iii-hq/workers/pull/3094) feat(harness): an agent can say what only the person can do · stands on [#2997](https://github.com/iii-hq/workers/pull/2997) · [only its own change](https://github.com/JustYannicc/workers/compare/waiting/lost-on-main...waiting/needs-person)
126. [#2923](https://github.com/iii-hq/workers/pull/2923) feat(harness): old worktrees go by themselves, when the person wants that · stands on [#2857](https://github.com/iii-hq/workers/pull/2857) · [only its own change](https://github.com/JustYannicc/workers/compare/worktrees/spawn...worktrees/tidy-runs)
127. [#2972](https://github.com/iii-hq/workers/pull/2972) feat(providers): what a provider says about its models wins, and its levels are sent · stands on [#2920](https://github.com/iii-hq/workers/pull/2920) · [only its own change](https://github.com/JustYannicc/workers/compare/models/default-in-every-provider...models/providers-first)
128. [#2752](https://github.com/iii-hq/workers/pull/2752) feat(ade): lint text that would stand still in a compiled component · stands on [#2637](https://github.com/iii-hq/workers/pull/2637) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/react-compiler-on...ade/lint-hidden-reads)
129. [#3051](https://github.com/iii-hq/workers/pull/3051) feat(ide): a command can use a secret its caller isn't given · stands on [#3065](https://github.com/iii-hq/workers/pull/3065) · [only its own change](https://github.com/JustYannicc/workers/compare/shell/env-names...shell/secret-env)
130. [#2870](https://github.com/iii-hq/workers/pull/2870) feat(ade): coming back after a break keeps the page
131. [#3437](https://github.com/iii-hq/workers/pull/3437) feat(cron): the console says that a schedule waits for its limit, and until when · stands on [#3356](https://github.com/iii-hq/workers/pull/3356), [#3373](https://github.com/iii-hq/workers/pull/3373)
132. [#2896](https://github.com/iii-hq/workers/pull/2896) feat(ade): a line map beside a chat · stands on [#2895](https://github.com/iii-hq/workers/pull/2895) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/reading-place...chat/line-map)
133. [#3454](https://github.com/iii-hq/workers/pull/3454) test(harness): a schedule waits for its limit, with the real cron and harness · stands on [#3342](https://github.com/iii-hq/workers/pull/3342), [#3378](https://github.com/iii-hq/workers/pull/3378)
134. [#3383](https://github.com/iii-hq/workers/pull/3383) feat(ade): a new chat in this project, or without one, with one key · stands on [#3226](https://github.com/iii-hq/workers/pull/3226), [#3229](https://github.com/iii-hq/workers/pull/3229)
135. [#2948](https://github.com/iii-hq/workers/pull/2948) feat(ade): notices about chats, decided once for every device · stands on [#2901](https://github.com/iii-hq/workers/pull/2901), [#2908](https://github.com/iii-hq/workers/pull/2908)
136. [#2843](https://github.com/iii-hq/workers/pull/2843) feat(ade): a chat keeps the folder it was started in, and the row to choose it goes · stands on [#3284](https://github.com/iii-hq/workers/pull/3284) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/folder-is-gone...ade/folder-row-while-new)
137. [#3395](https://github.com/iii-hq/workers/pull/3395) test(ide): the fast checkout's tests can't skip themselves in CI · stands on [#2921](https://github.com/iii-hq/workers/pull/2921) · [only its own change](https://github.com/JustYannicc/workers/compare/worktrees/fast-checkout...worktrees/clone-in-ci)
138. [#3494](https://github.com/iii-hq/workers/pull/3494) fix(ade): a copy that fails says so · stands on [#2908](https://github.com/iii-hq/workers/pull/2908) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/toasts...ade/copy-that-fails)
139. [#3438](https://github.com/iii-hq/workers/pull/3438) refactor(ide): pages ask the worker for a repository's name and host · stands on [#3099](https://github.com/iii-hq/workers/pull/3099) · [only its own change](https://github.com/JustYannicc/workers/compare/writing/commit-box-project...ide/repository-host)
140. [#3613](https://github.com/iii-hq/workers/pull/3613) feat(ide): a setting for the hosts repositories are cloned from · stands on [#2925](https://github.com/iii-hq/workers/pull/2925) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/clone...projects/clone-hosts)
141. [#3082](https://github.com/iii-hq/workers/pull/3082) feat(acp-client): nine more agents are found when they are installed · stands on [#3079](https://github.com/iii-hq/workers/pull/3079) · [only its own change](https://github.com/JustYannicc/workers/compare/agents/muse-code...agents/more-agents)
142. [#3560](https://github.com/iii-hq/workers/pull/3560) test(github): the account's checks on a real engine · stands on [#3442](https://github.com/iii-hq/workers/pull/3442) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/clone-with-account...projects/account-engine-test)
143. [#3455](https://github.com/iii-hq/workers/pull/3455) feat(cron): no prompt is added while the agent of the last run is still at it · stands on [#3289](https://github.com/iii-hq/workers/pull/3289) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/passes-its-time-zone...cron/skips-while-its-agent-works)
144. [#3477](https://github.com/iii-hq/workers/pull/3477) feat(cron): the Schedules page comes back the way you left it · stands on [#3323](https://github.com/iii-hq/workers/pull/3323) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/page-saved-schedules...cron/page-comes-back)
145. [#3344](https://github.com/iii-hq/workers/pull/3344) feat(ade): a chat whose worktree was cleaned up gets it back · stands on [#3284](https://github.com/iii-hq/workers/pull/3284) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/folder-is-gone...worktrees/bring-back-page)
146. [#3514](https://github.com/iii-hq/workers/pull/3514) fix(harness): a chat no longer says that it tries again after the harness went down · stands on [#2983](https://github.com/iii-hq/workers/pull/2983) · [only its own change](https://github.com/JustYannicc/workers/compare/limits/harness-waits...limits/settle-at-start)
147. [#3575](https://github.com/iii-hq/workers/pull/3575) feat(harness): a chat at its usage limit looks again as soon as there is room · stands on [#3485](https://github.com/iii-hq/workers/pull/3485) · [only its own change](https://github.com/JustYannicc/workers/compare/limits/provider-away...limits/room-again)
148. [#3076](https://github.com/iii-hq/workers/pull/3076) feat(llm-router, harness): older models fold away for every harness · stands on [#2686](https://github.com/iii-hq/workers/pull/2686) · [only its own change](https://github.com/JustYannicc/workers/compare/models/model-options-harness...models/older-models)
149. [#3131](https://github.com/iii-hq/workers/pull/3131) feat(provider-claude-code): the chat says when Claude Code runs another model or speed than you picked · stands on [#2732](https://github.com/iii-hq/workers/pull/2732) · [only its own change](https://github.com/JustYannicc/workers/compare/models/acp-options...models/what-really-runs)
150. [#3026](https://github.com/iii-hq/workers/pull/3026) test(harness): real-engine scenarios for the sub-agent and the batch hook · stands on [#2973](https://github.com/iii-hq/workers/pull/2973) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/around-a-model-switch...hooks/real-engine-scenarios)
151. [#3266](https://github.com/iii-hq/workers/pull/3266) feat(harness,ade): a hook decides what is shown of a reply · stands on [#3265](https://github.com/iii-hq/workers/pull/3265) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/folder-opened...hooks/message-shown)
152. [#3071](https://github.com/iii-hq/workers/pull/3071) feat(writing): check whether an agent's turn shows that a goal is met · stands on [#2949](https://github.com/iii-hq/workers/pull/2949) · [only its own change](https://github.com/JustYannicc/workers/compare/writing/prompts-weekly...writing/goal-check)
153. [#3178](https://github.com/iii-hq/workers/pull/3178) feat(ide): a worktree that was cleaned up can come back · stands on [#2922](https://github.com/iii-hq/workers/pull/2922) · [only its own change](https://github.com/JustYannicc/workers/compare/worktrees/tidy...worktrees/bring-back)
154. [#2671](https://github.com/iii-hq/workers/pull/2671) feat(harness, ade): context-items counts a pull request's checks · stands on [#2667](https://github.com/iii-hq/workers/pull/2667) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/live-ci-count...harness/check-counts)
155. [#2936](https://github.com/iii-hq/workers/pull/2936) feat(ide): the worker makes a new repository from a name · stands on [#2925](https://github.com/iii-hq/workers/pull/2925) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/clone...projects/new-repository)
156. [#2703](https://github.com/iii-hq/workers/pull/2703) feat(console-ui): build a worker page with the React Compiler, Functions and Observers first · stands on [#2637](https://github.com/iii-hq/workers/pull/2637) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/react-compiler-on...ui/react-compiler-option)
157. [#3216](https://github.com/iii-hq/workers/pull/3216) feat(provider-claude-code): iii's hooks can refuse Claude Code's tool calls · stands on [#3213](https://github.com/iii-hq/workers/pull/3213) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/other-harnesses...hooks/claude-code-calls)
158. [#3301](https://github.com/iii-hq/workers/pull/3301) feat(ide): the steps of a worktree that is being made, and a way to stop it · stands on [#2695](https://github.com/iii-hq/workers/pull/2695) · [only its own change](https://github.com/JustYannicc/workers/compare/worktrees/create...worktrees/setup-steps)
159. [#2926](https://github.com/iii-hq/workers/pull/2926) feat(harness): the model, effort and options a new chat starts with · stands on [#2732](https://github.com/iii-hq/workers/pull/2732) · [only its own change](https://github.com/JustYannicc/workers/compare/models/acp-options...models/defaults)
160. [#3044](https://github.com/iii-hq/workers/pull/3044) feat(ade): a chat's side panel lists its running servers, opens and stops them · stands on [#3003](https://github.com/iii-hq/workers/pull/3003) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/panel-choose-rows...ade/panel-servers)
161. [#2750](https://github.com/iii-hq/workers/pull/2750) perf(ade): a reply being written leaves the chat list and the composer alone · stands on [#2666](https://github.com/iii-hq/workers/pull/2666) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/message-list-redraws...ade/react-compiler-chat)
162. [#2906](https://github.com/iii-hq/workers/pull/2906) feat(ade): check counts follow GitHub's event where the chat watches · stands on [#2667](https://github.com/iii-hq/workers/pull/2667), [#2897](https://github.com/iii-hq/workers/pull/2897)
163. [#2520](https://github.com/iii-hq/workers/pull/2520) feat(approval-gate): a single-use receipt for a person's allow · stands on [#2519](https://github.com/iii-hq/workers/pull/2519) · [only its own change](https://github.com/JustYannicc/workers/compare/approval-gate/deciders...approval-gate/single-use-receipts)
164. [#2975](https://github.com/iii-hq/workers/pull/2975) feat(clients): the thinking levels are the model's own · stands on [#2972](https://github.com/iii-hq/workers/pull/2972) · [only its own change](https://github.com/JustYannicc/workers/compare/models/providers-first...models/clients-on-top)
165. [#3637](https://github.com/iii-hq/workers/pull/3637) feat(harness): an agent takes its chat into a git worktree of its own · stands on [#2923](https://github.com/iii-hq/workers/pull/2923), [#3623](https://github.com/iii-hq/workers/pull/3623)
166. [#2883](https://github.com/iii-hq/workers/pull/2883) feat(ade): /usage-limits shows how much of the plan is used · stands on [#2880](https://github.com/iii-hq/workers/pull/2880) · [only its own change](https://github.com/JustYannicc/workers/compare/slash/own-commands...slash/usage-limits)
167. [#3050](https://github.com/iii-hq/workers/pull/3050) feat(ade): an eye on the pull request a chat watches · stands on [#2897](https://github.com/iii-hq/workers/pull/2897), [#3035](https://github.com/iii-hq/workers/pull/3035)
168. [#3322](https://github.com/iii-hq/workers/pull/3322) fix(ide): background jobs end with a worker that is killed or crashes · stands on [#2943](https://github.com/iii-hq/workers/pull/2943) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/running-servers...ade/jobs-end-with-the-worker)
169. [#3010](https://github.com/iii-hq/workers/pull/3010) feat(ade): the console can speak another language, the General page first · stands on [#2752](https://github.com/iii-hq/workers/pull/2752), [#2894](https://github.com/iii-hq/workers/pull/2894)
170. [#3306](https://github.com/iii-hq/workers/pull/3306) feat(ade): a card shows how a new chat's worktree is set up · stands on [#3015](https://github.com/iii-hq/workers/pull/3015) · [only its own change](https://github.com/JustYannicc/workers/compare/worktrees/first-message...worktrees/setup-card)
171. [#3513](https://github.com/iii-hq/workers/pull/3513) feat(cron): the console says that a run waits for its provider, or for somebody to sign in · stands on [#3437](https://github.com/iii-hq/workers/pull/3437), [#3504](https://github.com/iii-hq/workers/pull/3504)
172. [#3084](https://github.com/iii-hq/workers/pull/3084) feat(ade): keys for the previous and the next turn of a chat · stands on [#2896](https://github.com/iii-hq/workers/pull/2896) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/line-map...chat/turn-keys)
173. [#3139](https://github.com/iii-hq/workers/pull/3139) feat(ade): a search hit opens the chat at its message · stands on [#3040](https://github.com/iii-hq/workers/pull/3040) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/find...chat/open-at-the-hit)
174. [#3439](https://github.com/iii-hq/workers/pull/3439) feat(harness): a hook can tell another harness's agent something with a message · stands on [#3213](https://github.com/iii-hq/workers/pull/3213) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/other-harnesses...hooks/text-with-a-message)
175. [#3517](https://github.com/iii-hq/workers/pull/3517) test(harness): a scheduled run waits for a sign-in, with the real cron and harness · stands on [#3454](https://github.com/iii-hq/workers/pull/3454), [#3485](https://github.com/iii-hq/workers/pull/3485), [#3504](https://github.com/iii-hq/workers/pull/3504)
176. [#3074](https://github.com/iii-hq/workers/pull/3074) feat(ade): fix a pull request in a new chat with a worktree of its own · stands on [#3015](https://github.com/iii-hq/workers/pull/3015), [#3035](https://github.com/iii-hq/workers/pull/3035)
177. [#3179](https://github.com/iii-hq/workers/pull/3179) feat(ade): every source in "Add project" · stands on [#3526](https://github.com/iii-hq/workers/pull/3526) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/clone-with-account-page...projects/sources-always)
178. [#3230](https://github.com/iii-hq/workers/pull/3230) feat(ade): the ways to add a project are found where projects are · stands on [#3229](https://github.com/iii-hq/workers/pull/3229), [#3526](https://github.com/iii-hq/workers/pull/3526)
179. [#3468](https://github.com/iii-hq/workers/pull/3468) feat(ade): "or start without a project" shows its key, and leaves the project · stands on [#3166](https://github.com/iii-hq/workers/pull/3166), [#3383](https://github.com/iii-hq/workers/pull/3383)
180. [#2845](https://github.com/iii-hq/workers/pull/2845) feat(ade): a lock on the send button · stands on [#2596](https://github.com/iii-hq/workers/pull/2596), [#2622](https://github.com/iii-hq/workers/pull/2622), [#2705](https://github.com/iii-hq/workers/pull/2705) · has a conflict, skip it for now
181. [#2682](https://github.com/iii-hq/workers/pull/2682) fix(ade): a pinned chat stays in the list, however old it is · stands on [#2681](https://github.com/iii-hq/workers/pull/2681) · [only its own change](https://github.com/JustYannicc/workers/compare/chats/list-loads-older...chats/pinned-chats-stay) · has a conflict, skip it for now
182. [#2912](https://github.com/iii-hq/workers/pull/2912) perf(ade): after a break the console asks only which chats changed (stands on #2682 and #2870) · stands on [#2682](https://github.com/iii-hq/workers/pull/2682), [#2870](https://github.com/iii-hq/workers/pull/2870)
183. [#2641](https://github.com/iii-hq/workers/pull/2641) feat(acp-client, ade): an agent's permission requests follow the chat's permission mode · has a conflict, skip it for now
184. [#2739](https://github.com/iii-hq/workers/pull/2739) feat(ade): pinning and archiving in the chat list can be undone · stands on [#2682](https://github.com/iii-hq/workers/pull/2682) · [only its own change](https://github.com/JustYannicc/workers/compare/chats/pinned-chats-stay...sidebar/undo) · has a conflict, skip it for now
185. [#3237](https://github.com/iii-hq/workers/pull/3237) feat(ade): a chat dragged from the list into a chat is mentioned there · has a conflict, skip it for now
186. [#3330](https://github.com/iii-hq/workers/pull/3330) feat(ade): a chat dragged from the list is mentioned in the rich composer too · stands on [#2845](https://github.com/iii-hq/workers/pull/2845), [#3237](https://github.com/iii-hq/workers/pull/3237)
187. [#3048](https://github.com/iii-hq/workers/pull/3048) feat(ade): write "babysit this PR", and the skill comes along · stands on [#2993](https://github.com/iii-hq/workers/pull/2993), [#3330](https://github.com/iii-hq/workers/pull/3330)
188. [#3117](https://github.com/iii-hq/workers/pull/3117) feat(ade): the card of a skill opens its instructions · stands on [#3048](https://github.com/iii-hq/workers/pull/3048) · [only its own change](https://github.com/JustYannicc/workers/compare/skills/phrases-light-up...skills/view-the-instructions)
189. [#2907](https://github.com/iii-hq/workers/pull/2907) feat(ade): one "Chat options" menu in the rich text composer · stands on [#2824](https://github.com/iii-hq/workers/pull/2824), [#2843](https://github.com/iii-hq/workers/pull/2843), [#3330](https://github.com/iii-hq/workers/pull/3330)
190. [#2691](https://github.com/iii-hq/workers/pull/2691) feat(acp-client, ade): the chat's permission mode sets Codex's own mode · stands on [#2641](https://github.com/iii-hq/workers/pull/2641) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/ask-by-default...acp-client/agent-mode-follows-chat) · has a conflict, skip it for now
191. [#2741](https://github.com/iii-hq/workers/pull/2741) feat(ade): a chat with something unsent in its composer says so in the list · stands on [#2739](https://github.com/iii-hq/workers/pull/2739) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/undo...sidebar/unsent-marks) · has a conflict, skip it for now
192. [#3108](https://github.com/iii-hq/workers/pull/3108) feat(ade): "Needs you" in the chat list for what only you can do · stands on [#2741](https://github.com/iii-hq/workers/pull/2741), [#2742](https://github.com/iii-hq/workers/pull/2742), [#2804](https://github.com/iii-hq/workers/pull/2804)
193. [#2861](https://github.com/iii-hq/workers/pull/2861) feat(ade): the chat rows can be arranged in Settings · stands on [#3108](https://github.com/iii-hq/workers/pull/3108) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/needs-you-action...sidebar/n18-row-editor)
194. [#2862](https://github.com/iii-hq/workers/pull/2862) feat(ade): a chat's row shows the pull requests and issues it is linked to · stands on [#2716](https://github.com/iii-hq/workers/pull/2716), [#2861](https://github.com/iii-hq/workers/pull/2861)
195. [#2864](https://github.com/iii-hq/workers/pull/2864) feat(ade): Archive in the chat list archives the chat, on every device · stands on [#2862](https://github.com/iii-hq/workers/pull/2862) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/n18-row-badges...sidebar/n18-archive)
196. [#3279](https://github.com/iii-hq/workers/pull/3279) feat(ade): a folded heading says what waits inside, and its name has the whole line · stands on [#2864](https://github.com/iii-hq/workers/pull/2864) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/n18-archive...sidebar/folded-with-room)
197. [#3573](https://github.com/iii-hq/workers/pull/3573) feat(ade): pinned chats are the same on every device · stands on [#3279](https://github.com/iii-hq/workers/pull/3279) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/folded-with-room...ade/pins-kept-by-the-engine)
198. [#2852](https://github.com/iii-hq/workers/pull/2852) feat(ade): chat rows show the project, the harness and more · stands on [#3108](https://github.com/iii-hq/workers/pull/3108) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/needs-you-action...sidebar/n18-rows)
199. [#2911](https://github.com/iii-hq/workers/pull/2911) feat(ade): chats can be snoozed, and those at work can have a section · stands on [#2852](https://github.com/iii-hq/workers/pull/2852), [#3573](https://github.com/iii-hq/workers/pull/3573)
200. [#3199](https://github.com/iii-hq/workers/pull/3199) feat(ade): archiving the open chat opens the next one · stands on [#3573](https://github.com/iii-hq/workers/pull/3573) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/pins-kept-by-the-engine...sidebar/archive-opens-next)
201. [#3202](https://github.com/iii-hq/workers/pull/3202) feat(ade): several chats of the list at once · stands on [#3199](https://github.com/iii-hq/workers/pull/3199) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/archive-opens-next...sidebar/select-several)
202. [#3212](https://github.com/iii-hq/workers/pull/3212) feat(ade): a new chat says what waits for you and where you left off · stands on [#3108](https://github.com/iii-hq/workers/pull/3108), [#3166](https://github.com/iii-hq/workers/pull/3166)
203. [#3203](https://github.com/iii-hq/workers/pull/3203) feat(ade): archive and pin the open chat by key · stands on [#3202](https://github.com/iii-hq/workers/pull/3202) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/select-several...sidebar/archive-and-pin-keys)
204. [#3444](https://github.com/iii-hq/workers/pull/3444) feat(ade): a finished chat can be settled, and settled chats fold away · stands on [#2911](https://github.com/iii-hq/workers/pull/2911) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/n19-snooze...sidebar/settled)
205. [#3311](https://github.com/iii-hq/workers/pull/3311) feat(ade): a new chat says which pull requests wait for you · stands on [#3212](https://github.com/iii-hq/workers/pull/3212) · [only its own change](https://github.com/JustYannicc/workers/compare/new-chat/what-waits...new-chat/pull-requests)
206. [#2984](https://github.com/iii-hq/workers/pull/2984) feat(ade): a chat at its usage limit says when it carries on · stands on [#3279](https://github.com/iii-hq/workers/pull/3279) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/folded-with-room...sidebar/n19-limit-waits)
207. [#3557](https://github.com/iii-hq/workers/pull/3557) feat(ade): a chat that will settle by itself says when · stands on [#3444](https://github.com/iii-hq/workers/pull/3444) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/settled...sidebar/settles-when)
208. [#3359](https://github.com/iii-hq/workers/pull/3359) feat(ade): what is read is the same on every device · stands on [#3203](https://github.com/iii-hq/workers/pull/3203) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/archive-and-pin-keys...ade/read-marks)
209. [#2914](https://github.com/iii-hq/workers/pull/2914) feat(ade): groups of chats, made by the person · stands on [#2911](https://github.com/iii-hq/workers/pull/2911) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/n19-snooze...sidebar/n19-groups)
210. [#3348](https://github.com/iii-hq/workers/pull/3348) feat(ade): drag a chat onto another project, and search where to move it · stands on [#2911](https://github.com/iii-hq/workers/pull/2911) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/n19-snooze...sidebar/move-chats-by-hand)
211. [#3312](https://github.com/iii-hq/workers/pull/3312) feat(ade): a new chat suggests what iii can do for you · stands on [#3311](https://github.com/iii-hq/workers/pull/3311) · [only its own change](https://github.com/JustYannicc/workers/compare/new-chat/pull-requests...new-chat/suggestions)
212. [#3382](https://github.com/iii-hq/workers/pull/3382) feat(ade): swipe a chat in the list to archive, snooze or pin it · stands on [#3279](https://github.com/iii-hq/workers/pull/3279) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/folded-with-room...phone/swipe-a-chat)
213. [#3043](https://github.com/iii-hq/workers/pull/3043) feat(ade): a page for pull requests and one for issues, over every connected service · has a conflict, skip it for now
214. [#3052](https://github.com/iii-hq/workers/pull/3052) feat(ade): filters, typed filters and saved views on the pull requests and issues pages · stands on [#3043](https://github.com/iii-hq/workers/pull/3043) · [only its own change](https://github.com/JustYannicc/workers/compare/items/list...items/find) · has a conflict, skip it for now
215. [#2693](https://github.com/iii-hq/workers/pull/2693) feat(ade): a panel opened from a chat belongs to that chat · has a conflict, skip it for now
216. [#3053](https://github.com/iii-hq/workers/pull/3053) feat(ade): a pull request or an issue opens beside the list · stands on [#3052](https://github.com/iii-hq/workers/pull/3052) · [only its own change](https://github.com/JustYannicc/workers/compare/items/find...items/read-one) · has a conflict, skip it for now
217. [#3055](https://github.com/iii-hq/workers/pull/3055) feat(ade): the code of a pull request, with what is said on its lines · stands on [#2820](https://github.com/iii-hq/workers/pull/2820), [#3053](https://github.com/iii-hq/workers/pull/3053)
218. [#3058](https://github.com/iii-hq/workers/pull/3058) feat(ade): comment, review, approve, merge and close on the pull request's own page · stands on [#2893](https://github.com/iii-hq/workers/pull/2893), [#3055](https://github.com/iii-hq/workers/pull/3055)
219. [#3061](https://github.com/iii-hq/workers/pull/3061) feat(ade): comments on the lines of a pull request, sent as one review · stands on [#3058](https://github.com/iii-hq/workers/pull/3058) · [only its own change](https://github.com/JustYannicc/workers/compare/items/act...items/comment-on-lines)
220. [#3068](https://github.com/iii-hq/workers/pull/3068) feat(ade): the issues page reads Jira · stands on [#3061](https://github.com/iii-hq/workers/pull/3061) · [only its own change](https://github.com/JustYannicc/workers/compare/items/comment-on-lines...items/jira-read)
221. [#3309](https://github.com/iii-hq/workers/pull/3309) feat(ade): how pull requests are merged is a setting: the method, and no agent credits · stands on [#3068](https://github.com/iii-hq/workers/pull/3068) · [only its own change](https://github.com/JustYannicc/workers/compare/items/jira-read...settings/agent-credits)
222. [#3238](https://github.com/iii-hq/workers/pull/3238) feat(ade): a setting whether the files of a pull request start folded · stands on [#3068](https://github.com/iii-hq/workers/pull/3068) · [only its own change](https://github.com/JustYannicc/workers/compare/items/jira-read...items/start-folded)
223. [#3393](https://github.com/iii-hq/workers/pull/3393) feat(ade): the boxes of a pull request and an issue can have a text written · stands on [#3309](https://github.com/iii-hq/workers/pull/3309) · [only its own change](https://github.com/JustYannicc/workers/compare/settings/agent-credits...items/writing)
224. [#3608](https://github.com/iii-hq/workers/pull/3608) feat(ade): a pull request's row shows its branch, and a search counts every word it shows · stands on [#3068](https://github.com/iii-hq/workers/pull/3068) · [only its own change](https://github.com/JustYannicc/workers/compare/items/jira-read...items/row-branch)
225. [#3582](https://github.com/iii-hq/workers/pull/3582) feat(ade): the code of a pull request comes back at the line you left · stands on [#3068](https://github.com/iii-hq/workers/pull/3068) · [only its own change](https://github.com/JustYannicc/workers/compare/items/jira-read...items/code-place)
226. [#3589](https://github.com/iii-hq/workers/pull/3589) feat(ade): a failed check's log opens beside the pull request, and one check runs again · stands on [#3068](https://github.com/iii-hq/workers/pull/3068) · [only its own change](https://github.com/JustYannicc/workers/compare/items/jira-read...items/check-log)
227. [#3240](https://github.com/iii-hq/workers/pull/3240) feat(ade): the order of comments on a pull request is remembered · stands on [#3068](https://github.com/iii-hq/workers/pull/3068) · [only its own change](https://github.com/JustYannicc/workers/compare/items/jira-read...items/keep-order)
228. [#3241](https://github.com/iii-hq/workers/pull/3241) feat(ade): what is attached to a pull request has a tab · stands on [#3068](https://github.com/iii-hq/workers/pull/3068) · [only its own change](https://github.com/JustYannicc/workers/compare/items/jira-read...items/artifacts)
229. [#3282](https://github.com/iii-hq/workers/pull/3282) feat(ade): the code of a pull request without its tests, and source first · stands on [#3238](https://github.com/iii-hq/workers/pull/3238) · [only its own change](https://github.com/JustYannicc/workers/compare/items/start-folded...items/hide-tests)
230. [#3239](https://github.com/iii-hq/workers/pull/3239) feat(ade): #123, @name and a commit are links on the pull requests pages · stands on [#3068](https://github.com/iii-hq/workers/pull/3068) · [only its own change](https://github.com/JustYannicc/workers/compare/items/jira-read...items/linked-words)
231. [#3190](https://github.com/iii-hq/workers/pull/3190) feat(ade): the pull requests pages have no clock for what their worker watches · stands on [#3068](https://github.com/iii-hq/workers/pull/3068) · [only its own change](https://github.com/JustYannicc/workers/compare/items/jira-read...items/no-clock)
232. [#3224](https://github.com/iii-hq/workers/pull/3224) feat(ade): a pull request or an issue opens beside the chat · stands on [#3068](https://github.com/iii-hq/workers/pull/3068) · [only its own change](https://github.com/JustYannicc/workers/compare/items/jira-read...items/beside)
233. [#3456](https://github.com/iii-hq/workers/pull/3456) test(writing): the item pages' texts are among the weekly cases · stands on [#3393](https://github.com/iii-hq/workers/pull/3393), [#3443](https://github.com/iii-hq/workers/pull/3443)
234. [#2728](https://github.com/iii-hq/workers/pull/2728) feat(harness, ade): Stop leaves your queued messages in the queue, paused · stands on [#2699](https://github.com/iii-hq/workers/pull/2699) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/hold-after-restart...queue/stop-keeps-queue) · has a conflict, skip it for now
235. [#2790](https://github.com/iii-hq/workers/pull/2790) feat(harness, provider-claude-code): every stop keeps what waits in the queue · stands on [#2728](https://github.com/iii-hq/workers/pull/2728) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/stop-keeps-queue...queue/every-stop-holds) · has a conflict, skip it for now
236. [#2696](https://github.com/iii-hq/workers/pull/2696) feat(ade): what an agent opens is shown beside its own chat · stands on [#2693](https://github.com/iii-hq/workers/pull/2693) · [only its own change](https://github.com/JustYannicc/workers/compare/panels/belong-to-their-chat...panels/agent-opens-for-its-chat) · has a conflict, skip it for now
237. [#2846](https://github.com/iii-hq/workers/pull/2846) feat(ade): the changes open beside a chat when its turn finishes, if asked to · stands on [#2696](https://github.com/iii-hq/workers/pull/2696), [#2820](https://github.com/iii-hq/workers/pull/2820)
238. [#2781](https://github.com/iii-hq/workers/pull/2781) feat(ade): contrast, chat width and panel animation, chosen per device · has a conflict, skip it for now
239. [#3151](https://github.com/iii-hq/workers/pull/3151) feat(ade): code in a reply says which file it is from · stands on [#2781](https://github.com/iii-hq/workers/pull/2781) · [only its own change](https://github.com/JustYannicc/workers/compare/appearance/size-and-contrast...md/code-names)
240. [#3173](https://github.com/iii-hq/workers/pull/3173) feat(ade): a Markdown block can be shown as the finished text · stands on [#3151](https://github.com/iii-hq/workers/pull/3151) · [only its own change](https://github.com/JustYannicc/workers/compare/md/code-names...md/markdown-eye)
241. [#2900](https://github.com/iii-hq/workers/pull/2900) feat(ade): give the chat T3 Code's measures · stands on [#3151](https://github.com/iii-hq/workers/pull/3151) · [only its own change](https://github.com/JustYannicc/workers/compare/md/code-names...chat/look)
242. [#3305](https://github.com/iii-hq/workers/pull/3305) feat(ade): formulas in replies, for a device that turns them on · stands on [#2637](https://github.com/iii-hq/workers/pull/2637), [#2781](https://github.com/iii-hq/workers/pull/2781)
243. [#3233](https://github.com/iii-hq/workers/pull/3233) feat(ade): a folded message opens for the hit in it · stands on [#3040](https://github.com/iii-hq/workers/pull/3040), [#3151](https://github.com/iii-hq/workers/pull/3151)
244. [#2996](https://github.com/iii-hq/workers/pull/2996) feat(harness,provider-claude-code): /clear starts a fresh session · stands on [#2790](https://github.com/iii-hq/workers/pull/2790) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/every-stop-holds...queue/stands-alone) · has a conflict, skip it for now
245. [#3007](https://github.com/iii-hq/workers/pull/3007) feat(acp-client): Kiro, fx and Antigravity do in a chat what the chat shows · stands on [#2691](https://github.com/iii-hq/workers/pull/2691), [#2732](https://github.com/iii-hq/workers/pull/2732) · has a conflict, skip it for now
246. [#2792](https://github.com/iii-hq/workers/pull/2792) feat(harness, acp-client): a stopped or failed chat can go on, in every harness · stands on [#2790](https://github.com/iii-hq/workers/pull/2790) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/every-stop-holds...resume/any-harness) · has a conflict, skip it for now
247. [#2640](https://github.com/iii-hq/workers/pull/2640) feat(ade): the console picks harness, model and options in T3 Code's picker · stands on [#2635](https://github.com/iii-hq/workers/pull/2635) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/picker-steady...ade/picker-stars) · has a conflict, skip it for now
248. [#2840](https://github.com/iii-hq/workers/pull/2840) feat(ade, harness): the send button goes on where a chat stopped · stands on [#2792](https://github.com/iii-hq/workers/pull/2792) · [only its own change](https://github.com/JustYannicc/workers/compare/resume/any-harness...resume/button) · has a conflict, skip it for now
249. [#2729](https://github.com/iii-hq/workers/pull/2729) feat(harness, session-manager): a message remembers which chat sent it · has a conflict, skip it for now
250. [#3087](https://github.com/iii-hq/workers/pull/3087) feat(acp-client): a permission card says what the agent wants to do · stands on [#3007](https://github.com/iii-hq/workers/pull/3007) · [only its own change](https://github.com/JustYannicc/workers/compare/agents/single-agents...agents/card-says-what) · has a conflict, skip it for now
251. [#2753](https://github.com/iii-hq/workers/pull/2753) feat(harness): a question can leave the agent working · stands on [#2746](https://github.com/iii-hq/workers/pull/2746) · [only its own change](https://github.com/JustYannicc/workers/compare/questions/option-previews...questions/keep-working) · has a conflict, skip it for now
252. [#2989](https://github.com/iii-hq/workers/pull/2989) feat(acp-client): the built-in Codex can run without its adapter · stands on [#2691](https://github.com/iii-hq/workers/pull/2691), [#2876](https://github.com/iii-hq/workers/pull/2876), [#2879](https://github.com/iii-hq/workers/pull/2879) · has a conflict, skip it for now
253. [#3118](https://github.com/iii-hq/workers/pull/3118) feat(ade): the rich text composer's / menu lists everything, best match first · stands on [#2880](https://github.com/iii-hq/workers/pull/2880), [#3330](https://github.com/iii-hq/workers/pull/3330) · has a conflict, skip it for now
254. [#3030](https://github.com/iii-hq/workers/pull/3030) feat(harness): the queue waits along at a usage limit, and goes on after the answer · stands on [#2840](https://github.com/iii-hq/workers/pull/2840), [#2983](https://github.com/iii-hq/workers/pull/2983), [#2996](https://github.com/iii-hq/workers/pull/2996) · has a conflict, skip it for now
255. [#2754](https://github.com/iii-hq/workers/pull/2754) feat(harness, provider-claude-code): an answer can carry files · stands on [#2753](https://github.com/iii-hq/workers/pull/2753) · [only its own change](https://github.com/JustYannicc/workers/compare/questions/keep-working...questions/answer-files) · has a conflict, skip it for now
256. [#2835](https://github.com/iii-hq/workers/pull/2835) feat(ade, harness): a question from the agent takes the composer's place · stands on [#2754](https://github.com/iii-hq/workers/pull/2754), [#2845](https://github.com/iii-hq/workers/pull/2845)
257. [#3207](https://github.com/iii-hq/workers/pull/3207) feat(harness, ade): choose whether a message joins the running turn, and send a waiting one now · stands on [#3030](https://github.com/iii-hq/workers/pull/3030) · [only its own change](https://github.com/JustYannicc/workers/compare/limits/queue-on-resume...queue/when-it-goes) · has a conflict, skip it for now
258. [#2902](https://github.com/iii-hq/workers/pull/2902) feat(session-manager, harness): conversations can be snoozed, and grouped · has a conflict, skip it for now
259. [#3411](https://github.com/iii-hq/workers/pull/3411) feat(harness, ade): edit a waiting message beside a draft, and lose neither · stands on [#3207](https://github.com/iii-hq/workers/pull/3207) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/when-it-goes...queue/edit-beside-a-draft) · has a conflict, skip it for now
260. [#3095](https://github.com/iii-hq/workers/pull/3095) feat(acp-client): OpenCode asks in a chat on Manual or Auto · stands on [#3087](https://github.com/iii-hq/workers/pull/3087) · [only its own change](https://github.com/JustYannicc/workers/compare/agents/card-says-what...agents/mode-at-start) · has a conflict, skip it for now
261. [#3032](https://github.com/iii-hq/workers/pull/3032) feat(ade): a chat at its usage limit says when it carries on, with what you can do · has a conflict, skip it for now
262. [#2881](https://github.com/iii-hq/workers/pull/2881) feat(ide): a chat's terminals come back with it · stands on [#2696](https://github.com/iii-hq/workers/pull/2696) · [only its own change](https://github.com/JustYannicc/workers/compare/panels/agent-opens-for-its-chat...next/terminals-pr-2696) · has a conflict, skip it for now
263. [#2730](https://github.com/iii-hq/workers/pull/2730) feat(harness): a run remembers which chat stopped it · stands on [#2729](https://github.com/iii-hq/workers/pull/2729) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/message-sender...harness/run-stopped-by) · has a conflict, skip it for now
264. [#3181](https://github.com/iii-hq/workers/pull/3181) feat(ade): the rich text composer's menus show the chosen row in full · stands on [#3118](https://github.com/iii-hq/workers/pull/3118) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/menu-commands...composer/menu-descriptions) · has a conflict, skip it for now
265. [#3101](https://github.com/iii-hq/workers/pull/3101) feat(acp-client): pi asks before its tools run · stands on [#3095](https://github.com/iii-hq/workers/pull/3095) · [only its own change](https://github.com/JustYannicc/workers/compare/agents/mode-at-start...agents/pi-asks) · has a conflict, skip it for now
266. [#3416](https://github.com/iii-hq/workers/pull/3416) feat(ade): waiting messages stand at the end of the chat, in full · stands on [#3411](https://github.com/iii-hq/workers/pull/3411) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/edit-beside-a-draft...queue/at-the-end) · has a conflict, skip it for now
267. [#2875](https://github.com/iii-hq/workers/pull/2875) feat(browser): a tab knows the chat it was opened from, and the page shows that chat's tabs · stands on [#2696](https://github.com/iii-hq/workers/pull/2696) · [only its own change](https://github.com/JustYannicc/workers/compare/panels/agent-opens-for-its-chat...next/tabs-know-their-chat) · has a conflict, skip it for now
268. [#2868](https://github.com/iii-hq/workers/pull/2868) feat(voice): dictation goes in where the caret is · has a conflict, skip it for now
269. [#2872](https://github.com/iii-hq/workers/pull/2872) feat(ade): the rich composer keeps the caret's place for dictation · stands on [#2868](https://github.com/iii-hq/workers/pull/2868), [#3330](https://github.com/iii-hq/workers/pull/3330)
270. [#3127](https://github.com/iii-hq/workers/pull/3127) feat(ade): dictated words light up a skill · stands on [#2872](https://github.com/iii-hq/workers/pull/2872), [#3117](https://github.com/iii-hq/workers/pull/3117)
271. [#3283](https://github.com/iii-hq/workers/pull/3283) feat(ade): a sentence that means a skill gets an offer · stands on [#3127](https://github.com/iii-hq/workers/pull/3127) · [only its own change](https://github.com/JustYannicc/workers/compare/skills/phrases-you-say...skills/phrases-by-meaning)
272. [#3176](https://github.com/iii-hq/workers/pull/3176) feat(ade,ide): a terminal button for every chat · stands on [#2881](https://github.com/iii-hq/workers/pull/2881), [#3125](https://github.com/iii-hq/workers/pull/3125) · has a conflict, skip it for now
273. [#3025](https://github.com/iii-hq/workers/pull/3025) feat(ade): Cmd+Enter starts a new chat in the background · stands on [#3015](https://github.com/iii-hq/workers/pull/3015), [#3022](https://github.com/iii-hq/workers/pull/3022), [#3330](https://github.com/iii-hq/workers/pull/3330) · has a conflict, skip it for now
274. [#2731](https://github.com/iii-hq/workers/pull/2731) feat(harness): the agent is told that another chat wrote to it · stands on [#2730](https://github.com/iii-hq/workers/pull/2730) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/run-stopped-by...harness/sender-note) · has a conflict, skip it for now
275. [#3380](https://github.com/iii-hq/workers/pull/3380) test(acp-client): the real OpenCode and pi are run each week, with a made-up model · stands on [#3101](https://github.com/iii-hq/workers/pull/3101) · [only its own change](https://github.com/JustYannicc/workers/compare/agents/pi-asks...agents/real-agents) · has a conflict, skip it for now
276. [#3272](https://github.com/iii-hq/workers/pull/3272) feat(ade,ide): find text in the terminal · stands on [#3176](https://github.com/iii-hq/workers/pull/3176) · [only its own change](https://github.com/JustYannicc/workers/compare/terminal/chat-button...terminal/find) · has a conflict, skip it for now
277. [#3183](https://github.com/iii-hq/workers/pull/3183) feat(ade): $ lists the skills in the rich text composer, and : puts in a skill's text · stands on [#3181](https://github.com/iii-hq/workers/pull/3181) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/menu-descriptions...composer/skill-signs) · has a conflict, skip it for now
278. [#3459](https://github.com/iii-hq/workers/pull/3459) feat(harness, provider-claude-code, ade): a message says whether the agent has read it · stands on [#3416](https://github.com/iii-hq/workers/pull/3416) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/at-the-end...queue/steer-marks) · has a conflict, skip it for now
279. [#2789](https://github.com/iii-hq/workers/pull/2789) feat(ade): themes, one for light and one for dark · stands on [#2781](https://github.com/iii-hq/workers/pull/2781) · [only its own change](https://github.com/JustYannicc/workers/compare/appearance/size-and-contrast...appearance/built-in-themes) · has a conflict, skip it for now
280. [#2958](https://github.com/iii-hq/workers/pull/2958) feat(ade): Settings › Engines, a page for every engine this browser knows · has a conflict, skip it for now
281. [#3307](https://github.com/iii-hq/workers/pull/3307) feat(ade): switch skills and MCP servers off in the settings · stands on [#2877](https://github.com/iii-hq/workers/pull/2877), [#3122](https://github.com/iii-hq/workers/pull/3122), [#3293](https://github.com/iii-hq/workers/pull/3293) · has a conflict, skip it for now
282. [#2684](https://github.com/iii-hq/workers/pull/2684) feat(harness,ade,harness-tui): a small model names every chat, once · stands on [#2654](https://github.com/iii-hq/workers/pull/2654), [#2949](https://github.com/iii-hq/workers/pull/2949) · has a conflict, skip it for now
283. [#3062](https://github.com/iii-hq/workers/pull/3062) feat(harness): a private card for a secret · stands on [#2754](https://github.com/iii-hq/workers/pull/2754), [#3016](https://github.com/iii-hq/workers/pull/3016) · has a conflict, skip it for now
284. [#3505](https://github.com/iii-hq/workers/pull/3505) fix(harness): a message the agent may already have does not go out twice · stands on [#3459](https://github.com/iii-hq/workers/pull/3459) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/steer-marks...queue/a-taken-message-is-kept) · has a conflict, skip it for now
285. [#3397](https://github.com/iii-hq/workers/pull/3397) feat(ade,ide): a file path in the terminal opens in the editor · stands on [#3272](https://github.com/iii-hq/workers/pull/3272) · [only its own change](https://github.com/JustYannicc/workers/compare/terminal/find...terminal/open-files) · has a conflict, skip it for now
286. [#3184](https://github.com/iii-hq/workers/pull/3184) feat(ade): # finds the repository's pull requests in the rich text composer · stands on [#3183](https://github.com/iii-hq/workers/pull/3183) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/skill-signs...composer/hash-pull-requests) · has a conflict, skip it for now
287. [#2992](https://github.com/iii-hq/workers/pull/2992) feat(harness,session-manager,ade): a chat's title can be written again · stands on [#2683](https://github.com/iii-hq/workers/pull/2683), [#2684](https://github.com/iii-hq/workers/pull/2684) · has a conflict, skip it for now
288. [#3516](https://github.com/iii-hq/workers/pull/3516) feat(ade): the keys a terminal needs, beside a phone's keyboard · stands on [#3397](https://github.com/iii-hq/workers/pull/3397) · [only its own change](https://github.com/JustYannicc/workers/compare/terminal/open-files...terminal/phone-keys) · has a conflict, skip it for now
289. [#3077](https://github.com/iii-hq/workers/pull/3077) feat(harness, session-manager): a failed session says why as a code, so a list can tell a used-up limit · has a conflict, skip it for now
290. [#3244](https://github.com/iii-hq/workers/pull/3244) feat(acp-client): Codex's questions are cards without its adapter · stands on [#2989](https://github.com/iii-hq/workers/pull/2989) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/codex-without-adapter...acp-client/codex-questions) · has a conflict, skip it for now
291. [#2974](https://github.com/iii-hq/workers/pull/2974) feat(ade): add an engine without leaving the one you are on · stands on [#2958](https://github.com/iii-hq/workers/pull/2958) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/engines-page...ade/add-engine-dialog) · has a conflict, skip it for now
292. [#3381](https://github.com/iii-hq/workers/pull/3381) feat(ade): a project switches skills and MCP servers on or off for itself · stands on [#3307](https://github.com/iii-hq/workers/pull/3307) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/switches-page...projects/switches-in-a-project) · has a conflict, skip it for now
293. [#3078](https://github.com/iii-hq/workers/pull/3078) feat(acp-client): Antigravity's used-up limit says when it resets, and a turn left open ends · stands on [#3007](https://github.com/iii-hq/workers/pull/3007) · [only its own change](https://github.com/JustYannicc/workers/compare/agents/single-agents...agents/antigravity-ends) · has a conflict, skip it for now
294. [#3538](https://github.com/iii-hq/workers/pull/3538) feat(harness, ade): /compact waits its turn in the queue · stands on [#3505](https://github.com/iii-hq/workers/pull/3505) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/a-taken-message-is-kept...queue/compact-waits) · has a conflict, skip it for now
295. [#3144](https://github.com/iii-hq/workers/pull/3144) feat(ade, harness): a pasted API key stays out of the message · stands on [#3062](https://github.com/iii-hq/workers/pull/3062) · [only its own change](https://github.com/JustYannicc/workers/compare/next/secret-card...next/pasted-key) · has a conflict, skip it for now
296. [#3426](https://github.com/iii-hq/workers/pull/3426) feat(session-manager): a conversation can be settled, done and still there · stands on [#2902](https://github.com/iii-hq/workers/pull/2902) · [only its own change](https://github.com/JustYannicc/workers/compare/session-manager/snooze-and-groups-2...session-manager/settle) · has a conflict, skip it for now
297. [#2791](https://github.com/iii-hq/workers/pull/2791) feat(ade): your own themes, from a file or made in the settings · stands on [#2789](https://github.com/iii-hq/workers/pull/2789) · [only its own change](https://github.com/JustYannicc/workers/compare/appearance/built-in-themes...appearance/themes) · has a conflict, skip it for now
298. [#2946](https://github.com/iii-hq/workers/pull/2946) feat(harness): the harness decides once what the person is told, and where · stands on [#2902](https://github.com/iii-hq/workers/pull/2902) · [only its own change](https://github.com/JustYannicc/workers/compare/session-manager/snooze-and-groups-2...harness/notices-2) · has a conflict, skip it for now
299. [#3367](https://github.com/iii-hq/workers/pull/3367) feat(ade): the rich text composer's @ menu finds names with spaces · stands on [#3184](https://github.com/iii-hq/workers/pull/3184), [#3236](https://github.com/iii-hq/workers/pull/3236) · has a conflict, skip it for now
300. [#3452](https://github.com/iii-hq/workers/pull/3452) feat(acp-client): the program that runs Cursor's library as an agent, on Full only · stands on [#3274](https://github.com/iii-hq/workers/pull/3274), [#3380](https://github.com/iii-hq/workers/pull/3380) · has a conflict, skip it for now
301. [#3057](https://github.com/iii-hq/workers/pull/3057) feat(ade): the end of a chat says what it waits for · stands on [#3032](https://github.com/iii-hq/workers/pull/3032) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/limit-in-the-chat...waiting/row-on-limit) · has a conflict, skip it for now
302. [#3387](https://github.com/iii-hq/workers/pull/3387) feat(harness, ade): the page names the agents that don't go by the switches · stands on [#3381](https://github.com/iii-hq/workers/pull/3381) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/switches-in-a-project...projects/who-goes-by-the-switches) · has a conflict, skip it for now
303. [#3385](https://github.com/iii-hq/workers/pull/3385) fix(ade): a folder dropped on a chat says that it can't be attached · has a conflict, skip it for now
304. [#3417](https://github.com/iii-hq/workers/pull/3417) fix(ade): the rich composer says that a folder can't be attached, too · stands on [#3330](https://github.com/iii-hq/workers/pull/3330), [#3385](https://github.com/iii-hq/workers/pull/3385)
305. [#3415](https://github.com/iii-hq/workers/pull/3415) feat(ade): an agent's open asks the page whose it is · stands on [#2875](https://github.com/iii-hq/workers/pull/2875) · [only its own change](https://github.com/JustYannicc/workers/compare/next/tabs-know-their-chat...panels/page-says-whose-it-is) · has a conflict, skip it for now
306. [#3338](https://github.com/iii-hq/workers/pull/3338) feat(ade): add a secret to a message on purpose · stands on [#3144](https://github.com/iii-hq/workers/pull/3144) · [only its own change](https://github.com/JustYannicc/workers/compare/next/pasted-key...next/add-secret) · has a conflict, skip it for now
307. [#2808](https://github.com/iii-hq/workers/pull/2808) feat(ade): a link to a pull request or an issue has its symbol in the chat · stands on [#2716](https://github.com/iii-hq/workers/pull/2716) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/linked-items-panel...ade/linked-items-text) · has a conflict, skip it for now
308. [#2929](https://github.com/iii-hq/workers/pull/2929) feat(harness): messages and chats name the worker or the agent behind them · stands on [#2729](https://github.com/iii-hq/workers/pull/2729) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/message-sender...harness/worker-sends-named) · has a conflict, skip it for now
309. [#3034](https://github.com/iii-hq/workers/pull/3034) feat(harness): what the person might write next in an open chat · stands on [#2992](https://github.com/iii-hq/workers/pull/2992) · [only its own change](https://github.com/JustYannicc/workers/compare/writing/regenerate-title...harness/next-prompt) · has a conflict, skip it for now
310. [#3245](https://github.com/iii-hq/workers/pull/3245) feat(acp-client): Codex's sub-agents are chats of their own without its adapter · stands on [#3244](https://github.com/iii-hq/workers/pull/3244) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/codex-questions...acp-client/codex-sub-agents) · has a conflict, skip it for now
311. [#3372](https://github.com/iii-hq/workers/pull/3372) feat(ade): Traces comes back the way it was left, per chat · stands on [#2693](https://github.com/iii-hq/workers/pull/2693) · [only its own change](https://github.com/JustYannicc/workers/compare/panels/belong-to-their-chat...panels/traces-as-you-left-it) · has a conflict, skip it for now
312. [#3195](https://github.com/iii-hq/workers/pull/3195) feat(acp-client): Codex loads a picked skill itself · stands on [#2989](https://github.com/iii-hq/workers/pull/2989) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/codex-without-adapter...acp-client/codex-loads-the-skill) · has a conflict, skip it for now
313. [#3163](https://github.com/iii-hq/workers/pull/3163) feat(session-manager): a session says since when it has its status · stands on [#3077](https://github.com/iii-hq/workers/pull/3077) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/limited-status-2...session-manager/status-since) · has a conflict, skip it for now
314. [#2987](https://github.com/iii-hq/workers/pull/2987) feat(ade): start a new chat on another engine · stands on [#2974](https://github.com/iii-hq/workers/pull/2974) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/add-engine-dialog...ade/run-on) · has a conflict, skip it for now
315. [#3546](https://github.com/iii-hq/workers/pull/3546) fix(ade): a reload no longer loses what you were sending or changing · stands on [#3538](https://github.com/iii-hq/workers/pull/3538) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/compact-waits...queue/kept-over-a-reload) · has a conflict, skip it for now
316. [#2961](https://github.com/iii-hq/workers/pull/2961) feat(ade): ask an agent for a theme · stands on [#2791](https://github.com/iii-hq/workers/pull/2791) · [only its own change](https://github.com/JustYannicc/workers/compare/appearance/themes...appearance/themes-from-agents) · has a conflict, skip it for now
317. [#3325](https://github.com/iii-hq/workers/pull/3325) feat(ade): ask an agent to arrange the chat rows, and undo it · stands on [#2862](https://github.com/iii-hq/workers/pull/2862), [#2961](https://github.com/iii-hq/workers/pull/2961)
318. [#3167](https://github.com/iii-hq/workers/pull/3167) feat(ade): copy a link to a chat or to one message · stands on [#2856](https://github.com/iii-hq/workers/pull/2856), [#3329](https://github.com/iii-hq/workers/pull/3329) · has a conflict, skip it for now
319. [#3337](https://github.com/iii-hq/workers/pull/3337) feat(system): the machine's processor, memory and disk in a chat's side panel · stands on [#3003](https://github.com/iii-hq/workers/pull/3003) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/panel-choose-rows...ade/panel-machine-load) · has a conflict, skip it for now
320. [#3038](https://github.com/iii-hq/workers/pull/3038) feat(ade): the side panel can show what is left of the limits and the context · stands on [#3337](https://github.com/iii-hq/workers/pull/3337) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/panel-machine-load...ade/panel-limits-and-context)
321. [#3339](https://github.com/iii-hq/workers/pull/3339) feat(harness,session-manager,ade): an agent knows which device a message was written on · stands on [#2731](https://github.com/iii-hq/workers/pull/2731) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/sender-note...harness/sent-from) · has a conflict, skip it for now
322. [#3085](https://github.com/iii-hq/workers/pull/3085) feat(acp-client): fx is found when it is installed, with its models · stands on [#3007](https://github.com/iii-hq/workers/pull/3007), [#3079](https://github.com/iii-hq/workers/pull/3079) · has a conflict, skip it for now
323. [#2847](https://github.com/iii-hq/workers/pull/2847) feat(ade): type or paste from anywhere, and it lands in the chat · stands on [#2845](https://github.com/iii-hq/workers/pull/2845) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/send-lock-on-rich...composer/type-or-paste-from-anywhere) · has a conflict, skip it for now
324. [#2848](https://github.com/iii-hq/workers/pull/2848) feat(ade): ↑ in an empty composer brings back what you sent · stands on [#2845](https://github.com/iii-hq/workers/pull/2845) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/send-lock-on-rich...composer/recall-sent-messages) · has a conflict, skip it for now
325. [#3033](https://github.com/iii-hq/workers/pull/3033) feat(harness): /goal keeps the agent going until it is met · stands on [#2996](https://github.com/iii-hq/workers/pull/2996), [#3016](https://github.com/iii-hq/workers/pull/3016) · has a conflict, skip it for now
326. [#3066](https://github.com/iii-hq/workers/pull/3066) feat(ade): /clear starts a fresh session in the same chat · stands on [#2880](https://github.com/iii-hq/workers/pull/2880), [#2996](https://github.com/iii-hq/workers/pull/2996) · has a conflict, skip it for now
327. [#3027](https://github.com/iii-hq/workers/pull/3027) feat(ade): install agents of the ACP registry from Settings · stands on [#2640](https://github.com/iii-hq/workers/pull/2640) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/picker-stars...agents/install-in-the-console) · has a conflict, skip it for now
328. [#3461](https://github.com/iii-hq/workers/pull/3461) feat(acp-client): models, limits and pictures for the agent on Cursor's library · stands on [#3078](https://github.com/iii-hq/workers/pull/3078), [#3452](https://github.com/iii-hq/workers/pull/3452) · has a conflict, skip it for now
329. [#3366](https://github.com/iii-hq/workers/pull/3366) feat(ade): phrases light up in /goal and the agent's own commands · stands on [#3118](https://github.com/iii-hq/workers/pull/3118), [#3283](https://github.com/iii-hq/workers/pull/3283) · has a conflict, skip it for now
330. [#3405](https://github.com/iii-hq/workers/pull/3405) feat(ade): a skill that is off leaves the / menu, and its full name brings it once · stands on [#3366](https://github.com/iii-hq/workers/pull/3366), [#3387](https://github.com/iii-hq/workers/pull/3387)
331. [#3029](https://github.com/iii-hq/workers/pull/3029) feat(ade): one question to several models · stands on [#2640](https://github.com/iii-hq/workers/pull/2640), [#3025](https://github.com/iii-hq/workers/pull/3025) · has a conflict, skip it for now
332. [#3499](https://github.com/iii-hq/workers/pull/3499) feat(ade): a schedule's chat says that it waits for its provider · stands on [#3032](https://github.com/iii-hq/workers/pull/3032) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/limit-in-the-chat...ade/waits-for-its-provider) · has a conflict, skip it for now
333. [#2953](https://github.com/iii-hq/workers/pull/2953) fix(harness): what another chat sent is not listed as the person's · stands on [#2731](https://github.com/iii-hq/workers/pull/2731) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/sender-note...harness/context-items-sender) · has a conflict, skip it for now
334. [#3460](https://github.com/iii-hq/workers/pull/3460) feat(ade): Settings say what your hooks do in each harness · stands on [#3213](https://github.com/iii-hq/workers/pull/3213) · [only its own change](https://github.com/JustYannicc/workers/compare/hooks/other-harnesses...hooks/settings-line) · has a conflict, skip it for now
335. [#3527](https://github.com/iii-hq/workers/pull/3527) feat(ade): with two chats side by side, a panel says whose it is · stands on [#2875](https://github.com/iii-hq/workers/pull/2875) · [only its own change](https://github.com/JustYannicc/workers/compare/next/tabs-know-their-chat...panels/whose-panel) · has a conflict, skip it for now
336. [#3501](https://github.com/iii-hq/workers/pull/3501) fix(acp-client): Codex without its adapter answers a message once it was read · stands on [#2989](https://github.com/iii-hq/workers/pull/2989) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/codex-without-adapter...acp-client/codex-answers-when-read) · has a conflict, skip it for now
337. [#3571](https://github.com/iii-hq/workers/pull/3571) feat(ade): a model's name in the picker has the row to itself · stands on [#2640](https://github.com/iii-hq/workers/pull/2640) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/picker-stars...ade/picker-names-stay-readable) · has a conflict, skip it for now
338. [#3510](https://github.com/iii-hq/workers/pull/3510) feat(iii-directory,harness): the skills index leaves out what it is told to · stands on [#3307](https://github.com/iii-hq/workers/pull/3307) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/switches-page...directory/index-without) · has a conflict, skip it for now
339. [#2986](https://github.com/iii-hq/workers/pull/2986) feat(acp-client): the harness hears who ended a turn it did not stop · stands on [#2691](https://github.com/iii-hq/workers/pull/2691) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/agent-mode-follows-chat...acp-client/who-ended-the-turn) · has a conflict, skip it for now
340. [#2706](https://github.com/iii-hq/workers/pull/2706) feat(ade): a rich text composer behind a switch · stands on [#3330](https://github.com/iii-hq/workers/pull/3330) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/drop-a-chat-rich...composer/rich-composer-next) · has a conflict, skip it for now
341. [#3604](https://github.com/iii-hq/workers/pull/3604) feat(ade): "Steer" above a message that joined the running turn · stands on [#3546](https://github.com/iii-hq/workers/pull/3546) · [only its own change](https://github.com/JustYannicc/workers/compare/queue/kept-over-a-reload...queue/steer-above) · has a conflict, skip it for now
342. [#3064](https://github.com/iii-hq/workers/pull/3064) test(writing): the weekly run tries the suggested next prompt too · stands on [#3034](https://github.com/iii-hq/workers/pull/3034) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/next-prompt...writing/next-prompt-weekly) · has a conflict, skip it for now
343. [#3635](https://github.com/iii-hq/workers/pull/3635) perf(ade): the message box's menus open fast with hundreds of skills · stands on [#3367](https://github.com/iii-hq/workers/pull/3367) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/at-menu-spaces...composer/long-menus) · has a conflict, skip it for now
344. [#2919](https://github.com/iii-hq/workers/pull/2919) feat(ade): menus the page can shine through, solid by default · stands on [#2781](https://github.com/iii-hq/workers/pull/2781) · [only its own change](https://github.com/JustYannicc/workers/compare/appearance/size-and-contrast...appearance/see-through-menus) · has a conflict, skip it for now
345. [#3615](https://github.com/iii-hq/workers/pull/3615) feat(acp-client): Codex lists its old sessions without the adapter · stands on [#2989](https://github.com/iii-hq/workers/pull/2989) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/codex-without-adapter...acp-client/codex-looks-direct) · has a conflict, skip it for now
346. [#3308](https://github.com/iii-hq/workers/pull/3308) feat(acp-client): what is off for a project is off in Codex · stands on [#3195](https://github.com/iii-hq/workers/pull/3195) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/codex-loads-the-skill...acp-client/codex-switches) · has a conflict, skip it for now
347. [#3090](https://github.com/iii-hq/workers/pull/3090) feat(acp-client): Kiro's sub-agents have their own cards, and /compact compacts · stands on [#3087](https://github.com/iii-hq/workers/pull/3087) · [only its own change](https://github.com/JustYannicc/workers/compare/agents/card-says-what...agents/kiro-sub-agents) · has a conflict, skip it for now
348. [#3246](https://github.com/iii-hq/workers/pull/3246) feat(acp-client): Codex's slash commands without its adapter · stands on [#3245](https://github.com/iii-hq/workers/pull/3245) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/codex-sub-agents...acp-client/codex-commands) · has a conflict, skip it for now
349. [#3449](https://github.com/iii-hq/workers/pull/3449) feat(ade): a link to a pull request of the chat shows its checks · stands on [#2808](https://github.com/iii-hq/workers/pull/2808) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/linked-items-text...ade/checks-in-a-link) · has a conflict, skip it for now
350. [#3249](https://github.com/iii-hq/workers/pull/3249) feat(ade,cron): an agent's reminders stand beside the chat's schedules · stands on [#3189](https://github.com/iii-hq/workers/pull/3189) · [only its own change](https://github.com/JustYannicc/workers/compare/cron/schedules-beside-chat...ade/reminders-beside-schedules) · has a conflict, skip it for now
351. [#3243](https://github.com/iii-hq/workers/pull/3243) feat(harness): an agent hears that its sub-agent was stopped, and gets a late report · stands on [#2730](https://github.com/iii-hq/workers/pull/2730) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/run-stopped-by...harness/late-and-stopped-reports) · has a conflict, skip it for now
352. [#3304](https://github.com/iii-hq/workers/pull/3304) feat(ade): a picture of your own behind the messages · stands on [#2789](https://github.com/iii-hq/workers/pull/2789) · [only its own change](https://github.com/JustYannicc/workers/compare/appearance/built-in-themes...appearance/background-picture) · has a conflict, skip it for now
353. [#3534](https://github.com/iii-hq/workers/pull/3534) feat(ade): the sign-in window draws on the shared terminal · stands on [#3516](https://github.com/iii-hq/workers/pull/3516) · [only its own change](https://github.com/JustYannicc/workers/compare/terminal/phone-keys...sign-in/shared-terminal) · has a conflict, skip it for now
354. [#3294](https://github.com/iii-hq/workers/pull/3294) feat(ade): your own CSS, for the text of the chat on this device · stands on [#2781](https://github.com/iii-hq/workers/pull/2781) · [only its own change](https://github.com/JustYannicc/workers/compare/appearance/size-and-contrast...appearance/own-css) · has a conflict, skip it for now
355. [#3568](https://github.com/iii-hq/workers/pull/3568) feat(session-manager): pinned conversations, in the same order for every client · stands on [#3426](https://github.com/iii-hq/workers/pull/3426) · [only its own change](https://github.com/JustYannicc/workers/compare/session-manager/settle...session-manager/pinned-conversations) · has a conflict, skip it for now
356. [#3496](https://github.com/iii-hq/workers/pull/3496) feat(harness): an agent can say that its own conversation is done, also once something happens · stands on [#3426](https://github.com/iii-hq/workers/pull/3426) · [only its own change](https://github.com/JustYannicc/workers/compare/session-manager/settle...harness/settle-own) · has a conflict, skip it for now
357. [#3474](https://github.com/iii-hq/workers/pull/3474) feat(ade): what agents and programs send reaches the person in the console · stands on [#2948](https://github.com/iii-hq/workers/pull/2948) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/chat-notices-2...notifications/console) · has a conflict, skip it for now
358. [#2963](https://github.com/iii-hq/workers/pull/2963) feat(ade): a map of your engines in Settings · stands on [#2958](https://github.com/iii-hq/workers/pull/2958) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/engines-page...ade/engines-map) · has a conflict, skip it for now
359. [#2995](https://github.com/iii-hq/workers/pull/2995) feat(writing): one page in ADE's settings for how iii writes short texts · stands on [#2992](https://github.com/iii-hq/workers/pull/2992) · [only its own change](https://github.com/JustYannicc/workers/compare/writing/regenerate-title...writing/page-in-settings) · has a conflict, skip it for now
360. [#2930](https://github.com/iii-hq/workers/pull/2930) feat(harness): the pre-call hook says which chat started this one · stands on [#2929](https://github.com/iii-hq/workers/pull/2929) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/worker-sends-named...harness/started-in) · has a conflict, skip it for now
361. [#2940](https://github.com/iii-hq/workers/pull/2940) fix(acp-client): a question waits for the person, and an "always" is never chosen for them · stands on [#2691](https://github.com/iii-hq/workers/pull/2691) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/agent-mode-follows-chat...agents/questions-reach-the-person) · has a conflict, skip it for now
362. [#2947](https://github.com/iii-hq/workers/pull/2947) feat(harness): what the person is told can go to a phone · stands on [#2946](https://github.com/iii-hq/workers/pull/2946) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/notices-2...harness/notices-phone) · has a conflict, skip it for now
363. [#3292](https://github.com/iii-hq/workers/pull/3292) feat(acp-client, harness): an iii agent starts a sub-agent in Codex · stands on [#2691](https://github.com/iii-hq/workers/pull/2691) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/agent-mode-follows-chat...acp-client/run-a-sub-agent) · has a conflict, skip it for now
364. [#2692](https://github.com/iii-hq/workers/pull/2692) feat(ade, approval-gate): a permission mode this console may not change says so · stands on [#2519](https://github.com/iii-hq/workers/pull/2519), [#2691](https://github.com/iii-hq/workers/pull/2691) · has a conflict, skip it for now
365. [#3223](https://github.com/iii-hq/workers/pull/3223) refactor(ade): the limit card and the failed turn's card look like the other warnings · stands on [#3032](https://github.com/iii-hq/workers/pull/3032), [#3136](https://github.com/iii-hq/workers/pull/3136) · has a conflict, skip it for now
366. [#3627](https://github.com/iii-hq/workers/pull/3627) feat(harness): a sub-agent can ask a question, its parent agent first · stands on [#2754](https://github.com/iii-hq/workers/pull/2754) · [only its own change](https://github.com/JustYannicc/workers/compare/questions/answer-files...questions/sub-agents-ask) · has a conflict, skip it for now
367. [#3100](https://github.com/iii-hq/workers/pull/3100) feat(ade): a chat that waits for something only you can do says so at its end · stands on [#3057](https://github.com/iii-hq/workers/pull/3057) · [only its own change](https://github.com/JustYannicc/workers/compare/waiting/row-on-limit...waiting/on-you) · has a conflict, skip it for now
368. [#3614](https://github.com/iii-hq/workers/pull/3614) feat(ade): a project's scripts, run from its chats once you have seen the command · stands on [#3025](https://github.com/iii-hq/workers/pull/3025) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/start-in-background-on-main...projects/scripts) · has a conflict, skip it for now
369. [#3191](https://github.com/iii-hq/workers/pull/3191) feat(ade): a link to a chat shows the chat · stands on [#3167](https://github.com/iii-hq/workers/pull/3167) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/copy-link...chat/links-as-chips) · has a conflict, skip it for now
370. [#3297](https://github.com/iii-hq/workers/pull/3297) feat(ade): one side panel width in every chat, for whoever wants it · stands on [#2696](https://github.com/iii-hq/workers/pull/2696), [#2781](https://github.com/iii-hq/workers/pull/2781) · has a conflict, skip it for now
371. [#2740](https://github.com/iii-hq/workers/pull/2740) feat(ade): a chat you wrote but never sent stays in the list · stands on [#2741](https://github.com/iii-hq/workers/pull/2741) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/unsent-marks...sidebar/drafts) · has a conflict, skip it for now
372. [#3343](https://github.com/iii-hq/workers/pull/3343) feat(session-manager): what the person has read is kept with the conversation · stands on [#2902](https://github.com/iii-hq/workers/pull/2902), [#3163](https://github.com/iii-hq/workers/pull/3163) · has a conflict, skip it for now
373. [#3466](https://github.com/iii-hq/workers/pull/3466) fix(ade): a draft from another browser is there when its chat is opened · stands on [#2741](https://github.com/iii-hq/workers/pull/2741) · [only its own change](https://github.com/JustYannicc/workers/compare/sidebar/unsent-marks...sidebar/drafts-follow) · has a conflict, skip it for now
374. [#3121](https://github.com/iii-hq/workers/pull/3121) feat(ade): a localhost link in a chat opens in iii's browser · stands on [#2875](https://github.com/iii-hq/workers/pull/2875) · [only its own change](https://github.com/JustYannicc/workers/compare/next/tabs-know-their-chat...ade/links-in-iiis-browser) · has a conflict, skip it for now
375. [#3425](https://github.com/iii-hq/workers/pull/3425) feat(ade): the device of a message stands in the row under its bubble · stands on [#3329](https://github.com/iii-hq/workers/pull/3329), [#3339](https://github.com/iii-hq/workers/pull/3339) · has a conflict, skip it for now
376. [#3182](https://github.com/iii-hq/workers/pull/3182) refactor(ade): the warning in "Add engine" is a StatusPanel · stands on [#2987](https://github.com/iii-hq/workers/pull/2987), [#3136](https://github.com/iii-hq/workers/pull/3136) · has a conflict, skip it for now
377. [#3544](https://github.com/iii-hq/workers/pull/3544) feat(ade): an agent opens its chat's Traces with a filter · stands on [#3372](https://github.com/iii-hq/workers/pull/3372), [#3415](https://github.com/iii-hq/workers/pull/3415) · has a conflict, skip it for now
378. [#3471](https://github.com/iii-hq/workers/pull/3471) feat(acp-client): a hook can refuse what an agent asks permission for · stands on [#2989](https://github.com/iii-hq/workers/pull/2989), [#3213](https://github.com/iii-hq/workers/pull/3213) · has a conflict, skip it for now
379. [#3011](https://github.com/iii-hq/workers/pull/3011) feat(harness): a chat that moves to another agent says how that went · stands on [#2731](https://github.com/iii-hq/workers/pull/2731) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/sender-note...harness/handover-told) · has a conflict, skip it for now
380. [#3129](https://github.com/iii-hq/workers/pull/3129) feat(browser): a new tab lists the running servers, and a tab waits for one that isn't up yet · stands on [#2875](https://github.com/iii-hq/workers/pull/2875), [#2943](https://github.com/iii-hq/workers/pull/2943) · has a conflict, skip it for now
381. [#3205](https://github.com/iii-hq/workers/pull/3205) feat(harness, session-manager, ade): "Edit from here" takes a chat back to one of your messages · stands on [#2996](https://github.com/iii-hq/workers/pull/2996), [#3329](https://github.com/iii-hq/workers/pull/3329) · has a conflict, skip it for now
382. [#3120](https://github.com/iii-hq/workers/pull/3120) test(ade): the row at the end of a chat, with the real shell on a real engine · stands on [#2994](https://github.com/iii-hq/workers/pull/2994), [#3057](https://github.com/iii-hq/workers/pull/3057) · has a conflict, skip it for now
383. [#3506](https://github.com/iii-hq/workers/pull/3506) feat(harness, ide, ade): the person enters a secret for a command that failed without one · stands on [#3051](https://github.com/iii-hq/workers/pull/3051), [#3062](https://github.com/iii-hq/workers/pull/3062) · has a conflict, skip it for now
384. [#3491](https://github.com/iii-hq/workers/pull/3491) feat(acp-client): fx follows the chat's permission mode, and saves nothing of it · stands on [#3085](https://github.com/iii-hq/workers/pull/3085), [#3380](https://github.com/iii-hq/workers/pull/3380) · has a conflict, skip it for now
385. [#2860](https://github.com/iii-hq/workers/pull/2860) feat(ade): put a prompt aside with ⌘S, and get it back in any chat · stands on [#2847](https://github.com/iii-hq/workers/pull/2847), [#2848](https://github.com/iii-hq/workers/pull/2848) · has a conflict, skip it for now
386. [#3259](https://github.com/iii-hq/workers/pull/3259) feat(ade): the model's button says the level by its name, and the picker says who serves it · stands on [#2640](https://github.com/iii-hq/workers/pull/2640) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/picker-stars...ade/level-by-its-name) · has a conflict, skip it for now
387. [#3096](https://github.com/iii-hq/workers/pull/3096) feat(ade): the effort one level up or down with a key · stands on [#2640](https://github.com/iii-hq/workers/pull/2640) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/picker-stars...composer/effort-up-and-down) · has a conflict, skip it for now
388. [#3277](https://github.com/iii-hq/workers/pull/3277) feat(harness): a notice says when only the person can do it · stands on [#2946](https://github.com/iii-hq/workers/pull/2946), [#3094](https://github.com/iii-hq/workers/pull/3094) · has a conflict, skip it for now
389. [#3531](https://github.com/iii-hq/workers/pull/3531) feat(claude-code,pi): the pages draw on the console's shared terminal · stands on [#3487](https://github.com/iii-hq/workers/pull/3487), [#3516](https://github.com/iii-hq/workers/pull/3516) · has a conflict, skip it for now
390. [#3303](https://github.com/iii-hq/workers/pull/3303) feat(ade): the effort beside the model as a word or as bars · stands on [#2640](https://github.com/iii-hq/workers/pull/2640), [#2781](https://github.com/iii-hq/workers/pull/2781) · has a conflict, skip it for now
391. [#2928](https://github.com/iii-hq/workers/pull/2928) feat(ade): a default model for new chats · stands on [#2640](https://github.com/iii-hq/workers/pull/2640) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/picker-stars...ade/default-model-for-new-chats) · has a conflict, skip it for now
392. [#3067](https://github.com/iii-hq/workers/pull/3067) feat(ade): the goal of a chat above its composer · stands on [#3033](https://github.com/iii-hq/workers/pull/3033), [#3066](https://github.com/iii-hq/workers/pull/3066) · has a conflict, skip it for now
393. [#3453](https://github.com/iii-hq/workers/pull/3453) feat(ade): whose account pays and which mode an agent needs stands above the first message · stands on [#3027](https://github.com/iii-hq/workers/pull/3027), [#3434](https://github.com/iii-hq/workers/pull/3434) · has a conflict, skip it for now
394. [#3300](https://github.com/iii-hq/workers/pull/3300) feat(ade): Cmd+Enter in a chat sends and goes to the next one · stands on [#3025](https://github.com/iii-hq/workers/pull/3025) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/start-in-background-on-main...chat/send-and-next) · has a conflict, skip it for now
395. [#3036](https://github.com/iii-hq/workers/pull/3036) feat(ade): the empty composer suggests what you might write next · stands on [#3025](https://github.com/iii-hq/workers/pull/3025) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/start-in-background-on-main...composer/next-prompt) · has a conflict, skip it for now
396. [#3475](https://github.com/iii-hq/workers/pull/3475) feat(acp-client): Grok Build on your Cursor account, with a sign-in in the browser · stands on [#3434](https://github.com/iii-hq/workers/pull/3434), [#3461](https://github.com/iii-hq/workers/pull/3461) · has a conflict, skip it for now
397. [#3532](https://github.com/iii-hq/workers/pull/3532) feat(ade): a chat that waits for its provider doesn't look failed in the list · stands on [#2984](https://github.com/iii-hq/workers/pull/2984), [#3499](https://github.com/iii-hq/workers/pull/3499) · has a conflict, skip it for now
398. [#3479](https://github.com/iii-hq/workers/pull/3479) feat(ade): find your secrets with $ in the rich text composer · stands on [#3338](https://github.com/iii-hq/workers/pull/3338), [#3367](https://github.com/iii-hq/workers/pull/3367) · has a conflict, skip it for now
399. [#3450](https://github.com/iii-hq/workers/pull/3450) feat(ade): a model's word for more effort shows in the message box · stands on [#2640](https://github.com/iii-hq/workers/pull/2640), [#3048](https://github.com/iii-hq/workers/pull/3048) · has a conflict, skip it for now
400. [#3070](https://github.com/iii-hq/workers/pull/3070) test(ade): one question to two models, with real worktrees and a real approval gate · stands on [#2695](https://github.com/iii-hq/workers/pull/2695), [#2697](https://github.com/iii-hq/workers/pull/2697), [#2994](https://github.com/iii-hq/workers/pull/2994), [#3029](https://github.com/iii-hq/workers/pull/3029) · has a conflict, skip it for now

## Stack 2: 31 parts

1. [#2689](https://github.com/iii-hq/workers/pull/2689) feat(ci): warn about a worker whose changes nobody can observe
2. [#2751](https://github.com/iii-hq/workers/pull/2751) feat(email): an opt-in catch-up on mail that arrived while the IDLE listener was away
3. [#3054](https://github.com/iii-hq/workers/pull/3054) feat(email): a new mail's event has an id that stays the same · stands on [#2689](https://github.com/iii-hq/workers/pull/2689), [#2751](https://github.com/iii-hq/workers/pull/2751)
4. [#2807](https://github.com/iii-hq/workers/pull/2807) feat(github): watch a pull request without webhooks · stands on [#3054](https://github.com/iii-hq/workers/pull/3054) · [only its own change](https://github.com/JustYannicc/workers/compare/email/event-id...github/watch-without-webhooks)
5. [#2811](https://github.com/iii-hq/workers/pull/2811) feat(github): a watch tells only what needs somebody, and loses nothing in between · stands on [#2807](https://github.com/iii-hq/workers/pull/2807) · [only its own change](https://github.com/JustYannicc/workers/compare/github/watch-without-webhooks...github/watch-only-what-matters)
6. [#2816](https://github.com/iii-hq/workers/pull/2816) feat(github): a watch ends by itself and says why · stands on [#2811](https://github.com/iii-hq/workers/pull/2811) · [only its own change](https://github.com/JustYannicc/workers/compare/github/watch-only-what-matters...github/watch-ends)
7. [#2837](https://github.com/iii-hq/workers/pull/2837) feat(github): watch an issue until it is closed · stands on [#2816](https://github.com/iii-hq/workers/pull/2816) · [only its own change](https://github.com/JustYannicc/workers/compare/github/watch-ends...github/watch-an-issue)
8. [#2838](https://github.com/iii-hq/workers/pull/2838) feat(github): an event for whatever concerns the signed-in account · stands on [#2837](https://github.com/iii-hq/workers/pull/2837) · [only its own change](https://github.com/JustYannicc/workers/compare/github/watch-an-issue...github/on-notification)
9. [#3039](https://github.com/iii-hq/workers/pull/3039) feat(github): list pull requests and issues over all repositories, and tell what changed · stands on [#2838](https://github.com/iii-hq/workers/pull/2838) · [only its own change](https://github.com/JustYannicc/workers/compare/github/on-notification...github/items-list)
10. [#3042](https://github.com/iii-hq/workers/pull/3042) feat(github): read one item whole, with what can be done with it now · stands on [#3039](https://github.com/iii-hq/workers/pull/3039) · [only its own change](https://github.com/JustYannicc/workers/compare/github/items-list...github/items-read)
11. [#3045](https://github.com/iii-hq/workers/pull/3045) feat(github): work on a pull request or an issue without leaving iii · stands on [#3042](https://github.com/iii-hq/workers/pull/3042) · [only its own change](https://github.com/JustYannicc/workers/compare/github/items-read...github/items-work)
12. [#3046](https://github.com/iii-hq/workers/pull/3046) feat(github): read the code of a pull request, and comment on the line that was read · stands on [#3045](https://github.com/iii-hq/workers/pull/3045) · [only its own change](https://github.com/JustYannicc/workers/compare/github/items-work...github/items-code)
13. [#3047](https://github.com/iii-hq/workers/pull/3047) feat(github): a merge names the commit that was read, and a lost answer is no refusal · stands on [#3046](https://github.com/iii-hq/workers/pull/3046) · [only its own change](https://github.com/JustYannicc/workers/compare/github/items-code...github/items-merge)
14. [#3313](https://github.com/iii-hq/workers/pull/3313) feat(github): the worker looks, and a page needs no timer · stands on [#3047](https://github.com/iii-hq/workers/pull/3047) · [only its own change](https://github.com/JustYannicc/workers/compare/github/items-merge...github/items-clock)
15. [#3567](https://github.com/iii-hq/workers/pull/3567) fix(github): a watch says all passed again when a workflow ran twice for one commit · stands on [#3313](https://github.com/iii-hq/workers/pull/3313) · [only its own change](https://github.com/JustYannicc/workers/compare/github/items-clock...github/newest-run)
16. [#3598](https://github.com/iii-hq/workers/pull/3598) fix(github): "all passed" waits for required checks that never reported · stands on [#3567](https://github.com/iii-hq/workers/pull/3567) · [only its own change](https://github.com/JustYannicc/workers/compare/github/newest-run...github/required-checks)
17. [#3599](https://github.com/iii-hq/workers/pull/3599) feat(github): a check has its own log and can run again alone · stands on [#3598](https://github.com/iii-hq/workers/pull/3598) · [only its own change](https://github.com/JustYannicc/workers/compare/github/required-checks...github/check-actions)
18. [#3617](https://github.com/iii-hq/workers/pull/3617) feat(github): a watch says when the required checks have passed, and no check hides another of its name · stands on [#3599](https://github.com/iii-hq/workers/pull/3599) · [only its own change](https://github.com/JustYannicc/workers/compare/github/check-actions...github/watch-required-first)
19. [#3056](https://github.com/iii-hq/workers/pull/3056) feat(email): new mail is announced on a server without IDLE too · stands on [#3054](https://github.com/iii-hq/workers/pull/3054) · [only its own change](https://github.com/JustYannicc/workers/compare/email/event-id...email/without-idle)
20. [#3618](https://github.com/iii-hq/workers/pull/3618) feat(github): a watch tells a bot's edits once, and nobody about their own merge · stands on [#3617](https://github.com/iii-hq/workers/pull/3617) · [only its own change](https://github.com/JustYannicc/workers/compare/github/watch-required-first...github/watch-quiet-news)
21. [#3059](https://github.com/iii-hq/workers/pull/3059) feat(email): a sent mail's Message-ID is known to its sender · stands on [#3056](https://github.com/iii-hq/workers/pull/3056) · [only its own change](https://github.com/JustYannicc/workers/compare/email/without-idle...email/message-id)
22. [#2725](https://github.com/iii-hq/workers/pull/2725) feat(kits/base): "babysit this" watches one thing for a chat until it is done · stands on [#2689](https://github.com/iii-hq/workers/pull/2689) · [only its own change](https://github.com/JustYannicc/workers/compare/watch/standard-warning...kits/babysit-skill)
23. [#3619](https://github.com/iii-hq/workers/pull/3619) feat(github): a glance says which watched pull requests moved, and the worker's looks leave the login its hour · stands on [#3618](https://github.com/iii-hq/workers/pull/3618) · [only its own change](https://github.com/JustYannicc/workers/compare/github/watch-quiet-news...github/look-budget)
24. [#2977](https://github.com/iii-hq/workers/pull/2977) feat(slack): slack::on-message says that a message arrived · stands on [#2689](https://github.com/iii-hq/workers/pull/2689) · [only its own change](https://github.com/JustYannicc/workers/compare/watch/standard-warning...slack/on-message)
25. [#2724](https://github.com/iii-hq/workers/pull/2724) docs(ade,kanban): agents that build a worker give it events and a watch · stands on [#3054](https://github.com/iii-hq/workers/pull/3054) · [only its own change](https://github.com/JustYannicc/workers/compare/email/event-id...watch/builders-know)
26. [#2690](https://github.com/iii-hq/workers/pull/2690) feat(ci): a worker that changes data needs an event · stands on [#2689](https://github.com/iii-hq/workers/pull/2689) · [only its own change](https://github.com/JustYannicc/workers/compare/watch/standard-warning...watch/standard-required)
27. [#3620](https://github.com/iii-hq/workers/pull/3620) feat(github): a page reads what is attached to a pull request · stands on [#3619](https://github.com/iii-hq/workers/pull/3619) · [only its own change](https://github.com/JustYannicc/workers/compare/github/look-budget...github/items-reports)
28. [#3498](https://github.com/iii-hq/workers/pull/3498) test(kits): an eval for babysit, with its first results from a real model · stands on [#2725](https://github.com/iii-hq/workers/pull/2725) · [only its own change](https://github.com/JustYannicc/workers/compare/kits/babysit-skill...kits/babysit-eval-model)
29. [#3063](https://github.com/iii-hq/workers/pull/3063) feat(email): a chat can wait for a reply, a sender or any new mail · stands on [#3059](https://github.com/iii-hq/workers/pull/3059) · [only its own change](https://github.com/JustYannicc/workers/compare/email/message-id...email/watch-for-mail)
30. [#2755](https://github.com/iii-hq/workers/pull/2755) feat(web): a chat can watch a website and is told when it changed · stands on [#2689](https://github.com/iii-hq/workers/pull/2689) · [only its own change](https://github.com/JustYannicc/workers/compare/watch/standard-warning...web/watch-page)
31. [#2978](https://github.com/iii-hq/workers/pull/2978) feat(slack): a chat follows a channel, a thread or a person until it ends · stands on [#2977](https://github.com/iii-hq/workers/pull/2977) · [only its own change](https://github.com/JustYannicc/workers/compare/slack/on-message...slack/follow-messages)

## Stack 3: 14 parts

1. [#2668](https://github.com/iii-hq/workers/pull/2668) feat(ade): a row says what happened in the worker's words, and links to it
2. [#3106](https://github.com/iii-hq/workers/pull/3106) feat(ade): what the agent did reads as quiet lines · stands on [#2668](https://github.com/iii-hq/workers/pull/2668) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/plain-words...chat/quiet-tool-rows)
3. [#3001](https://github.com/iii-hq/workers/pull/3001) feat(session-manager): a reader can ask for the briefs of long results
4. [#3201](https://github.com/iii-hq/workers/pull/3201) feat(ade): the way to an answer is one line · stands on [#3106](https://github.com/iii-hq/workers/pull/3106) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/quiet-tool-rows...chat/turn-folds)
5. [#3214](https://github.com/iii-hq/workers/pull/3214) feat(ade): what goes wrong around the model is one quiet row · stands on [#3201](https://github.com/iii-hq/workers/pull/3201) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/turn-folds...chat/one-row-per-trouble)
6. [#2874](https://github.com/iii-hq/workers/pull/2874) feat(session-manager, ade): a running answer sends only its new text
7. [#3377](https://github.com/iii-hq/workers/pull/3377) fix(ade): a finished call keeps its row when a later one has the same id
8. [#3251](https://github.com/iii-hq/workers/pull/3251) feat(ade): work without an answer yet folds as "so far" · stands on [#3214](https://github.com/iii-hq/workers/pull/3214) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/one-row-per-trouble...chat/turn-folds-so-far)
9. [#3006](https://github.com/iii-hq/workers/pull/3006) feat(ade): a long output is fetched when its row is opened · stands on [#2668](https://github.com/iii-hq/workers/pull/2668), [#3001](https://github.com/iii-hq/workers/pull/3001)
10. [#3004](https://github.com/iii-hq/workers/pull/3004) feat(session-manager): a long result reaches an open chat as its brief · stands on [#2874](https://github.com/iii-hq/workers/pull/2874), [#3001](https://github.com/iii-hq/workers/pull/3001)
11. [#3252](https://github.com/iii-hq/workers/pull/3252) feat(ade): an update that a newer answer replaces folds away · stands on [#3251](https://github.com/iii-hq/workers/pull/3251) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/turn-folds-so-far...chat/fold-updates-2)
12. [#3402](https://github.com/iii-hq/workers/pull/3402) fix(ade): a question for approval stands at its own call · stands on [#2668](https://github.com/iii-hq/workers/pull/2668), [#3377](https://github.com/iii-hq/workers/pull/3377)
13. [#3009](https://github.com/iii-hq/workers/pull/3009) feat(ade): a long result arrives in an open chat as its brief · stands on [#3004](https://github.com/iii-hq/workers/pull/3004), [#3006](https://github.com/iii-hq/workers/pull/3006)
14. [#3401](https://github.com/iii-hq/workers/pull/3401) fix(ade): many rows at once show no empty frame, and a jump lands on its approval · stands on [#3106](https://github.com/iii-hq/workers/pull/3106) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/quiet-tool-rows...chat/list-follow-ups) · has a conflict, skip it for now

## Stack 4: 12 parts

1. [#2676](https://github.com/iii-hq/workers/pull/2676) feat(ade): a mentioned chat shows its title as it is now, and one component names a chat
2. [#2871](https://github.com/iii-hq/workers/pull/2871) fix(ade): the names of chats are read again after a break · stands on [#2676](https://github.com/iii-hq/workers/pull/2676) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/chat-name...ade/names-after-a-break)
3. [#2785](https://github.com/iii-hq/workers/pull/2785) feat(ade): a chat's whole family in one list · stands on [#2676](https://github.com/iii-hq/workers/pull/2676) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/chat-name...ade/family-list) · has a conflict, skip it for now
4. [#2819](https://github.com/iii-hq/workers/pull/2819) feat(ade): finished agents fold away, and rows hold still under the pointer · stands on [#2785](https://github.com/iii-hq/workers/pull/2785) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/family-list...ade/family-rows) · has a conflict, skip it for now
5. [#2834](https://github.com/iii-hq/workers/pull/2834) feat(ade): look at a related chat without opening it, or open it beside this one · stands on [#2819](https://github.com/iii-hq/workers/pull/2819) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/family-rows...ade/family-open) · has a conflict, skip it for now
6. [#2798](https://github.com/iii-hq/workers/pull/2798) feat(ade): a message from another chat says which one, and so does a run it stopped · stands on [#2676](https://github.com/iii-hq/workers/pull/2676) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/chat-name...ade/who-sent-it) · has a conflict, skip it for now
7. [#2932](https://github.com/iii-hq/workers/pull/2932) feat(ade): a chat an agent started names the chat it came from · stands on [#2676](https://github.com/iii-hq/workers/pull/2676) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/chat-name...ade/started-by-a-chat-next) · has a conflict, skip it for now
8. [#2866](https://github.com/iii-hq/workers/pull/2866) feat(ade): stop a sub-agent from the list · stands on [#2834](https://github.com/iii-hq/workers/pull/2834) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/family-open...ade/family-stop) · has a conflict, skip it for now
9. [#3174](https://github.com/iii-hq/workers/pull/3174) feat(ade): the chat's header says where the chat belongs · stands on [#2932](https://github.com/iii-hq/workers/pull/2932) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/started-by-a-chat-next...ade/chat-breadcrumb) · has a conflict, skip it for now
10. [#3165](https://github.com/iii-hq/workers/pull/3165) feat(ade): a message names the schedule, workflow or worker that sent it · stands on [#2798](https://github.com/iii-hq/workers/pull/2798) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/who-sent-it...ade/message-from-a-worker) · has a conflict, skip it for now
11. [#3013](https://github.com/iii-hq/workers/pull/3013) feat(ade, harness): how long a sub-agent took · stands on [#2866](https://github.com/iii-hq/workers/pull/2866) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/family-stop...ade/family-time) · has a conflict, skip it for now
12. [#3353](https://github.com/iii-hq/workers/pull/3353) feat(ade): a schedule's name on its message opens it · stands on [#3165](https://github.com/iii-hq/workers/pull/3165), [#3174](https://github.com/iii-hq/workers/pull/3174) · has a conflict, skip it for now

## Stack 5: 11 parts

1. [#2669](https://github.com/iii-hq/workers/pull/2669) feat(ade,ide): the console's and the shell's calls read as sentences · has a conflict, skip it for now
2. [#2672](https://github.com/iii-hq/workers/pull/2672) feat(ade): choose how much of the agent's work a chat shows · stands on [#2669](https://github.com/iii-hq/workers/pull/2669) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/built-in-words...rows/detail-level) · has a conflict, skip it for now
3. [#2670](https://github.com/iii-hq/workers/pull/2670) feat(ade): a call nobody worded shows the function's own title · stands on [#2669](https://github.com/iii-hq/workers/pull/2669) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/built-in-words...rows/function-titles) · has a conflict, skip it for now
4. [#2718](https://github.com/iii-hq/workers/pull/2718) feat(harness): an agent's own calls read as sentences · stands on [#2669](https://github.com/iii-hq/workers/pull/2669) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/built-in-words...rows/harness-words) · has a conflict, skip it for now
5. [#2721](https://github.com/iii-hq/workers/pull/2721) feat(a2ui,provider-openai,provider-openai-codex,state): interfaces, pictures and state read as sentences · stands on [#2669](https://github.com/iii-hq/workers/pull/2669) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/built-in-words...rows/picture-state-words) · has a conflict, skip it for now
6. [#2719](https://github.com/iii-hq/workers/pull/2719) feat(iii-cloud,sentinel): deployments and problems read as sentences · stands on [#2669](https://github.com/iii-hq/workers/pull/2669) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/built-in-words...rows/cloud-words) · has a conflict, skip it for now
7. [#2712](https://github.com/iii-hq/workers/pull/2712) feat(kanban,workflow): the board's and the workflows' calls read as sentences · stands on [#2669](https://github.com/iii-hq/workers/pull/2669) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/built-in-words...rows/kanban-workflow-words) · has a conflict, skip it for now
8. [#2715](https://github.com/iii-hq/workers/pull/2715) feat(code-runner,sandbox-code-runner,ide): scripts and sandboxes read as sentences · stands on [#2669](https://github.com/iii-hq/workers/pull/2669) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/built-in-words...rows/runner-words) · has a conflict, skip it for now
9. [#2673](https://github.com/iii-hq/workers/pull/2673) feat(ade): a screen reader hears the open chat's turns, at a chosen level · stands on [#2672](https://github.com/iii-hq/workers/pull/2672) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/detail-level...rows/screen-reader-levels) · has a conflict, skip it for now
10. [#2723](https://github.com/iii-hq/workers/pull/2723) feat(iii-directory,database,pdf): skills, queries and documents read as sentences · stands on [#2669](https://github.com/iii-hq/workers/pull/2669) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/built-in-words...rows/directory-data-words) · has a conflict, skip it for now
11. [#2722](https://github.com/iii-hq/workers/pull/2722) feat(browser,computer,ios-simulator): what an agent does on a page or a screen reads as sentences · stands on [#2669](https://github.com/iii-hq/workers/pull/2669) · [only its own change](https://github.com/JustYannicc/workers/compare/rows/built-in-words...rows/browser-words) · has a conflict, skip it for now

## Stack 6: 8 parts

1. [#2934](https://github.com/iii-hq/workers/pull/2934) fix(harness, acp-client): side chats work in every agent's conversation
2. [#3012](https://github.com/iii-hq/workers/pull/3012) test(harness): a side chat with a real ACP worker, end to end · stands on [#2934](https://github.com/iii-hq/workers/pull/2934) · [only its own change](https://github.com/JustYannicc/workers/compare/forks/side-chat-in-other-harnesses...forks/side-chat-end-to-end)
3. [#2802](https://github.com/iii-hq/workers/pull/2802) feat(harness, session-manager): merge a fork back into the chat it came from · has a conflict, skip it for now
4. [#2980](https://github.com/iii-hq/workers/pull/2980) feat(harness, session-manager): fork a chat into a chat of its own · stands on [#2802](https://github.com/iii-hq/workers/pull/2802), [#2934](https://github.com/iii-hq/workers/pull/2934) · has a conflict, skip it for now
5. [#2985](https://github.com/iii-hq/workers/pull/2985) feat(ade): merge a fork back into the chat it came from · stands on [#2802](https://github.com/iii-hq/workers/pull/2802) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/merge-fork...harness/merge-fork-back) · has a conflict, skip it for now
6. [#3018](https://github.com/iii-hq/workers/pull/3018) test(harness): a forked chat goes on, end to end · stands on [#2980](https://github.com/iii-hq/workers/pull/2980) · [only its own change](https://github.com/JustYannicc/workers/compare/forks/fork-a-chat...forks/fork-end-to-end) · has a conflict, skip it for now
7. [#3403](https://github.com/iii-hq/workers/pull/3403) feat(harness, acp-client): a fork can go on in a copy of the agent's own session · stands on [#2980](https://github.com/iii-hq/workers/pull/2980) · [only its own change](https://github.com/JustYannicc/workers/compare/forks/fork-a-chat...forks/agents-own-copy) · has a conflict, skip it for now
8. [#3020](https://github.com/iii-hq/workers/pull/3020) feat(ade): fork a chat from any reply · stands on [#2980](https://github.com/iii-hq/workers/pull/2980) · [only its own change](https://github.com/JustYannicc/workers/compare/forks/fork-a-chat...forks/fork-from-a-reply) · has a conflict, skip it for now

## Stack 7: 7 parts

1. [#2736](https://github.com/iii-hq/workers/pull/2736) feat(tailscale): node_guard covers the owner of this node, MagicDNS and HTTPS
2. [#2776](https://github.com/iii-hq/workers/pull/2776) feat(tailscale): egress routes send a program's traffic out through an exit node · stands on [#2736](https://github.com/iii-hq/workers/pull/2736) · [only its own change](https://github.com/JustYannicc/workers/compare/tailscale/tailnet-guard...tailscale/guarded-egress-routes)
3. [#2796](https://github.com/iii-hq/workers/pull/2796) feat(tailscale): a locked egress route stays as it is until the worker restarts · stands on [#2776](https://github.com/iii-hq/workers/pull/2776) · [only its own change](https://github.com/JustYannicc/workers/compare/tailscale/guarded-egress-routes...tailscale/egress-route-lock)
4. [#3024](https://github.com/iii-hq/workers/pull/3024) fix(tailscale): a connection the exit node leaves unanswered gets a second one · stands on [#2776](https://github.com/iii-hq/workers/pull/2776) · [only its own change](https://github.com/JustYannicc/workers/compare/tailscale/guarded-egress-routes...tailscale/second-connection)
5. [#2780](https://github.com/iii-hq/workers/pull/2780) feat(tailscale): an egress route can make its node's auth key · stands on [#2776](https://github.com/iii-hq/workers/pull/2776) · [only its own change](https://github.com/JustYannicc/workers/compare/tailscale/guarded-egress-routes...tailscale/route-keys)
6. [#3000](https://github.com/iii-hq/workers/pull/3000) feat(tailscale): the page shows egress routes and chooses their exit node · stands on [#2796](https://github.com/iii-hq/workers/pull/2796) · [only its own change](https://github.com/JustYannicc/workers/compare/tailscale/egress-route-lock...tailscale/routes-page)
7. [#3143](https://github.com/iii-hq/workers/pull/3143) feat(tailscale): a locked egress route cannot connect past its exit node · stands on [#3024](https://github.com/iii-hq/workers/pull/3024) · [only its own change](https://github.com/JustYannicc/workers/compare/tailscale/second-connection...tailscale/locked-routes)

## Stack 8: 7 parts

1. [#2734](https://github.com/iii-hq/workers/pull/2734) feat(ide): a CSV or TSV file opens as a table
2. [#2810](https://github.com/iii-hq/workers/pull/2810) feat(ide): sound, video and font files open · stands on [#2734](https://github.com/iii-hq/workers/pull/2734) · [only its own change](https://github.com/JustYannicc/workers/compare/ide/csv-as-a-table...ide/media-and-fonts)
3. [#3326](https://github.com/iii-hq/workers/pull/3326) feat(ide): a Mermaid file opens as its diagram · stands on [#2734](https://github.com/iii-hq/workers/pull/2734) · [only its own change](https://github.com/JustYannicc/workers/compare/ide/csv-as-a-table...ide/mermaid-files)
4. [#2812](https://github.com/iii-hq/workers/pull/2812) feat(ade): `InertMarkdown` for text from a file nobody vouches for · stands on [#2810](https://github.com/iii-hq/workers/pull/2810) · [only its own change](https://github.com/JustYannicc/workers/compare/ide/media-and-fonts...ade/inert-markdown) · has a conflict, skip it for now
5. [#2851](https://github.com/iii-hq/workers/pull/2851) feat(ide): a PDF opens in the browser's viewer · stands on [#2812](https://github.com/iii-hq/workers/pull/2812) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/inert-markdown...ide/pdf-viewer) · has a conflict, skip it for now
6. [#2815](https://github.com/iii-hq/workers/pull/2815) feat(ide): a Jupyter notebook opens as a notebook · stands on [#2851](https://github.com/iii-hq/workers/pull/2851) · [only its own change](https://github.com/JustYannicc/workers/compare/ide/pdf-viewer...ide/notebooks) · has a conflict, skip it for now
7. [#2828](https://github.com/iii-hq/workers/pull/2828) feat(ide): Office files and e-books open as text · stands on [#2815](https://github.com/iii-hq/workers/pull/2815) · [only its own change](https://github.com/JustYannicc/workers/compare/ide/notebooks...ide/office-files) · has a conflict, skip it for now

## Stack 9: 7 parts

1. [#2916](https://github.com/iii-hq/workers/pull/2916) feat(approval-gate): a worker can mark a function as needing a person
2. [#2917](https://github.com/iii-hq/workers/pull/2917) feat(approval-gate,ade): a mark that no "always" lifts · stands on [#2916](https://github.com/iii-hq/workers/pull/2916) · [only its own change](https://github.com/JustYannicc/workers/compare/approvals/needs-human-mark...approvals/needs-human-each-time)
3. [#3060](https://github.com/iii-hq/workers/pull/3060) feat(approval-gate): a held call says what it would do · stands on [#2917](https://github.com/iii-hq/workers/pull/2917) · [only its own change](https://github.com/JustYannicc/workers/compare/approvals/needs-human-each-time...approvals/what-a-held-call-would-do)
4. [#3396](https://github.com/iii-hq/workers/pull/3396) feat(approval-gate): mode full can ask about functions nobody marked · stands on [#3060](https://github.com/iii-hq/workers/pull/3060) · [only its own change](https://github.com/JustYannicc/workers/compare/approvals/what-a-held-call-would-do...approval-gate/ask-unmarked-in-full)
5. [#2971](https://github.com/iii-hq/workers/pull/2971) feat(ade): the approval card shows how the function's worker describes it · stands on [#2917](https://github.com/iii-hq/workers/pull/2917) · [only its own change](https://github.com/JustYannicc/workers/compare/approvals/needs-human-each-time...approvals/card-describes-the-function)
6. [#3409](https://github.com/iii-hq/workers/pull/3409) feat(approval-gate): a shell command that only lists needs nobody · stands on [#3396](https://github.com/iii-hq/workers/pull/3396) · [only its own change](https://github.com/JustYannicc/workers/compare/approval-gate/ask-unmarked-in-full...approval-gate/listing-commands)
7. [#3368](https://github.com/iii-hq/workers/pull/3368) feat(ade): a person's own permission lists in Settings · stands on [#2971](https://github.com/iii-hq/workers/pull/2971) · [only its own change](https://github.com/JustYannicc/workers/compare/approvals/card-describes-the-function...settings/own-lists)

## Stack 10: 6 parts

1. [#3169](https://github.com/iii-hq/workers/pull/3169) feat(voice): the word you hear lights up, and a click reads on from there · has a conflict, skip it for now
2. [#3170](https://github.com/iii-hq/workers/pull/3170) feat(voice): read aloud under every reply, and from any marked place · stands on [#3169](https://github.com/iii-hq/workers/pull/3169) · [only its own change](https://github.com/JustYannicc/workers/compare/voice/read-words-light-up...voice/words-light-up) · has a conflict, skip it for now
3. [#3171](https://github.com/iii-hq/workers/pull/3171) feat(voice): a player for what is read aloud: pause, speed, volume, back to the word · stands on [#3170](https://github.com/iii-hq/workers/pull/3170) · [only its own change](https://github.com/JustYannicc/workers/compare/voice/words-light-up...voice/read-aloud-player) · has a conflict, skip it for now
4. [#3362](https://github.com/iii-hq/workers/pull/3362) feat(voice): how you like to be read to, per person: speed, volume, voice, language, what is left out · stands on [#3171](https://github.com/iii-hq/workers/pull/3171) · [only its own change](https://github.com/JustYannicc/workers/compare/voice/read-aloud-player...voice/reading-settings) · has a conflict, skip it for now
5. [#3625](https://github.com/iii-hq/workers/pull/3625) feat(voice): pause and stop reading aloud from the lock screen · stands on [#3171](https://github.com/iii-hq/workers/pull/3171) · [only its own change](https://github.com/JustYannicc/workers/compare/voice/read-aloud-player...voice/lock-screen-controls) · has a conflict, skip it for now
6. [#3363](https://github.com/iii-hq/workers/pull/3363) feat(voice): one switch each for dictation, reading aloud and voice chat; off means gone · stands on [#3362](https://github.com/iii-hq/workers/pull/3362) · [only its own change](https://github.com/JustYannicc/workers/compare/voice/reading-settings...voice/switches) · has a conflict, skip it for now

## Stack 11: 5 parts

1. [#3115](https://github.com/iii-hq/workers/pull/3115) feat(ade,harness,providers): compact a long chat when you return to it
2. [#3247](https://github.com/iii-hq/workers/pull/3247) feat(harness,ade): the summary of a long chat can be written in the background · stands on [#3115](https://github.com/iii-hq/workers/pull/3115) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/compact-when-you-return...harness/summary-ahead)
3. [#3375](https://github.com/iii-hq/workers/pull/3375) feat(harness): the background summary reads the chat from the provider's cache · stands on [#3247](https://github.com/iii-hq/workers/pull/3247) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/summary-ahead...harness/summary-from-the-cache)
4. [#3490](https://github.com/iii-hq/workers/pull/3490) feat(harness): a schedule compacts a long chat that went cold · stands on [#3115](https://github.com/iii-hq/workers/pull/3115) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/compact-when-you-return...harness/schedules-compact-first)
5. [#3470](https://github.com/iii-hq/workers/pull/3470) feat(harness,ade): the summary of a quiet chat is written before its cache ends · stands on [#3375](https://github.com/iii-hq/workers/pull/3375) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/summary-from-the-cache...harness/summary-before-the-cache-ends)

## Stack 12: 5 parts

1. [#3424](https://github.com/iii-hq/workers/pull/3424) feat(harness): a standing rule keeps the user's own words
2. [#3431](https://github.com/iii-hq/workers/pull/3431) feat(harness): an observer can collect what comes too fast · stands on [#3424](https://github.com/iii-hq/workers/pull/3424) · [only its own change](https://github.com/JustYannicc/workers/compare/rules/in-their-own-words...rules/collecting)
3. [#3432](https://github.com/iii-hq/workers/pull/3432) feat(harness): a rule's turn asks before each call · stands on [#3431](https://github.com/iii-hq/workers/pull/3431) · [only its own change](https://github.com/JustYannicc/workers/compare/rules/collecting...rules/asks-first)
4. [#3556](https://github.com/iii-hq/workers/pull/3556) feat(harness): an observer's row says how far it is and who made it · stands on [#3432](https://github.com/iii-hq/workers/pull/3432) · [only its own change](https://github.com/JustYannicc/workers/compare/rules/asks-first...observers/progress)
5. [#3554](https://github.com/iii-hq/workers/pull/3554) feat(harness): an event for the end of a session's work · stands on [#3432](https://github.com/iii-hq/workers/pull/3432) · [only its own change](https://github.com/JustYannicc/workers/compare/rules/asks-first...sessions/on-finished)

## Stack 13: 5 parts

1. [#3436](https://github.com/iii-hq/workers/pull/3436) fix(ade, ide): a `~/` path in a chat opens from the home folder
2. [#3447](https://github.com/iii-hq/workers/pull/3447) feat(ade): a file link in a chat has a menu with Download · stands on [#3436](https://github.com/iii-hq/workers/pull/3436) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/home-paths-open...ade/file-link-menu)
3. [#3451](https://github.com/iii-hq/workers/pull/3451) feat(ade): a link to a picture opens it over the chat · stands on [#3447](https://github.com/iii-hq/workers/pull/3447) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/file-link-menu...ade/pictures-open-over-the-chat)
4. [#3529](https://github.com/iii-hq/workers/pull/3529) feat(ade, ide): a file link opens what the chat changed in the file · stands on [#3447](https://github.com/iii-hq/workers/pull/3447) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/file-link-menu...ade/open-diff)
5. [#3525](https://github.com/iii-hq/workers/pull/3525) feat(ade): a picture opened from a chat goes into the message with one click · stands on [#3451](https://github.com/iii-hq/workers/pull/3451) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/pictures-open-over-the-chat...ade/picture-to-message)

## Stack 14: 5 parts

1. [#3314](https://github.com/iii-hq/workers/pull/3314) fix(voice): only the shortcut that started a dictation finishes it, not the next capital letter
2. [#3316](https://github.com/iii-hq/workers/pull/3316) fix(voice): Escape ends the recording and not the agent, and a recording is always in sight · stands on [#3314](https://github.com/iii-hq/workers/pull/3314) · [only its own change](https://github.com/JustYannicc/workers/compare/voice/only-its-own-keys-finish...voice/escape-ends-the-recording)
3. [#3317](https://github.com/iii-hq/workers/pull/3317) feat(voice): a dictation that failed is kept, and a microphone that hears nothing says so · stands on [#3316](https://github.com/iii-hq/workers/pull/3316) · [only its own change](https://github.com/JustYannicc/workers/compare/voice/escape-ends-the-recording...voice/kept-dictation)
4. [#3361](https://github.com/iii-hq/workers/pull/3361) feat(voice): a mic in every box where sentences are written · stands on [#3316](https://github.com/iii-hq/workers/pull/3316) · [only its own change](https://github.com/JustYannicc/workers/compare/voice/escape-ends-the-recording...voice/mic-in-text-boxes)
5. [#3318](https://github.com/iii-hq/workers/pull/3318) feat(ade, voice): speak and send in one press · stands on [#3317](https://github.com/iii-hq/workers/pull/3317) · [only its own change](https://github.com/JustYannicc/workers/compare/voice/kept-dictation...voice/speak-and-send) · has a conflict, skip it for now

## Stack 15: 4 parts

1. [#2761](https://github.com/iii-hq/workers/pull/2761) perf(browser,computer,database,iii-directory,memory,sandbox-code-runner,workflow,worktree): the pages leave out zod's texts in other languages
2. [#2779](https://github.com/iii-hq/workers/pull/2779) feat(console-ui): worker pages keep up with bursts of events, and the page check knows more · stands on [#2761](https://github.com/iii-hq/workers/pull/2761) · [only its own change](https://github.com/JustYannicc/workers/compare/console-ui/zod-one-language...console-ui/one-push)
3. [#3086](https://github.com/iii-hq/workers/pull/3086) feat(console-ui): a new worker page starts with every rule of the page check · stands on [#2779](https://github.com/iii-hq/workers/pull/2779) · [only its own change](https://github.com/JustYannicc/workers/compare/console-ui/one-push...console-ui/new-pages-strict)
4. [#3156](https://github.com/iii-hq/workers/pull/3156) feat(pages): a risky button says what it does · stands on [#2779](https://github.com/iii-hq/workers/pull/2779) · [only its own change](https://github.com/JustYannicc/workers/compare/console-ui/one-push...pages/risky-buttons)

## Stack 16: 4 parts

1. [#2737](https://github.com/iii-hq/workers/pull/2737) fix(harness, ade): a file in an old reply opens from the folder it was written in
2. [#3488](https://github.com/iii-hq/workers/pull/3488) feat(ade): a file link with a short path opens the file it means · stands on [#2737](https://github.com/iii-hq/workers/pull/2737) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/files-from-their-folder...ade/short-paths-open) · has a conflict, skip it for now
3. [#3535](https://github.com/iii-hq/workers/pull/3535) feat(ade): a file link also looks where the agent worked · stands on [#3488](https://github.com/iii-hq/workers/pull/3488) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/short-paths-open...ade/agent-folders) · has a conflict, skip it for now
4. [#3543](https://github.com/iii-hq/workers/pull/3543) feat(ade): several files fit a link, and a menu lets you choose · stands on [#3535](https://github.com/iii-hq/workers/pull/3535) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/agent-folders...ade/choose-the-file) · has a conflict, skip it for now

## Stack 17: 4 parts

1. [#2658](https://github.com/iii-hq/workers/pull/2658) fix(ade): a file named with its line opens from inline code
2. [#2678](https://github.com/iii-hq/workers/pull/2678) feat(ade): a clicked file offers to add or start the IDE · stands on [#2658](https://github.com/iii-hq/workers/pull/2658) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/line-references-open...ade/ide-one-click)
3. [#3328](https://github.com/iii-hq/workers/pull/3328) feat(ade): a whole path with a line opens from running text · stands on [#2658](https://github.com/iii-hq/workers/pull/2658) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/line-references-open...ade/paths-in-running-text)
4. [#2679](https://github.com/iii-hq/workers/pull/2679) feat(ade, ide): a folder in a reply opens in the IDE · stands on [#2678](https://github.com/iii-hq/workers/pull/2678) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/ide-one-click...ade/folders-open)

## Stack 18: 4 parts

1. [#2664](https://github.com/iii-hq/workers/pull/2664) feat(harness): pull requests, issues and tickets are linked to a chat
2. [#2794](https://github.com/iii-hq/workers/pull/2794) feat(harness): linked items show how they stand now · stands on [#2664](https://github.com/iii-hq/workers/pull/2664) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/linked-items...harness/linked-items-refresh)
3. [#2797](https://github.com/iii-hq/workers/pull/2797) feat(harness): a pull request the agent opens is linked to its chat · stands on [#2794](https://github.com/iii-hq/workers/pull/2794) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/linked-items-refresh...harness/linked-items-created)
4. [#2803](https://github.com/iii-hq/workers/pull/2803) feat(harness): the pull requests of a chat's branch are linked to it · stands on [#2797](https://github.com/iii-hq/workers/pull/2797) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/linked-items-created...harness/linked-items-branch)

## Stack 19: 4 parts

1. [#2662](https://github.com/iii-hq/workers/pull/2662) fix(ade): search finds a chat however old it is · has a conflict, skip it for now
2. [#3132](https://github.com/iii-hq/workers/pull/3132) fix(ade): the palette's search finds chats, not their sub-agents · stands on [#2662](https://github.com/iii-hq/workers/pull/2662) · [only its own change](https://github.com/JustYannicc/workers/compare/chats/search-finds-every-chat...chats/search-without-sub-agents)
3. [#3398](https://github.com/iii-hq/workers/pull/3398) feat(ade): the palette's search finds archived chats · stands on [#3132](https://github.com/iii-hq/workers/pull/3132) · [only its own change](https://github.com/JustYannicc/workers/compare/chats/search-without-sub-agents...chats/search-finds-archived)
4. [#3633](https://github.com/iii-hq/workers/pull/3633) fix(ade): chats found by search show at once · stands on [#2662](https://github.com/iii-hq/workers/pull/2662) · [only its own change](https://github.com/JustYannicc/workers/compare/chats/search-finds-every-chat...chats/search-shows-at-once) · has a conflict, skip it for now

## Stack 20: 4 parts

1. [#2822](https://github.com/iii-hq/workers/pull/2822) fix(ade): a reload opens the chat again that was open
2. [#3217](https://github.com/iii-hq/workers/pull/3217) feat(ade): the chat list is there at once after a reload · has a conflict, skip it for now
3. [#3550](https://github.com/iii-hq/workers/pull/3550) CI fails when an open chat receives more than it has to · stands on [#3217](https://github.com/iii-hq/workers/pull/3217) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/chat-list-at-once...ade/chat-traffic) · has a conflict, skip it for now
4. [#3435](https://github.com/iii-hq/workers/pull/3435) feat(ade): the chat you were in is there to read at once after a reload · stands on [#2822](https://github.com/iii-hq/workers/pull/2822), [#3217](https://github.com/iii-hq/workers/pull/3217) · has a conflict, skip it for now

## Stack 21: 4 parts

1. [#2905](https://github.com/iii-hq/workers/pull/2905) feat(providers): declare which chat inputs each route maps
2. [#3332](https://github.com/iii-hq/workers/pull/3332) feat(llm-router,provider-openai): send audio to a model and a build that both take it · stands on [#2905](https://github.com/iii-hq/workers/pull/2905) · [only its own change](https://github.com/JustYannicc/workers/compare/llm-router/declarations...llm-router/audio-input)
3. [#3419](https://github.com/iii-hq/workers/pull/3419) feat(llm-router,provider-openai): send audio through a gateway the operator lists · stands on [#3332](https://github.com/iii-hq/workers/pull/3332) · [only its own change](https://github.com/JustYannicc/workers/compare/llm-router/audio-input...provider-openai/audio-relays)
4. [#3520](https://github.com/iii-hq/workers/pull/3520) feat(harness,ade): send a recording to a model that takes audio, else its transcript · stands on [#3419](https://github.com/iii-hq/workers/pull/3419) · [only its own change](https://github.com/JustYannicc/workers/compare/provider-openai/audio-relays...harness/chat-recordings)

## Stack 22: 4 parts

1. [#3168](https://github.com/iii-hq/workers/pull/3168) feat: a project can have an icon of its own · has a conflict, skip it for now
2. [#3255](https://github.com/iii-hq/workers/pull/3255) feat: a project shows the icon from its repository, or letters · stands on [#3168](https://github.com/iii-hq/workers/pull/3168) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/icons-web...projects/icons-found) · has a conflict, skip it for now
3. [#3271](https://github.com/iii-hq/workers/pull/3271) feat: more places for a project icon, and a picture dropped or pasted · stands on [#3255](https://github.com/iii-hq/workers/pull/3255) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/icons-found...projects/icons-wider) · has a conflict, skip it for now
4. [#3310](https://github.com/iii-hq/workers/pull/3310) feat: a repository suggests its project's name, colour and icon · stands on [#3271](https://github.com/iii-hq/workers/pull/3271) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/icons-wider...projects/project-file) · has a conflict, skip it for now

## Stack 23: 4 parts

1. [#3072](https://github.com/iii-hq/workers/pull/3072) feat(acp-client): a used-up usage limit ends the turn as one, with its reset
2. [#3073](https://github.com/iii-hq/workers/pull/3073) feat(acp-client): a failed turn can be tried again · stands on [#3072](https://github.com/iii-hq/workers/pull/3072) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/usage-limit-on-main...acp-client/retry-a-failed-turn)
3. [#3321](https://github.com/iii-hq/workers/pull/3321) feat(harness, acp-client): turns of other harnesses are in the usage over a window · stands on [#3073](https://github.com/iii-hq/workers/pull/3073) · [only its own change](https://github.com/JustYannicc/workers/compare/acp-client/retry-a-failed-turn...usage/turns-of-other-harnesses)
4. [#3472](https://github.com/iii-hq/workers/pull/3472) feat(harness): the usage over a window also by day · stands on [#3321](https://github.com/iii-hq/workers/pull/3321) · [only its own change](https://github.com/JustYannicc/workers/compare/usage/turns-of-other-harnesses...usage/by-day)

## Stack 24: 3 parts

1. [#3157](https://github.com/iii-hq/workers/pull/3157) feat(llm-router, provider-elevenlabs, provider-sarvam): names and terms a recogniser listens for
2. [#2416](https://github.com/iii-hq/workers/pull/2416) feat(voice): use a dictionary's words for hints, replacements and pronunciation
3. [#3626](https://github.com/iii-hq/workers/pull/3626) feat(voice): Voice can listen for your project names and skill phrases · stands on [#2416](https://github.com/iii-hq/workers/pull/2416), [#3157](https://github.com/iii-hq/workers/pull/3157)

## Stack 25: 3 parts

1. [#2759](https://github.com/iii-hq/workers/pull/2759) perf(session-manager): trim superseded lines out of a chat's file
2. [#2777](https://github.com/iii-hq/workers/pull/2777) feat(session-manager,ade,context-manager): what old tool output would go, and a chat that shows what is gone · stands on [#2759](https://github.com/iii-hq/workers/pull/2759) · [only its own change](https://github.com/JustYannicc/workers/compare/session-manager/trim-dead-lines...session-manager/old-tool-output)
3. [#2787](https://github.com/iii-hq/workers/pull/2787) feat(session-manager): delete old tool output each night, if switched on · stands on [#2777](https://github.com/iii-hq/workers/pull/2777) · [only its own change](https://github.com/JustYannicc/workers/compare/session-manager/old-tool-output...session-manager/nightly-clean-up)

## Stack 26: 3 parts

1. [#2653](https://github.com/iii-hq/workers/pull/2653) perf(ade): send compressed what gets smaller
2. [#2685](https://github.com/iii-hq/workers/pull/2685) perf(ade): the console reads the engine's function list once · stands on [#2653](https://github.com/iii-hq/workers/pull/2653) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/compress-what-is-sent...ade/one-function-list)
3. [#3548](https://github.com/iii-hq/workers/pull/3548) A page opens without reading the engine's whole function list · stands on [#2685](https://github.com/iii-hq/workers/pull/2685) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/one-function-list...ade/small-function-questions)

## Stack 27: 3 parts

1. [#2878](https://github.com/iii-hq/workers/pull/2878) test(ade): measure switching between workspaces, and limit what it may cost
2. [#2886](https://github.com/iii-hq/workers/pull/2886) feat(ade): keep the workspaces used last as they were left · stands on [#2878](https://github.com/iii-hq/workers/pull/2878) · [only its own change](https://github.com/JustYannicc/workers/compare/console/switching-tests...console/kept-workspaces)
3. [#2888](https://github.com/iii-hq/workers/pull/2888) feat(ade): a worker's page can say that it is resumable · stands on [#2886](https://github.com/iii-hq/workers/pull/2886) · [only its own change](https://github.com/JustYannicc/workers/compare/console/kept-workspaces...console/resumable-pages)

## Stack 28: 3 parts

1. [#2795](https://github.com/iii-hq/workers/pull/2795) feat(ade): load a worker's settings form when its settings open
2. [#2842](https://github.com/iii-hq/workers/pull/2842) fix(ade): a retried lazy module gets an address of its own · stands on [#2795](https://github.com/iii-hq/workers/pull/2795) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/settings-forms-on-open...ade/retry-lazy-modules)
3. [#2944](https://github.com/iii-hq/workers/pull/2944) feat(console-ui,judge): offer settings forms the console loads when opened · stands on [#2795](https://github.com/iii-hq/workers/pull/2795) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/settings-forms-on-open...console-ui/settings-form-asset)

## Stack 29: 3 parts

1. [#3576](https://github.com/iii-hq/workers/pull/3576) fix(computer): zbus 5.19.1 and 6.9.0 (RUSTSEC-2026-0724)
2. [#2967](https://github.com/iii-hq/workers/pull/2967) feat(session-manager): a draft stays a draft until it is sent
3. [#3083](https://github.com/iii-hq/workers/pull/3083) feat(computer): SnapShots, a shortcut that puts a picture of the front window into your draft · stands on [#2967](https://github.com/iii-hq/workers/pull/2967), [#3576](https://github.com/iii-hq/workers/pull/3576)

## Stack 30: 3 parts

1. [#2954](https://github.com/iii-hq/workers/pull/2954) fix(ios-simulator): Xcode's own simulators use up no quota, and a failed boot hides no later one
2. [#2957](https://github.com/iii-hq/workers/pull/2957) feat(ios-simulator): a person can take control of a simulator, and agents wait until they give it back
3. [#2962](https://github.com/iii-hq/workers/pull/2962) feat(ios-simulator): one chat uses a simulator at a time, unused ones shut down, and a boot says what is missing · stands on [#2954](https://github.com/iii-hq/workers/pull/2954), [#2957](https://github.com/iii-hq/workers/pull/2957)

## Stack 31: 3 parts

1. [#3160](https://github.com/iii-hq/workers/pull/3160) feat(mcp-server): list, read and wait for chats
2. [#3374](https://github.com/iii-hq/workers/pull/3374) feat(mcp-server): an endpoint says which chats its callers may see · stands on [#3160](https://github.com/iii-hq/workers/pull/3160) · [only its own change](https://github.com/JustYannicc/workers/compare/outside/chat-tools...chat-tools/who-may-see)
3. [#3386](https://github.com/iii-hq/workers/pull/3386) fix(mcp-server): full pages in the list of chats, and nothing about the ones not shown · stands on [#3374](https://github.com/iii-hq/workers/pull/3374) · [only its own change](https://github.com/JustYannicc/workers/compare/chat-tools/who-may-see...chat-tools/hide-in-lists)

## Stack 32: 3 parts

1. [#3113](https://github.com/iii-hq/workers/pull/3113) fix(ide): Source Control commits no conflict markers and can finish a merge
2. [#3123](https://github.com/iii-hq/workers/pull/3123) fix(ide): rolling back one file no longer touches files its name matches · stands on [#3113](https://github.com/iii-hq/workers/pull/3113) · [only its own change](https://github.com/JustYannicc/workers/compare/ide/commit-conflicts...ide/names-with-brackets)
3. [#3134](https://github.com/iii-hq/workers/pull/3134) fix(ide): a refused commit leaves the staging as it was · stands on [#3113](https://github.com/iii-hq/workers/pull/3113) · [only its own change](https://github.com/JustYannicc/workers/compare/ide/commit-conflicts...ide/refused-commit)

## Stack 33: 3 parts

1. [#3089](https://github.com/iii-hq/workers/pull/3089) fix(ade): a picture is sent as what its bytes are, and a damaged one is left out
2. [#3098](https://github.com/iii-hq/workers/pull/3098) feat(ade): say at once that a HEIC photo can't be converted here · stands on [#3089](https://github.com/iii-hq/workers/pull/3089) · [only its own change](https://github.com/JustYannicc/workers/compare/attachments/look-at-the-bytes...attachments/heic-said-at-once)
3. [#3092](https://github.com/iii-hq/workers/pull/3092) feat(ade): attached pictures keep more detail · stands on [#3089](https://github.com/iii-hq/workers/pull/3089) · [only its own change](https://github.com/JustYannicc/workers/compare/attachments/look-at-the-bytes...attachments/pictures-keep-detail)

## Stack 34: 3 parts

1. [#3467](https://github.com/iii-hq/workers/pull/3467) feat(usage): a worker that says what was used on an engine
2. [#3539](https://github.com/iii-hq/workers/pull/3539) feat(usage): a page with cost, tokens and calls per day · stands on [#3467](https://github.com/iii-hq/workers/pull/3467) · [only its own change](https://github.com/JustYannicc/workers/compare/usage/worker...usage/page)
3. [#3552](https://github.com/iii-hq/workers/pull/3552) feat(usage): an export of finished weeks, for an estimate · stands on [#3539](https://github.com/iii-hq/workers/pull/3539) · [only its own change](https://github.com/JustYannicc/workers/compare/usage/page...usage/export)

## Stack 35: 3 parts

1. [#3315](https://github.com/iii-hq/workers/pull/3315) fix(ide): undoing a turn deletes no file that was there before
2. [#3384](https://github.com/iii-hq/workers/pull/3384) fix(ide): "Undo this turn" brings back links and permissions, and stays within the turn's files · stands on [#3315](https://github.com/iii-hq/workers/pull/3315) · [only its own change](https://github.com/JustYannicc/workers/compare/ide/undo-keeps-old-files...ide/undo-brings-everything-back)
3. [#3537](https://github.com/iii-hq/workers/pull/3537) fix(ide): a turn's list says when it isn't complete · stands on [#3384](https://github.com/iii-hq/workers/pull/3384) · [only its own change](https://github.com/JustYannicc/workers/compare/ide/undo-brings-everything-back...ide/turn-list-says-full)

## Stack 36: 2 parts

1. [#2607](https://github.com/iii-hq/workers/pull/2607) feat(ade): a reply shows the reply, and the rest when you need it · has a conflict, skip it for now
2. [#3088](https://github.com/iii-hq/workers/pull/3088) feat(ade): a worker can put a button under a reply · stands on [#2607](https://github.com/iii-hq/workers/pull/2607) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/quiet-replies...chat/reply-actions) · has a conflict, skip it for now

## Stack 37: 2 parts

1. [#2414](https://github.com/iii-hq/workers/pull/2414) feat(voice): speech presets and per-language voices in one settings record
2. [#2415](https://github.com/iii-hq/workers/pull/2415) feat(voice): a Voices section for presets, language voices and speed · stands on [#2414](https://github.com/iii-hq/workers/pull/2414) · [only its own change](https://github.com/JustYannicc/workers/compare/voice/presets...voice/voices-page)

## Stack 38: 2 parts

1. [#2747](https://github.com/iii-hq/workers/pull/2747) feat(github): read title, state and checks of many linked items at once
2. [#2960](https://github.com/iii-hq/workers/pull/2960) feat(github): linked items know their stack, and a branch finds its pull requests · stands on [#2747](https://github.com/iii-hq/workers/pull/2747) · [only its own change](https://github.com/JustYannicc/workers/compare/github/linked-items-read...github/linked-items-find-next)

## Stack 39: 2 parts

1. [#2738](https://github.com/iii-hq/workers/pull/2738) feat(session-manager): find a chat by its pull request
2. [#2818](https://github.com/iii-hq/workers/pull/2818) feat(session-manager): find a chat by its branch · stands on [#2738](https://github.com/iii-hq/workers/pull/2738) · [only its own change](https://github.com/JustYannicc/workers/compare/sessions/search-branch-and-pr...sessions/search-by-branch) · has a conflict, skip it for now

## Stack 40: 2 parts

1. [#2726](https://github.com/iii-hq/workers/pull/2726) feat(ade): open a chat's folder in your editor, from anywhere in the chat · has a conflict, skip it for now
2. [#2727](https://github.com/iii-hq/workers/pull/2727) feat(ade): your editor opens files on another machine over SSH · stands on [#2726](https://github.com/iii-hq/workers/pull/2726) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/open-in-editor...ade/open-in-editor-ssh) · has a conflict, skip it for now

## Stack 41: 2 parts

1. [#2836](https://github.com/iii-hq/workers/pull/2836) fix(ade): an Enter in the chat is never lost
2. [#3596](https://github.com/iii-hq/workers/pull/3596) fix(ade): pasted text that ends in /word opens no menu · stands on [#2836](https://github.com/iii-hq/workers/pull/2836) · [only its own change](https://github.com/JustYannicc/workers/compare/composer/enter-is-never-lost...composer/paste-opens-no-menu)

## Stack 42: 2 parts

1. [#2806](https://github.com/iii-hq/workers/pull/2806) fix(whatsapp): the page's statuses update by themselves again
2. [#3355](https://github.com/iii-hq/workers/pull/3355) feat(whatsapp): the worker tells when it has taken over a configuration, and the page listens · stands on [#2806](https://github.com/iii-hq/workers/pull/2806) · [only its own change](https://github.com/JustYannicc/workers/compare/whatsapp/page-refreshes-itself...whatsapp/tells-of-its-configuration)

## Stack 43: 2 parts

1. [#2982](https://github.com/iii-hq/workers/pull/2982) feat(mcp-client): a tool call that needs a person's approval waits for it on the page
2. [#3628](https://github.com/iii-hq/workers/pull/3628) feat(mcp-client): a function may see a server's question before the person does · stands on [#2982](https://github.com/iii-hq/workers/pull/2982) · [only its own change](https://github.com/JustYannicc/workers/compare/mcp-client/approval-forms...mcp-client/answer-first)

## Stack 44: 2 parts

1. [#2931](https://github.com/iii-hq/workers/pull/2931) feat(ade): print a chat, not a picture of the console · has a conflict, skip it for now
2. [#2939](https://github.com/iii-hq/workers/pull/2939) feat(ade): Select all, then copy, takes the whole chat · stands on [#2931](https://github.com/iii-hq/workers/pull/2931) · [only its own change](https://github.com/JustYannicc/workers/compare/chat/print...chat/copy-all) · has a conflict, skip it for now

## Stack 45: 2 parts

1. [#2937](https://github.com/iii-hq/workers/pull/2937) feat(harness): a project from a repository's address, or from nothing
2. [#3522](https://github.com/iii-hq/workers/pull/3522) feat(harness): a project remembers the account its repository was cloned with · stands on [#2937](https://github.com/iii-hq/workers/pull/2937) · [only its own change](https://github.com/JustYannicc/workers/compare/projects/from-an-address...projects/remember-the-account)

## Stack 46: 2 parts

1. [#2918](https://github.com/iii-hq/workers/pull/2918) fix(ade): no permission mode shows before the gate has said which one holds
2. [#3350](https://github.com/iii-hq/workers/pull/3350) feat(approval-gate, ade): a chat's changed permission settings are an event, and the console listens · stands on [#2918](https://github.com/iii-hq/workers/pull/2918) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/no-mode-before-it-is-known...approval-gate/on-settings-changed)

## Stack 47: 2 parts

1. [#2898](https://github.com/iii-hq/workers/pull/2898) feat(wrapped): count the year a person spent with their agents
2. [#2903](https://github.com/iii-hq/workers/pull/2903) feat(wrapped): play the year as a story, with a card to share · stands on [#2898](https://github.com/iii-hq/workers/pull/2898) · [only its own change](https://github.com/JustYannicc/workers/compare/wrapped/worker...wrapped/story)

## Stack 48: 2 parts

1. [#3276](https://github.com/iii-hq/workers/pull/3276) feat(ade): a table in a reply can be copied · has a conflict, skip it for now
2. [#3320](https://github.com/iii-hq/workers/pull/3320) feat(ade): a marked part of a chat is copied as Markdown · stands on [#3276](https://github.com/iii-hq/workers/pull/3276) · [only its own change](https://github.com/JustYannicc/workers/compare/md/copy-table...md/copy-selection) · has a conflict, skip it for now

## Stack 49: 2 parts

1. [#3257](https://github.com/iii-hq/workers/pull/3257) feat(browser): render-html draws an MCP App with the call it shows
2. [#3559](https://github.com/iii-hq/workers/pull/3559) feat(browser): the settings can name the one Chromium that draws documents · stands on [#3257](https://github.com/iii-hq/workers/pull/3257) · [only its own change](https://github.com/JustYannicc/workers/compare/browser/draw-an-app...browser/pinned-for-drawing)

## Stack 50: 2 parts

1. [#3186](https://github.com/iii-hq/workers/pull/3186) feat(ade): each browser tab of the console has its own layout
2. [#3235](https://github.com/iii-hq/workers/pull/3235) feat(ade): a page can tell which console window it is in · stands on [#3186](https://github.com/iii-hq/workers/pull/3186) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/own-layout-per-window...ade/window-id-for-pages)

## Stack 51: 2 parts

1. [#3204](https://github.com/iii-hq/workers/pull/3204) fix(ade): pictures reach the model in the order the sentence names them
2. [#3218](https://github.com/iii-hq/workers/pull/3218) feat(ade): what you attached stays in your sentence · stands on [#3204](https://github.com/iii-hq/workers/pull/3204) · [only its own change](https://github.com/JustYannicc/workers/compare/attachments/pictures-in-place...attachments/chips-in-the-sentence)

## Stack 52: 2 parts

1. [#3194](https://github.com/iii-hq/workers/pull/3194) fix(harness): why an answer failed stays out of the next request
2. [#3400](https://github.com/iii-hq/workers/pull/3400) fix(acp-client, session-manager): an answer that failed marks why · stands on [#3194](https://github.com/iii-hq/workers/pull/3194) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/errors-stay-out-of-the-request...errors/marked-in-the-answer) · has a conflict, skip it for now

## Stack 53: 2 parts

1. [#3145](https://github.com/iii-hq/workers/pull/3145) fix(ade): on a phone, Return starts a new line and the button sends
2. [#3154](https://github.com/iii-hq/workers/pull/3154) fix(ade): on a phone, pulling the conversation down puts the keyboard away · stands on [#3145](https://github.com/iii-hq/workers/pull/3145) · [only its own change](https://github.com/JustYannicc/workers/compare/phone/return-new-line...phone/pull-hides-keyboard)

## Stack 54: 2 parts

1. [#3133](https://github.com/iii-hq/workers/pull/3133) fix(ade): saving a worker's settings keeps what changed elsewhere
2. [#3140](https://github.com/iii-hq/workers/pull/3140) fix(ade): saving a provider's settings keeps what changed elsewhere · stands on [#3133](https://github.com/iii-hq/workers/pull/3133) · [only its own change](https://github.com/JustYannicc/workers/compare/settings/keep-changes-from-elsewhere...settings/save-only-if-unchanged)

## Stack 55: 2 parts

1. [#3091](https://github.com/iii-hq/workers/pull/3091) refactor(ade): a dialog in sections is a look of the shared dialog
2. [#3097](https://github.com/iii-hq/workers/pull/3097) refactor(ade): the email prompt looks like the other dialogs · stands on [#3091](https://github.com/iii-hq/workers/pull/3091) · [only its own change](https://github.com/JustYannicc/workers/compare/ade/dialog-sections...ade/email-prompt-shared-look)

## Stack 56: 2 parts

1. [#3483](https://github.com/iii-hq/workers/pull/3483) feat(provider-claude-code): a failed turn says which kind of API error it met
2. [#3602](https://github.com/iii-hq/workers/pull/3602) feat(harness,provider-claude-code): a full Claude Code chat goes on by itself · stands on [#3483](https://github.com/iii-hq/workers/pull/3483) · [only its own change](https://github.com/JustYannicc/workers/compare/claude-code/errors-say-their-kind...claude-code/full-chat-compacts)

## Stack 57: 2 parts

1. [#3569](https://github.com/iii-hq/workers/pull/3569) fix(acp-client): commands quoted in the earlier conversation don't start anything in Antigravity
2. [#3591](https://github.com/iii-hq/workers/pull/3591) fix(acp-client, harness): commands quoted in messages no person wrote don't start anything in Antigravity · stands on [#3569](https://github.com/iii-hq/workers/pull/3569) · [only its own change](https://github.com/JustYannicc/workers/compare/agents/quoted-commands...agents/who-wrote-it)

## Stack 58: 2 parts

1. [#3420](https://github.com/iii-hq/workers/pull/3420) feat(harness,ade): a picture of the app an MCP tool brings
2. [#3533](https://github.com/iii-hq/workers/pull/3533) feat(harness,mcp-client,ade): the person decides whose apps show in the chat · stands on [#3420](https://github.com/iii-hq/workers/pull/3420) · [only its own change](https://github.com/JustYannicc/workers/compare/harness/app-pictures...mcp/dont-show-apps)

## Stack 59: 2 parts

1. [#3523](https://github.com/iii-hq/workers/pull/3523) feat(ide): the open file goes into the message with one click
2. [#3528](https://github.com/iii-hq/workers/pull/3528) feat(ade, ide): a file added to a message again replaces its older copy · stands on [#3523](https://github.com/iii-hq/workers/pull/3523) · [only its own change](https://github.com/JustYannicc/workers/compare/ide/add-to-message...ade/replace-added-file) · has a conflict, skip it for now

## Stack 60: 2 parts

1. [#3360](https://github.com/iii-hq/workers/pull/3360) feat(oauth): sign in to other services, and give workers a fresh token
2. [#3476](https://github.com/iii-hq/workers/pull/3476) feat(oauth): who is signed in, for the workers that take people into a team · stands on [#3360](https://github.com/iii-hq/workers/pull/3360) · [only its own change](https://github.com/JustYannicc/workers/compare/worker/oauth...oauth/id-token)

## Stack 61: 2 parts

1. [#3298](https://github.com/iii-hq/workers/pull/3298) fix(session-manager): the search reads a link by its words, not its address
2. [#3354](https://github.com/iii-hq/workers/pull/3354) feat(session-manager): a search finds a word with or without its accents, and inside Chinese text · stands on [#3298](https://github.com/iii-hq/workers/pull/3298) · [only its own change](https://github.com/JustYannicc/workers/compare/session/search-reads-words...session/search-with-accents)

## Stack 62: 2 parts

1. [#3334](https://github.com/iii-hq/workers/pull/3334) feat(system): say when the machine runs out of memory, disk or CPU
2. [#3335](https://github.com/iii-hq/workers/pull/3335) feat(ade): a notice in the header while the machine runs out · stands on [#3334](https://github.com/iii-hq/workers/pull/3334) · [only its own change](https://github.com/JustYannicc/workers/compare/system/trouble...ade/machine-trouble) · has a conflict, skip it for now

## Single ones, by area

### The console (`ade`, shared UI)

1. [#3558](https://github.com/iii-hq/workers/pull/3558) fix(ade): a text button is readable in the dark theme
2. [#3519](https://github.com/iii-hq/workers/pull/3519) fix(traces): a time range goes on listing new traces
3. [#3364](https://github.com/iii-hq/workers/pull/3364) docs(ade): only the engine's environment turns telemetry off
4. [#3141](https://github.com/iii-hq/workers/pull/3141) fix(ade): a reply without recalled memories has no empty line above it
5. [#3112](https://github.com/iii-hq/workers/pull/3112) refactor(ade): the context meter uses the shared popover as it is
6. [#3414](https://github.com/iii-hq/workers/pull/3414) test(ade): the side chat test holds its reads back until it has sent
7. [#2884](https://github.com/iii-hq/workers/pull/2884) fix(ade): a model that has only an id shows its version with a dot
8. [#2889](https://github.com/iii-hq/workers/pull/2889) fix(ade): code gets its colours on a busy page too
9. [#3331](https://github.com/iii-hq/workers/pull/3331) refactor(ade): the folder browser and the memory chip use the shared parts as they are
10. [#3394](https://github.com/iii-hq/workers/pull/3394) fix(ade): the times of a hidden Traces tab don't show through
11. [#3351](https://github.com/iii-hq/workers/pull/3351) feat(ade): a double click marks a whole piece of inline code
12. [#3592](https://github.com/iii-hq/workers/pull/3592) fix(ade): a link that leads nowhere is text
13. [#3128](https://github.com/iii-hq/workers/pull/3128) fix(ade): Enter that finishes a word in an input method doesn't run a search result
14. [#3445](https://github.com/iii-hq/workers/pull/3445) refactor(ade): sixteen small places use the shared parts as they are
15. [#2910](https://github.com/iii-hq/workers/pull/2910) perf(ade): the clean-up of answered side chats lists only those
16. [#3570](https://github.com/iii-hq/workers/pull/3570) fix(ade): floating pictures leave an open list on a phone to itself
17. [#3482](https://github.com/iii-hq/workers/pull/3482) perf(ade): the dots of a chat at work only fade
18. [#3250](https://github.com/iii-hq/workers/pull/3250) fix(ade): a message just sent keeps its bubble
19. [#3565](https://github.com/iii-hq/workers/pull/3565) fix(ade): the chat list hides no single chat behind "1 more"
20. [#3464](https://github.com/iii-hq/workers/pull/3464) feat(ade): a text file of any kind can be attached
21. [#3412](https://github.com/iii-hq/workers/pull/3412) fix(ade): long paths in seven more tool cards can be read, and the cards use the shared parts
22. [#3146](https://github.com/iii-hq/workers/pull/3146) fix(ade,workers): a phone's keyboard leaves names, commands and addresses as typed
23. [#3486](https://github.com/iii-hq/workers/pull/3486) fix(ade): a page behind another one in its column paints nothing
24. [#2854](https://github.com/iii-hq/workers/pull/2854) fix(ade): a tab nobody has clicked in no longer silences the others
25. [#3327](https://github.com/iii-hq/workers/pull/3327) fix(ade): a table, document or notebook named in a reply opens
26. [#2827](https://github.com/iii-hq/workers/pull/2827) fix(ade): a key stored again stays with the workers that could read it
27. [#2786](https://github.com/iii-hq/workers/pull/2786) fix(ade): what you write while a new chat starts is saved
28. [#3302](https://github.com/iii-hq/workers/pull/3302) refactor(ade): the error card and the web request card use the shared parts, and long headers can be read
29. [#2814](https://github.com/iii-hq/workers/pull/2814) fix(ade): Keep on a question's side chat writes only its own mark
30. [#3231](https://github.com/iii-hq/workers/pull/3231) fix(ade): a file an undo brings back into a draft is stored again
31. [#3578](https://github.com/iii-hq/workers/pull/3578) fix(deps): serde_json 1.0.157 in 34 lock files (RUSTSEC-2026-0650)
32. [#2829](https://github.com/iii-hq/workers/pull/2829) fix(ade): open no pane before the stored layout has arrived
33. [#3340](https://github.com/iii-hq/workers/pull/3340) fix(ade): on a phone, an address opens its page in front
34. [#3605](https://github.com/iii-hq/workers/pull/3605) fix(ade): a diff pasted into the message box is sent as it was pasted
35. [#3399](https://github.com/iii-hq/workers/pull/3399) refactor(ade): the sidebar of the Workers page uses the page's own search box
36. [#3561](https://github.com/iii-hq/workers/pull/3561) feat(ade): "Scroll to end" in a chat you have scrolled up
37. [#2959](https://github.com/iii-hq/workers/pull/2959) fix(ade): links open in a new tab only when they are web pages
38. [#3114](https://github.com/iii-hq/workers/pull/3114) fix(ade): the files under a reply are the ones that changed
39. [#3198](https://github.com/iii-hq/workers/pull/3198) feat(ade): the browser's tab names the open chat
40. [#3105](https://github.com/iii-hq/workers/pull/3105) feat(ade): a new workspace opens with the chat alone
41. [#3232](https://github.com/iii-hq/workers/pull/3232) fix(ade): an open tooltip no longer uses up the Escape
42. [#3358](https://github.com/iii-hq/workers/pull/3358) fix(ade): an Enter right after a reply is no longer dropped
43. [#3542](https://github.com/iii-hq/workers/pull/3542) fix(ade): running times are right on a device whose clock is off
44. [#3150](https://github.com/iii-hq/workers/pull/3150) fix(ade): one Escape does one thing in a running chat
45. [#3185](https://github.com/iii-hq/workers/pull/3185) perf(ade): dragging a divider moves the widths and draws nothing else
46. [#3285](https://github.com/iii-hq/workers/pull/3285) fix(ade): the chat doesn't jump on an iPhone when the finger lifts
47. [#2885](https://github.com/iii-hq/workers/pull/2885) fix(ade): effects that work a second time after their cleanup
48. [#3116](https://github.com/iii-hq/workers/pull/3116) fix(ade): a footnote and a link to a heading lead to their place
49. [#3208](https://github.com/iii-hq/workers/pull/3208) fix(ade): a tap in the phone composer's row gets its click in WebKit
50. [#3319](https://github.com/iii-hq/workers/pull/3319) perf(traces-ui): the traces strip rests while nothing moves
51. [#3158](https://github.com/iii-hq/workers/pull/3158) feat(ade): the chat header shows its meter and its dot only when they say something
52. [#3583](https://github.com/iii-hq/workers/pull/3583) feat(ade): line breaks, raised numbers and parts that fold in a reply
53. [#2631](https://github.com/iii-hq/workers/pull/2631) perf(ade): a reply being written reads only its open end again
54. [#3126](https://github.com/iii-hq/workers/pull/3126) fix(ade): what somebody opened in a chat is still open when they come back
55. [#2887](https://github.com/iii-hq/workers/pull/2887) fix(ade): Backspace deletes the whole selection, pills and all
56. [#3371](https://github.com/iii-hq/workers/pull/3371) fix(ade): a file sent while it is still being stored is stored once
57. [#3572](https://github.com/iii-hq/workers/pull/3572) fix(ade): a click in the chat list opens the chat you aimed at
58. [#3512](https://github.com/iii-hq/workers/pull/3512) feat(ade): a panel fills the workspace and goes back
59. [#2826](https://github.com/iii-hq/workers/pull/2826) fix(ade): a call that fails says why, in one place
60. [#2764](https://github.com/iii-hq/workers/pull/2764) build(traces-ui): publish types that nodenext can read
61. [#3147](https://github.com/iii-hq/workers/pull/3147) fix(ade): Android's Back closes what is open instead of leaving the page
62. [#2882](https://github.com/iii-hq/workers/pull/2882) fix(ade): one copy of what the chat list keeps in the browser
63. [#3192](https://github.com/iii-hq/workers/pull/3192) feat(ade): a worker's page can put an entry into the bar over marked text
64. [#2830](https://github.com/iii-hq/workers/pull/2830) test(ade): the shared controls by keyboard, in a real browser
65. [#3581](https://github.com/iii-hq/workers/pull/3581) fix(ade): a stray click beside a dialog no longer throws away what you typed
66. [#3622](https://github.com/iii-hq/workers/pull/3622) feat(ade): a voice memo in a message can be played, and the agent gets its words
67. [#2617](https://github.com/iii-hq/workers/pull/2617) fix(ade): a page's text is sent only in the chat the page names
68. [#3296](https://github.com/iii-hq/workers/pull/3296) fix(ade): Arabic and Hebrew in a message read from the right
69. [#2909](https://github.com/iii-hq/workers/pull/2909) feat(console-ui, database): a worker's page loads its code when it is opened
70. [#3433](https://github.com/iii-hq/workers/pull/3433) feat(ade): a call the harness asks about can be answered in the chat
71. [#2938](https://github.com/iii-hq/workers/pull/2938) perf(traces-ui): ask for nothing while the page is covered
72. [#3609](https://github.com/iii-hq/workers/pull/3609) feat(ade): you say which workers' pages the ADE loads
73. [#3102](https://github.com/iii-hq/workers/pull/3102) refactor(ade): two pickers nothing draws any more are gone
74. [#3624](https://github.com/iii-hq/workers/pull/3624) feat(ade): your own keyboard shortcuts
75. [#2675](https://github.com/iii-hq/workers/pull/2675) perf(ade): a screen's code loads when it is opened
76. [#3612](https://github.com/iii-hq/workers/pull/3612) feat(ade): the top left and the tab's icon say which build runs
77. [#2643](https://github.com/iii-hq/workers/pull/2643) perf(ade): draw diagrams with pele instead of mermaid
78. [#3193](https://github.com/iii-hq/workers/pull/3193) feat(device-contract): what an app offers of the device it runs on
79. [#3107](https://github.com/iii-hq/workers/pull/3107) feat(ade): personal details are covered until you point at them, and always on a shared screen
80. [#3495](https://github.com/iii-hq/workers/pull/3495) feat(ade): draw on a picture before it is sent
81. [#3481](https://github.com/iii-hq/workers/pull/3481) perf(ade): the relay holds no small message back · has a conflict, skip it for now
82. [#3148](https://github.com/iii-hq/workers/pull/3148) feat(ade): share a reply from the phone's share sheet · has a conflict, skip it for now
83. [#2998](https://github.com/iii-hq/workers/pull/2998) fix(ade): a chat in a git worktree lists only its own changes · has a conflict, skip it for now
84. [#3503](https://github.com/iii-hq/workers/pull/3503) perf(ade): a long transcript is put together at once · has a conflict, skip it for now
85. [#3196](https://github.com/iii-hq/workers/pull/3196) feat(ade): GitHub's notes are drawn as notes · has a conflict, skip it for now
86. [#3430](https://github.com/iii-hq/workers/pull/3430) feat(ade): name a folder outside the project in a message · has a conflict, skip it for now
87. [#3227](https://github.com/iii-hq/workers/pull/3227) feat(ade): the command palette finds settings · has a conflict, skip it for now
88. [#3254](https://github.com/iii-hq/workers/pull/3254) feat(ade, harness): a sub-agent's chat says where to write, and a card says who asks · has a conflict, skip it for now
89. [#2942](https://github.com/iii-hq/workers/pull/2942) feat(ade): a chat can be read with a screen reader · has a conflict, skip it for now
90. [#3211](https://github.com/iii-hq/workers/pull/3211) feat(ade): go through the chats by keyboard · has a conflict, skip it for now
91. [#3161](https://github.com/iii-hq/workers/pull/3161) feat(ade): the folder picker works with the arrow keys · has a conflict, skip it for now
92. [#3336](https://github.com/iii-hq/workers/pull/3336) feat(ade): share into the console from an Android phone · has a conflict, skip it for now
93. [#3130](https://github.com/iii-hq/workers/pull/3130) feat(ade): a whole chat can be copied or saved · has a conflict, skip it for now
94. [#3421](https://github.com/iii-hq/workers/pull/3421) feat(ade): a file link in a chat can open in a window over the chat · has a conflict, skip it for now
95. [#3093](https://github.com/iii-hq/workers/pull/3093) feat(ade): turn a chat's folder into a project · has a conflict, skip it for now

### The harness and the agents

1. [#3270](https://github.com/iii-hq/workers/pull/3270) test(harness): a switch of accounts comes after the sign-in it belongs to
2. [#3463](https://github.com/iii-hq/workers/pull/3463) fix(harness-tui): the hint for an approval card names the keys it has
3. [#3508](https://github.com/iii-hq/workers/pull/3508) fix(provider-claude-code): a file in a linked folder gets one card
4. [#3545](https://github.com/iii-hq/workers/pull/3545) Worker pages ask the engine for the functions they show, not for all
5. [#3555](https://github.com/iii-hq/workers/pull/3555) fix(provider-claude-code): a stopped command with a long text leaves no name in the prompt
6. [#2793](https://github.com/iii-hq/workers/pull/2793) fix(harness): a send no longer asks the engine for its function list
7. [#2656](https://github.com/iii-hq/workers/pull/2656) feat(harness, provider-claude-code, acp-client): agents link the chats they name
8. [#2774](https://github.com/iii-hq/workers/pull/2774) feat(harness): harness::ask::list says how many entries it could not read
9. [#3410](https://github.com/iii-hq/workers/pull/3410) fix(harness): a side chat reads a notification as one, not as the person's words
10. [#3564](https://github.com/iii-hq/workers/pull/3564) fix(acp-client): a chat with Kilo no longer hangs when its model wants to ask something
11. [#3587](https://github.com/iii-hq/workers/pull/3587) fix(acp-client): Codex runs commands in a linked folder on macOS
12. [#3562](https://github.com/iii-hq/workers/pull/3562) fix(harness): the person's last message goes along when a chat moves to another agent
13. [#2904](https://github.com/iii-hq/workers/pull/2904) fix(provider-command-code): send the session ID Command Code requires
14. [#3219](https://github.com/iii-hq/workers/pull/3219) fix(provider-claude-code): a photo Claude Code can't open is the picture the app made of it
15. [#3597](https://github.com/iii-hq/workers/pull/3597) fix(harness): deleting a chat ends the commands its agent left running
16. [#3370](https://github.com/iii-hq/workers/pull/3370) fix(harness): a local model's path stays out of the usage reports
17. [#2956](https://github.com/iii-hq/workers/pull/2956) fix(harness): a question card of a later harness can be closed
18. [#3446](https://github.com/iii-hq/workers/pull/3446) fix(context-manager): remembered limits are a mark of their own beside "fallback"
19. [#3553](https://github.com/iii-hq/workers/pull/3553) fix(provider-claude-code): a new chat whose terminal got no screen starts all the same
20. [#3365](https://github.com/iii-hq/workers/pull/3365) fix(harness,llm-router): an answer's stream says why it ended early
21. [#3509](https://github.com/iii-hq/workers/pull/3509) fix(provider-claude-code): a Stop is over once Claude Code sits idle
22. [#3492](https://github.com/iii-hq/workers/pull/3492) feat(acp-client): the harness hears whether a message sent while Codex works was read
23. [#3630](https://github.com/iii-hq/workers/pull/3630) fix(ade, harness): a new side chat keeps what you typed in it
24. [#3138](https://github.com/iii-hq/workers/pull/3138) fix(provider-claude-code): a conversation no longer hangs on a dead connection after sleep or a change of Wi-Fi
25. [#3291](https://github.com/iii-hq/workers/pull/3291) fix(provider-claude-code): an answer given right after a restart is not lost
26. [#3180](https://github.com/iii-hq/workers/pull/3180) fix(provider-claude-code): a project's disableAllHooks no longer turns off the hooks iii adds
27. [#3288](https://github.com/iii-hq/workers/pull/3288) fix(provider-claude-code): a background sub-agent keeps its question when the turn finishes
28. [#3349](https://github.com/iii-hq/workers/pull/3349) fix(harness): a held call that uses an id again shows its card
29. [#2773](https://github.com/iii-hq/workers/pull/2773) fix(provider-openai-codex): a used-up ChatGPT plan is a usage limit, with its reset
30. [#3080](https://github.com/iii-hq/workers/pull/3080) fix(harness): a finished answer is kept while the session store is away
31. [#3404](https://github.com/iii-hq/workers/pull/3404) perf(harness): a step that asks Memory reads a compacted chat from its last summary
32. [#3278](https://github.com/iii-hq/workers/pull/3278) fix(harness): a new worker's functions are there at once
33. [#2619](https://github.com/iii-hq/workers/pull/2619) fix(provider-claude-code): a message sent as the worker starts is not lost
34. [#3428](https://github.com/iii-hq/workers/pull/3428) feat(session-manager, ade): searches while you type don't pile up
35. [#3137](https://github.com/iii-hq/workers/pull/3137) fix(provider-claude-code): an answer that broke off and was asked for again stands in the chat once
36. [#3549](https://github.com/iii-hq/workers/pull/3549) feat(harness): an agent's call to a tool for its app's page only is refused
37. [#2979](https://github.com/iii-hq/workers/pull/2979) feat(provider-openai,provider-anthropic): a gateway with no account left is a usage limit
38. [#3413](https://github.com/iii-hq/workers/pull/3413) fix(harness): a stop reaches a sub-agent that is just starting
39. [#3465](https://github.com/iii-hq/workers/pull/3465) feat(harness): harness::status can say what a turn answered
40. [#2748](https://github.com/iii-hq/workers/pull/2748) feat(harness,session-manager): a conversation says who started it
41. [#3041](https://github.com/iii-hq/workers/pull/3041) feat(harness): name a model or a project in a chat with @
42. [#3341](https://github.com/iii-hq/workers/pull/3341) feat(context-manager): a summary can be asked for in the chat's own request
43. [#3511](https://github.com/iii-hq/workers/pull/3511) feat(harness,context-manager): what a summary costs is counted
44. [#3111](https://github.com/iii-hq/workers/pull/3111) fix(harness): a picture the provider refuses is left out, and the chat goes on
45. [#3603](https://github.com/iii-hq/workers/pull/3603) feat(harness,provider-claude-code,ade): Auto-compact reaches Claude Code chats
46. [#2991](https://github.com/iii-hq/workers/pull/2991) feat(session-manager): find a text in one chat, page by page
47. [#2799](https://github.com/iii-hq/workers/pull/2799) feat(session-manager): session::changes tells a client which sessions changed while it was away
48. [#2850](https://github.com/iii-hq/workers/pull/2850) fix(harness): Stop answers at once, whatever the turn waits for
49. [#2821](https://github.com/iii-hq/workers/pull/2821) feat(approval-gate): functions the policy judges in every mode (always_judge)
50. [#3588](https://github.com/iii-hq/workers/pull/3588) feat(harness,ade): the question before an update names the chats it interrupts
51. [#2733](https://github.com/iii-hq/workers/pull/2733) feat(harness): a key ties another harness's agent to its chat
52. [#3242](https://github.com/iii-hq/workers/pull/3242) feat(harness): the person is asked after 60 sub-agents in a day
53. [#2411](https://github.com/iii-hq/workers/pull/2411) feat(llm-router,providers): tool_choice on the router
54. [#2966](https://github.com/iii-hq/workers/pull/2966) feat(harness): archiving a conversation pauses the observers that notify it
55. [#2775](https://github.com/iii-hq/workers/pull/2775) fix(acp-client, harness-tui): a sub-agent keeps the name a person gave it · has a conflict, skip it for now
56. [#3031](https://github.com/iii-hq/workers/pull/3031) fix(acp-client): a turn shows under its chat in the console's Traces · has a conflict, skip it for now
57. [#3275](https://github.com/iii-hq/workers/pull/3275) feat(harness, ade): the agent knows which day it is · has a conflict, skip it for now
58. [#3215](https://github.com/iii-hq/workers/pull/3215) feat(harness): an agent can show a message in full while its turn runs · has a conflict, skip it for now
59. [#3187](https://github.com/iii-hq/workers/pull/3187) feat(harness): a chat without a project gets a folder of its own · has a conflict, skip it for now
60. [#3268](https://github.com/iii-hq/workers/pull/3268) feat(session-manager): take a chat out whole and put it back, on this engine or another · has a conflict, skip it for now

### The IDE and git

1. [#3629](https://github.com/iii-hq/workers/pull/3629) test(ide): the stopped job's test reads the event, not its envelope
2. [#2933](https://github.com/iii-hq/workers/pull/2933) test(ide): the test of moved and deleted trees waits for what it needs
3. [#3631](https://github.com/iii-hq/workers/pull/3631) fix(ide): the Search view finds text with a dot in it
4. [#3515](https://github.com/iii-hq/workers/pull/3515) feat(ide): Markdown can open as finished text
5. [#3600](https://github.com/iii-hq/workers/pull/3600) fix(worktree): new files keep a worktree whatever git is set to show
6. [#3104](https://github.com/iii-hq/workers/pull/3104) fix(ide): shell::exec returns at its limit when a process can't be killed
7. [#3478](https://github.com/iii-hq/workers/pull/3478) fix(tmux): an overview is read with one configuration
8. [#3423](https://github.com/iii-hq/workers/pull/3423) fix(ide): an open picture shows its new version
9. [#3593](https://github.com/iii-hq/workers/pull/3593) fix(ide): the page asks git to answer in English, since it reads why git refused
10. [#3480](https://github.com/iii-hq/workers/pull/3480) feat(ide): removing a worktree names the files git ignores
11. [#3610](https://github.com/iii-hq/workers/pull/3610) fix(ide): a diff comes back at the line its tab was left at
12. [#3135](https://github.com/iii-hq/workers/pull/3135) fix(ide): every way to revert a turn asks first
13. [#3530](https://github.com/iii-hq/workers/pull/3530) fix(ide): every way to undo a turn asks first
14. [#2935](https://github.com/iii-hq/workers/pull/2935) fix(ide): a big deletion no longer hides the files a call writes after it
15. [#3422](https://github.com/iii-hq/workers/pull/3422) feat(ide): a file can be downloaded
16. [#3584](https://github.com/iii-hq/workers/pull/3584) fix(ide): changes and diffs keep up while an agent works
17. [#3497](https://github.com/iii-hq/workers/pull/3497) fix(ide): removing a worktree names the changed files git was told to overlook
18. [#3607](https://github.com/iii-hq/workers/pull/3607) fix(ide): no branch switch, merge or removal under another chat that is working there
19. [#2913](https://github.com/iii-hq/workers/pull/2913) fix(ide): replayed output does not answer terminal queries a second time
20. [#3574](https://github.com/iii-hq/workers/pull/3574) fix(ide): push sends a branch to one of its own name, not into the one it was made from
21. [#3500](https://github.com/iii-hq/workers/pull/3500) fix(ide): a terminal on a slow line keeps up, and Ctrl+C shows
22. [#3611](https://github.com/iii-hq/workers/pull/3611) feat(ide): an event when a git worktree is made, moved or removed
23. [#3002](https://github.com/iii-hq/workers/pull/3002) fix(tmux): keep an account's folder while Claude Code uses it
24. [#2758](https://github.com/iii-hq/workers/pull/2758) feat(github): let an approval policy tell pull requests apart by repository
25. [#2700](https://github.com/iii-hq/workers/pull/2700) feat(github): typed github::gist::* functions for gists, their revisions and comments
26. [#3536](https://github.com/iii-hq/workers/pull/3536) feat(identity-oidc): people join a team with their company account (OpenID Connect)

### Browser, computer, voice

1. [#3518](https://github.com/iii-hq/workers/pull/3518) test(browser): the test's web server answers every connection at once
2. [#3563](https://github.com/iii-hq/workers/pull/3563) fix(voice): the end of a dictation is kept when the page is busy as it stops
3. [#3521](https://github.com/iii-hq/workers/pull/3521) fix(voice): a slow old read no longer replaces newer settings
4. [#3594](https://github.com/iii-hq/workers/pull/3594) fix(browser): the address bar searches times, code and addresses with words behind them
5. [#3258](https://github.com/iii-hq/workers/pull/3258) fix(browser): a download that ended before it began is no longer "in progress"
6. [#2778](https://github.com/iii-hq/workers/pull/2778) fix(voice): name a failed service only when there is such a provider
7. [#3379](https://github.com/iii-hq/workers/pull/3379) feat(voice): the agent can know what somebody speaks on
8. [#3197](https://github.com/iii-hq/workers/pull/3197) fix(browser): text typed into a text editor goes to its end
9. [#3142](https://github.com/iii-hq/workers/pull/3142) feat(voice): the clean-up follows the model chosen for writing
10. [#3621](https://github.com/iii-hq/workers/pull/3621) feat(voice): the Voice page transcribes recordings from a phone
11. [#3586](https://github.com/iii-hq/workers/pull/3586) fix(browser): every character can be typed into the live view, from a phone too
12. [#2707](https://github.com/iii-hq/workers/pull/2707) fix(browser): a provider's download holds up neither a PDF render nor a stop
13. [#3175](https://github.com/iii-hq/workers/pull/3175) feat(browser): pick the sites to load from a cookie file
14. [#3489](https://github.com/iii-hq/workers/pull/3489) fix(voice): a German dictation is cleaned up
15. [#3577](https://github.com/iii-hq/workers/pull/3577) feat(browser): request addresses hide the values of known sign-in names · has a conflict, skip it for now
16. [#3109](https://github.com/iii-hq/workers/pull/3109) feat(browser): show a tab's page in light or dark · has a conflict, skip it for now
17. [#2531](https://github.com/iii-hq/workers/pull/2531) fix(browser): logins in regular tabs outlive sleep, restarts and a stop · has a conflict, skip it for now
18. [#2701](https://github.com/iii-hq/workers/pull/2701) feat(browser): blocked_hosts keeps tabs and scraping away from listed hosts · has a conflict, skip it for now

### Everything else

1. [#3580](https://github.com/iii-hq/workers/pull/3580) fix(email): lettre 0.11.26 (RUSTSEC-2026-0665 to -0669)
2. [#3601](https://github.com/iii-hq/workers/pull/3601) fix(document): calamine 0.41 (RUSTSEC-2026-0628)
3. [#2999](https://github.com/iii-hq/workers/pull/2999) perf(kanban): the agent tree hears that something happened, not all of it
4. [#3616](https://github.com/iii-hq/workers/pull/3616) docs(template): a worker page says whose it is
5. [#3590](https://github.com/iii-hq/workers/pull/3590) fix(system): on a Mac, memory in use no longer counts as available
6. [#2981](https://github.com/iii-hq/workers/pull/2981) fix(claude-code): each block of a sub-agent's reply is stored once
7. [#3345](https://github.com/iii-hq/workers/pull/3345) feat(tailscale): a worker without a default port publishes only on a port that is named
8. [#2867](https://github.com/iii-hq/workers/pull/2867) fix(iii-directory): a kit update no longer saves one conflict's text for the next one
9. [#3493](https://github.com/iii-hq/workers/pull/3493) feat(tailscale): the page comes back to the section it was left on
10. [#2831](https://github.com/iii-hq/workers/pull/2831) feat(github): mark the functions that only read
11. [#3324](https://github.com/iii-hq/workers/pull/3324) fix(harness,cron): timers are not late by the time the computer slept
12. [#3462](https://github.com/iii-hq/workers/pull/3462) fix(bridge): the remote function's own error reaches the caller
13. [#3595](https://github.com/iii-hq/workers/pull/3595) fix(cron): deleting a schedule's chat doesn't stop the schedule
14. [#3458](https://github.com/iii-hq/workers/pull/3458) feat(state): the State page comes back to its scope and key
15. [#3110](https://github.com/iii-hq/workers/pull/3110) test(home): a new function elsewhere no longer breaks Home's tests
16. [#3290](https://github.com/iii-hq/workers/pull/3290) feat(cron): a setting lets saved schedules start agents only
17. [#3225](https://github.com/iii-hq/workers/pull/3225) fix(state): a claim answers once it is saved
18. [#2965](https://github.com/iii-hq/workers/pull/2965) build: the worker pages type check with TypeScript 7
19. [#3484](https://github.com/iii-hq/workers/pull/3484) feat(memory): the Memory page comes back to its bank
20. [#3081](https://github.com/iii-hq/workers/pull/3081) ci: warn about files and exports a pull request leaves unused
21. [#3075](https://github.com/iii-hq/workers/pull/3075) ci: open pull requests get a label with their size
22. [#3457](https://github.com/iii-hq/workers/pull/3457) feat(database): the Database page comes back the way you left it
23. [#3037](https://github.com/iii-hq/workers/pull/3037) feat(cron): a saved schedule can run once, at a time written in plain words
24. [#3221](https://github.com/iii-hq/workers/pull/3221) feat(mcp-client): sign in to an MCP server from the call that failed for it
25. [#3155](https://github.com/iii-hq/workers/pull/3155) feat(whatsapp,slack,email): say which functions need a person
26. [#3448](https://github.com/iii-hq/workers/pull/3448) feat(memory): rules and memories reach the agents of other harnesses
27. [#2447](https://github.com/iii-hq/workers/pull/2447) fix(release): prepare the exact worker version before building
28. [#3579](https://github.com/iii-hq/workers/pull/3579) feat(rbac-proxy): end the sessions of one key at once
29. [#3286](https://github.com/iii-hq/workers/pull/3286) feat: 15 more workers say which functions need a person
30. [#2757](https://github.com/iii-hq/workers/pull/2757) feat(workflow,harness): a node can run in another harness
31. [#2713](https://github.com/iii-hq/workers/pull/2713) feat(mcp-client): import the MCP servers Claude Code and Codex already have
32. [#3049](https://github.com/iii-hq/workers/pull/3049) feat(secrets): values that one worker may read once
33. [#3333](https://github.com/iii-hq/workers/pull/3333) feat(onepassword): keep the secrets worker's values in a 1Password vault
34. [#2899](https://github.com/iii-hq/workers/pull/2899) feat(slack): a message, an answer and a reaction say in one line what they do
35. [#3346](https://github.com/iii-hq/workers/pull/3346) feat(reader): web::fetch reads PDFs and office files
36. [#2950](https://github.com/iii-hq/workers/pull/2950) feat(backup): take encrypted Compose snapshots and verify isolated restores
37. [#3469](https://github.com/iii-hq/workers/pull/3469) feat(notifications): agents, schedules and workers can tell the person something
38. [#2760](https://github.com/iii-hq/workers/pull/2760) feat(tailscale): read, validate and save the access policy, with rollback · has a conflict, skip it for now

