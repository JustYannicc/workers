# The 878 pull requests in this branch

As of 29 December 2026, on iii's `main` at `1ff18cd4fd6bbd95bdd38f03ab89721c692d80e0`. "At" is the commit of the pull request that is in here. Eight are newer, up to 31 December: #2668, #2759, #2835, #3201, #3214, #3252, #3624 and #3650. Of those, their own changes are in, without the newer `main` they stand on. Two later changes of your `main` are in as well: #3642 and #3647.

By 30 December you had merged 36 of them, and 161 were joined into one pull request per topic. So a number here can be closed by now; its last comment says which one goes on.

## ade (386)

| Pull request | What | At |
|---|---|---|
| [#2596](https://github.com/iii-hq/workers/pull/2596) | refactor(ade): the chat talks to its composer through one typed host | `22abdd41c6` |
| [#2607](https://github.com/iii-hq/workers/pull/2607) | feat(ade): a reply shows the reply, and the rest when you need it | `db3d8c154c` |
| [#2617](https://github.com/iii-hq/workers/pull/2617) | fix(ade): a page's text is sent only in the chat the page names | `94297dd41a` |
| [#2622](https://github.com/iii-hq/workers/pull/2622) | fix(ade): Stop brings a queued message back after a break in the connection | `15a133f677` |
| [#2631](https://github.com/iii-hq/workers/pull/2631) | perf(ade): a reply being written reads only its open end again | `d851077d3b` |
| [#2635](https://github.com/iii-hq/workers/pull/2635) | feat(ade): T3 Code's model picker, on iii's models | `e4292af128` |
| [#2637](https://github.com/iii-hq/workers/pull/2637) | perf(ade): build the console with the React Compiler | `e28b4d02c1` |
| [#2641](https://github.com/iii-hq/workers/pull/2641) | feat(acp-client, ade): an agent's permission requests follow the chat's permission mode | `88e1bd317d` |
| [#2643](https://github.com/iii-hq/workers/pull/2643) | perf(ade): draw diagrams with pele instead of mermaid | `3117008205` |
| [#2644](https://github.com/iii-hq/workers/pull/2644) | feat(ade): chats have no description any more | `410a2de60a` |
| [#2648](https://github.com/iii-hq/workers/pull/2648) | fix(ade): a lost answer while Stop takes a message out no longer loses the message | `ac2254fb37` |
| [#2650](https://github.com/iii-hq/workers/pull/2650) | feat(ade): personal details are covered until you point at them | `0f50c474d2` |
| [#2653](https://github.com/iii-hq/workers/pull/2653) | perf(ade): send compressed what gets smaller | `5eeba0eaed` |
| [#2658](https://github.com/iii-hq/workers/pull/2658) | fix(ade): a file named with its line opens from inline code | `e4c8a99b11` |
| [#2661](https://github.com/iii-hq/workers/pull/2661) | fix(ade): an Enter waits for the list of models instead of failing without one | `547a15e7c4` |
| [#2662](https://github.com/iii-hq/workers/pull/2662) | fix(ade): search finds a chat however old it is | `70c23dbdd1` |
| [#2666](https://github.com/iii-hq/workers/pull/2666) | perf(ade): a streamed reply redraws only its own row | `a3c1a541d4` |
| [#2667](https://github.com/iii-hq/workers/pull/2667) | feat(ade): the CI count of a pull request, live | `a911d57946` |
| [#2668](https://github.com/iii-hq/workers/pull/2668) | feat(ade): a row says what happened in the worker's words, and links to it | `1e8fbb82f1` |
| [#2671](https://github.com/iii-hq/workers/pull/2671) | feat(harness, ade): context-items counts a pull request's checks | `01a9c27b23` |
| [#2674](https://github.com/iii-hq/workers/pull/2674) | feat(ade): the text engine for a TipTap composer, reading today's drafts | `ac3c19b315` |
| [#2675](https://github.com/iii-hq/workers/pull/2675) | perf(ade): a screen's code loads when it is opened | `c245e8f008` |
| [#2676](https://github.com/iii-hq/workers/pull/2676) | feat(ade): a mentioned chat shows its title as it is now, and one component names a chat | `9783cba134` |
| [#2678](https://github.com/iii-hq/workers/pull/2678) | feat(ade): a clicked file offers to add or start the IDE | `08584ac446` |
| [#2679](https://github.com/iii-hq/workers/pull/2679) | feat(ade, ide): a folder in a reply opens in the IDE | `673ef84efd` |
| [#2681](https://github.com/iii-hq/workers/pull/2681) | fix(ade): the chat list goes on past the newest 200 sessions | `1191cb6922` |
| [#2682](https://github.com/iii-hq/workers/pull/2682) | fix(ade): a pinned chat stays in the list, however old it is | `cd8051a014` |
| [#2685](https://github.com/iii-hq/workers/pull/2685) | perf(ade): the console reads the engine's function list once | `f3032120d6` |
| [#2692](https://github.com/iii-hq/workers/pull/2692) | feat(ade, approval-gate): a permission mode this console may not change says so | `25d3145b98` |
| [#2693](https://github.com/iii-hq/workers/pull/2693) | feat(ade): a panel opened from a chat belongs to that chat | `d961c7f03f` |
| [#2696](https://github.com/iii-hq/workers/pull/2696) | feat(ade): what an agent opens is shown beside its own chat | `731ec80ed5` |
| [#2703](https://github.com/iii-hq/workers/pull/2703) | feat(console-ui): build a worker page with the React Compiler, Functions and Observers first | `4dc57394f2` |
| [#2705](https://github.com/iii-hq/workers/pull/2705) | feat(ade): a TipTap editor for the chat's draft | `df7ecf0c53` |
| [#2706](https://github.com/iii-hq/workers/pull/2706) | feat(ade): a rich text composer behind a switch | `c936e5d56f` |
| [#2716](https://github.com/iii-hq/workers/pull/2716) | feat(ade): link a pull request or an issue to a chat, and take it off again | `6ec39f7059` |
| [#2726](https://github.com/iii-hq/workers/pull/2726) | feat(ade): open a chat's folder in your editor, from anywhere in the chat | `db52704b8f` |
| [#2727](https://github.com/iii-hq/workers/pull/2727) | feat(ade): your editor opens files on another machine over SSH | `be08c2cbb7` |
| [#2735](https://github.com/iii-hq/workers/pull/2735) | feat(ade): a chat says who started it when no person did | `35815f96df` |
| [#2737](https://github.com/iii-hq/workers/pull/2737) | fix(harness, ade): a file in an old reply opens from the folder it was written in | `d9d9ba45bf` |
| [#2739](https://github.com/iii-hq/workers/pull/2739) | feat(ade): pinning and archiving in the chat list can be undone | `bcc897d964` |
| [#2740](https://github.com/iii-hq/workers/pull/2740) | feat(ade): a chat you wrote but never sent stays in the list | `cde867da16` |
| [#2741](https://github.com/iii-hq/workers/pull/2741) | feat(ade): a chat with something unsent in its composer says so in the list | `4bbed14458` |
| [#2742](https://github.com/iii-hq/workers/pull/2742) | feat(ade): a chat's row says in words what the chat does | `cf07e46081` |
| [#2750](https://github.com/iii-hq/workers/pull/2750) | perf(ade): a reply being written leaves the chat list and the composer alone | `2e445f386d` |
| [#2752](https://github.com/iii-hq/workers/pull/2752) | feat(ade): lint text that would stand still in a compiled component | `e9dec90cf6` |
| [#2779](https://github.com/iii-hq/workers/pull/2779) | feat(console-ui): worker pages keep up with bursts of events, and the page check knows more | `0424019444` |
| [#2781](https://github.com/iii-hq/workers/pull/2781) | feat(ade): contrast, chat width and panel animation, chosen per device | `16c013ffe9` |
| [#2786](https://github.com/iii-hq/workers/pull/2786) | fix(ade): what you write while a new chat starts is saved | `15024913d1` |
| [#2788](https://github.com/iii-hq/workers/pull/2788) | fix(ade): a file that changed in nearly every line no longer freezes the console | `b9d2692f21` |
| [#2789](https://github.com/iii-hq/workers/pull/2789) | feat(ade): themes, one for light and one for dark | `bfa48f9f8b` |
| [#2791](https://github.com/iii-hq/workers/pull/2791) | feat(ade): your own themes, from a file or made in the settings | `51d380cf1b` |
| [#2795](https://github.com/iii-hq/workers/pull/2795) | feat(ade): load a worker's settings form when its settings open | `e7a3db0151` |
| [#2800](https://github.com/iii-hq/workers/pull/2800) | fix(ade): a sent message no longer comes back as a draft | `9322a99b3b` |
| [#2804](https://github.com/iii-hq/workers/pull/2804) | fix(ade): a chat that finishes out of sight no longer misses its mark | `e94b6915be` |
| [#2808](https://github.com/iii-hq/workers/pull/2808) | feat(ade): a link to a pull request or an issue has its symbol in the chat | `5afb2e0cb8` |
| [#2809](https://github.com/iii-hq/workers/pull/2809) | feat(ade): a dangerous yes says what it does | `700c3142d4` |
| [#2812](https://github.com/iii-hq/workers/pull/2812) | feat(ade): `InertMarkdown` for text from a file nobody vouches for | `6ab9298325` |
| [#2814](https://github.com/iii-hq/workers/pull/2814) | fix(ade): Keep on a question's side chat writes only its own mark | `e229ed8d18` |
| [#2819](https://github.com/iii-hq/workers/pull/2819) | feat(ade): finished agents fold away, and rows hold still under the pointer | `2788bc9eff` |
| [#2820](https://github.com/iii-hq/workers/pull/2820) | feat(ade): one set of diff settings, for every diff | `632088a6b7` |
| [#2822](https://github.com/iii-hq/workers/pull/2822) | fix(ade): a reload opens the chat again that was open | `ceb29d8e82` |
| [#2823](https://github.com/iii-hq/workers/pull/2823) | fix(ade): the composer says what really holds for permissions | `61d67ef933` |
| [#2824](https://github.com/iii-hq/workers/pull/2824) | feat(ade): the permissions are in sight on a phone too | `c77df5f582` |
| [#2826](https://github.com/iii-hq/workers/pull/2826) | fix(ade): a call that fails says why, in one place | `4344eab645` |
| [#2827](https://github.com/iii-hq/workers/pull/2827) | fix(ade): a key stored again stays with the workers that could read it | `e2dc5bd2de` |
| [#2829](https://github.com/iii-hq/workers/pull/2829) | fix(ade): open no pane before the stored layout has arrived | `72119df8da` |
| [#2830](https://github.com/iii-hq/workers/pull/2830) | test(ade): the shared controls by keyboard, in a real browser | `6322e7fc92` |
| [#2834](https://github.com/iii-hq/workers/pull/2834) | feat(ade): look at a related chat without opening it, or open it beside this one | `17a6b32e3a` |
| [#2835](https://github.com/iii-hq/workers/pull/2835) | feat(ade, harness): a question from the agent takes the composer's place | `0d86a3cf7c` |
| [#2836](https://github.com/iii-hq/workers/pull/2836) | fix(ade): an Enter in the chat is never lost | `ea78426483` |
| [#2839](https://github.com/iii-hq/workers/pull/2839) | feat(ade): broadcast mode hides personal details on a shared screen | `236762b9ef` |
| [#2840](https://github.com/iii-hq/workers/pull/2840) | feat(ade, harness): the send button goes on where a chat stopped | `a81761365f` |
| [#2842](https://github.com/iii-hq/workers/pull/2842) | fix(ade): a retried lazy module gets an address of its own | `b58b7988ae` |
| [#2845](https://github.com/iii-hq/workers/pull/2845) | feat(ade): a lock on the send button | `dbf24aec76` |
| [#2846](https://github.com/iii-hq/workers/pull/2846) | feat(ade): the changes open beside a chat when its turn finishes, if asked to | `81c33a611e` |
| [#2847](https://github.com/iii-hq/workers/pull/2847) | feat(ade): type or paste from anywhere, and it lands in the chat | `d7b9a20b66` |
| [#2848](https://github.com/iii-hq/workers/pull/2848) | feat(ade): ↑ in an empty composer brings back what you sent | `a0438d4867` |
| [#2852](https://github.com/iii-hq/workers/pull/2852) | feat(ade): chat rows show the project, the harness and more | `607786e7f9` |
| [#2854](https://github.com/iii-hq/workers/pull/2854) | fix(ade): a tab nobody has clicked in no longer silences the others | `66db56f8d0` |
| [#2856](https://github.com/iii-hq/workers/pull/2856) | feat(ade): a chat has an address of its own | `3c496a1f12` |
| [#2858](https://github.com/iii-hq/workers/pull/2858) | feat(ade): a new chat asks which project it is for | `20d57f97e5` |
| [#2860](https://github.com/iii-hq/workers/pull/2860) | feat(ade): put a prompt aside with ⌘S, and get it back in any chat | `c83f8457a1` |
| [#2861](https://github.com/iii-hq/workers/pull/2861) | feat(ade): the chat rows can be arranged in Settings | `7b7b9da4cd` |
| [#2862](https://github.com/iii-hq/workers/pull/2862) | feat(ade): a chat's row shows the pull requests and issues it is linked to | `2170ff77b9` |
| [#2864](https://github.com/iii-hq/workers/pull/2864) | feat(ade): Archive in the chat list archives the chat, on every device | `4fc3975adf` |
| [#2866](https://github.com/iii-hq/workers/pull/2866) | feat(ade): stop a sub-agent from the list | `9caf71727d` |
| [#2868](https://github.com/iii-hq/workers/pull/2868) | feat(voice): dictation goes in where the caret is | `f56c21685e` |
| [#2869](https://github.com/iii-hq/workers/pull/2869) | feat(console-ui): worker pages cover emails like the console does | `2248d03507` |
| [#2870](https://github.com/iii-hq/workers/pull/2870) | feat(ade): coming back after a break keeps the page | `e3e6f8ad25` |
| [#2872](https://github.com/iii-hq/workers/pull/2872) | feat(ade): the rich composer keeps the caret's place for dictation | `a4c284c3c2` |
| [#2873](https://github.com/iii-hq/workers/pull/2873) | feat(whatsapp): phone numbers are covered until you point at them | `a4115bcd07` |
| [#2878](https://github.com/iii-hq/workers/pull/2878) | test(ade): measure switching between workspaces, and limit what it may cost | `2fc087e8a0` |
| [#2880](https://github.com/iii-hq/workers/pull/2880) | feat(ade): the slash menu lists everything, and workers bring commands | `3a9f8f855a` |
| [#2882](https://github.com/iii-hq/workers/pull/2882) | fix(ade): one copy of what the chat list keeps in the browser | `d817c16b6e` |
| [#2883](https://github.com/iii-hq/workers/pull/2883) | feat(ade): /usage-limits shows how much of the plan is used | `2f4f379932` |
| [#2884](https://github.com/iii-hq/workers/pull/2884) | fix(ade): a model that has only an id shows its version with a dot | `dc5576e291` |
| [#2885](https://github.com/iii-hq/workers/pull/2885) | fix(ade): effects that work a second time after their cleanup | `1a48ec4714` |
| [#2886](https://github.com/iii-hq/workers/pull/2886) | feat(ade): keep the workspaces used last as they were left | `0b50f3f272` |
| [#2887](https://github.com/iii-hq/workers/pull/2887) | fix(ade): Backspace deletes the whole selection, pills and all | `4d9f0505cc` |
| [#2888](https://github.com/iii-hq/workers/pull/2888) | feat(ade): a worker's page can say that it is resumable | `7173d1ae29` |
| [#2889](https://github.com/iii-hq/workers/pull/2889) | fix(ade): code gets its colours on a busy page too | `33548c343f` |
| [#2893](https://github.com/iii-hq/workers/pull/2893) | fix(ade): "Merge when ready" asks before it merges | `209abb15f9` |
| [#2894](https://github.com/iii-hq/workers/pull/2894) | ci: warn about new long files and new lint findings, not old ones | `1b1b02deaa` |
| [#2895](https://github.com/iii-hq/workers/pull/2895) | feat(ade): a chat opens where you left it, and the line you read stays | `103be32a1f` |
| [#2896](https://github.com/iii-hq/workers/pull/2896) | feat(ade): a line map beside a chat | `a350550756` |
| [#2897](https://github.com/iii-hq/workers/pull/2897) | feat(ade): the side panel says what a chat is watching, and why it stopped | `1fdc5816e4` |
| [#2900](https://github.com/iii-hq/workers/pull/2900) | feat(ade): give the chat T3 Code's measures | `3ed53a7569` |
| [#2901](https://github.com/iii-hq/workers/pull/2901) | feat(ade): open a chat in its own browser window | `dfa2e0b961` |
| [#2906](https://github.com/iii-hq/workers/pull/2906) | feat(ade): check counts follow GitHub's event where the chat watches | `db4091272f` |
| [#2907](https://github.com/iii-hq/workers/pull/2907) | feat(ade): one "Chat options" menu in the rich text composer | `a869311a0b` |
| [#2908](https://github.com/iii-hq/workers/pull/2908) | feat(ade): one system for messages in the corner | `96defbb836` |
| [#2910](https://github.com/iii-hq/workers/pull/2910) | perf(ade): the clean-up of answered side chats lists only those | `db2ca18268` |
| [#2911](https://github.com/iii-hq/workers/pull/2911) | feat(ade): chats can be snoozed, and those at work can have a section | `775a3de331` |
| [#2912](https://github.com/iii-hq/workers/pull/2912) | perf(ade): after a break the console asks only which chats changed (stands on #2682 and #2870) | `6c130c81d9` |
| [#2914](https://github.com/iii-hq/workers/pull/2914) | feat(ade): groups of chats, made by the person | `bb4d22845e` |
| [#2918](https://github.com/iii-hq/workers/pull/2918) | fix(ade): no permission mode shows before the gate has said which one holds | `e36ebb6f4d` |
| [#2919](https://github.com/iii-hq/workers/pull/2919) | feat(ade): menus the page can shine through, solid by default | `40bcc5111d` |
| [#2927](https://github.com/iii-hq/workers/pull/2927) | fix(ade, harness): a disabled switch, checkbox or radio button looks disabled | `5289d351b5` |
| [#2928](https://github.com/iii-hq/workers/pull/2928) | feat(ade): a default model for new chats | `f41d680aa3` |
| [#2931](https://github.com/iii-hq/workers/pull/2931) | feat(ade): print a chat, not a picture of the console | `d06e01bd60` |
| [#2932](https://github.com/iii-hq/workers/pull/2932) | feat(ade): a chat an agent started names the chat it came from | `92c1c3afbe` |
| [#2939](https://github.com/iii-hq/workers/pull/2939) | feat(ade): Select all, then copy, takes the whole chat | `9a1e7f0ed3` |
| [#2940](https://github.com/iii-hq/workers/pull/2940) | fix(acp-client): a question waits for the person, and an "always" is never chosen for them | `7ce70b5160` |
| [#2942](https://github.com/iii-hq/workers/pull/2942) | feat(ade): a chat can be read with a screen reader | `30fd6766a9` |
| [#2948](https://github.com/iii-hq/workers/pull/2948) | feat(ade): notices about chats, decided once for every device | `dba39ce064` |
| [#2958](https://github.com/iii-hq/workers/pull/2958) | feat(ade): Settings › Engines, a page for every engine this browser knows | `381ccf7452` |
| [#2959](https://github.com/iii-hq/workers/pull/2959) | fix(ade): links open in a new tab only when they are web pages | `856d9ba1d8` |
| [#2961](https://github.com/iii-hq/workers/pull/2961) | feat(ade): ask an agent for a theme | `467f839723` |
| [#2963](https://github.com/iii-hq/workers/pull/2963) | feat(ade): a map of your engines in Settings | `e81c20342e` |
| [#2971](https://github.com/iii-hq/workers/pull/2971) | feat(ade): the approval card shows how the function's worker describes it | `a261c63b66` |
| [#2974](https://github.com/iii-hq/workers/pull/2974) | feat(ade): add an engine without leaving the one you are on | `b9e221618f` |
| [#2976](https://github.com/iii-hq/workers/pull/2976) | feat(ade): T3 Code's "Add project" screen | `e632bbcda0` |
| [#2984](https://github.com/iii-hq/workers/pull/2984) | feat(ade): a chat at its usage limit says when it carries on | `4d75496a87` |
| [#2985](https://github.com/iii-hq/workers/pull/2985) | feat(ade): merge a fork back into the chat it came from | `6d5d9ba8ee` |
| [#2987](https://github.com/iii-hq/workers/pull/2987) | feat(ade): start a new chat on another engine | `f2545358b2` |
| [#2998](https://github.com/iii-hq/workers/pull/2998) | fix(ade): a chat in a git worktree lists only its own changes | `79dfd2e48b` |
| [#3003](https://github.com/iii-hq/workers/pull/3003) | feat(ade): choose which single rows the Context panel shows | `3381a69a05` |
| [#3006](https://github.com/iii-hq/workers/pull/3006) | feat(ade): a long output is fetched when its row is opened | `3b9375a220` |
| [#3009](https://github.com/iii-hq/workers/pull/3009) | feat(ade): a long result arrives in an open chat as its brief | `06590d2fe1` |
| [#3010](https://github.com/iii-hq/workers/pull/3010) | feat(ade): the console can speak another language, the General page first | `1cd93a6f33` |
| [#3013](https://github.com/iii-hq/workers/pull/3013) | feat(ade, harness): how long a sub-agent took | `47774d3780` |
| [#3015](https://github.com/iii-hq/workers/pull/3015) | feat(ade): a new chat can get a git worktree of its own | `c66a9233d7` |
| [#3022](https://github.com/iii-hq/workers/pull/3022) | fix(ade): a message waits for the chat's permission mode | `58630dbbe6` |
| [#3025](https://github.com/iii-hq/workers/pull/3025) | feat(ade): Cmd+Enter starts a new chat in the background | `cf560ecd4c` |
| [#3027](https://github.com/iii-hq/workers/pull/3027) | feat(ade): install agents of the ACP registry from Settings | `51af45e65f` |
| [#3029](https://github.com/iii-hq/workers/pull/3029) | feat(ade): one question to several models | `920051c8bc` |
| [#3032](https://github.com/iii-hq/workers/pull/3032) | feat(ade): a chat at its usage limit says when it carries on, with what you can do | `30adb836c5` |
| [#3035](https://github.com/iii-hq/workers/pull/3035) | feat(ade): a pull request's row has a button for what comes next | `9d274f7fdd` |
| [#3036](https://github.com/iii-hq/workers/pull/3036) | feat(ade): the empty composer suggests what you might write next | `f7ca4000ec` |
| [#3040](https://github.com/iii-hq/workers/pull/3040) | feat(ade): find in the whole chat | `e680de531e` |
| [#3043](https://github.com/iii-hq/workers/pull/3043) | feat(ade): a page for pull requests and one for issues, over every connected service | `83d3e22562` |
| [#3044](https://github.com/iii-hq/workers/pull/3044) | feat(ade): a chat's side panel lists its running servers, opens and stops them | `717ffc3617` |
| [#3048](https://github.com/iii-hq/workers/pull/3048) | feat(ade): write "babysit this PR", and the skill comes along | `b837a03351` |
| [#3050](https://github.com/iii-hq/workers/pull/3050) | feat(ade): an eye on the pull request a chat watches | `49dbad56d6` |
| [#3052](https://github.com/iii-hq/workers/pull/3052) | feat(ade): filters, typed filters and saved views on the pull requests and issues pages | `93737c1e5f` |
| [#3053](https://github.com/iii-hq/workers/pull/3053) | feat(ade): a pull request or an issue opens beside the list | `3e505400ff` |
| [#3055](https://github.com/iii-hq/workers/pull/3055) | feat(ade): the code of a pull request, with what is said on its lines | `1fd44dc151` |
| [#3058](https://github.com/iii-hq/workers/pull/3058) | feat(ade): comment, review, approve, merge and close on the pull request's own page | `607423fb95` |
| [#3061](https://github.com/iii-hq/workers/pull/3061) | feat(ade): comments on the lines of a pull request, sent as one review | `79281d318f` |
| [#3066](https://github.com/iii-hq/workers/pull/3066) | feat(ade): /clear starts a fresh session in the same chat | `b1da14ca6e` |
| [#3067](https://github.com/iii-hq/workers/pull/3067) | feat(ade): the goal of a chat above its composer | `e710ad5300` |
| [#3068](https://github.com/iii-hq/workers/pull/3068) | feat(ade): the issues page reads Jira | `4fd88d65a7` |
| [#3070](https://github.com/iii-hq/workers/pull/3070) | test(ade): one question to two models, with real worktrees and a real approval gate | `4b6e3fe01b` |
| [#3074](https://github.com/iii-hq/workers/pull/3074) | feat(ade): fix a pull request in a new chat with a worktree of its own | `71b48288eb` |
| [#3084](https://github.com/iii-hq/workers/pull/3084) | feat(ade): keys for the previous and the next turn of a chat | `60d2e4a6bd` |
| [#3086](https://github.com/iii-hq/workers/pull/3086) | feat(console-ui): a new worker page starts with every rule of the page check | `14a6615675` |
| [#3088](https://github.com/iii-hq/workers/pull/3088) | feat(ade): a worker can put a button under a reply | `beeb1f6195` |
| [#3089](https://github.com/iii-hq/workers/pull/3089) | fix(ade): a picture is sent as what its bytes are, and a damaged one is left out | `f3a8c78c31` |
| [#3091](https://github.com/iii-hq/workers/pull/3091) | refactor(ade): a dialog in sections is a look of the shared dialog | `50941a4f22` |
| [#3092](https://github.com/iii-hq/workers/pull/3092) | feat(ade): attached pictures keep more detail | `24298cbe6b` |
| [#3093](https://github.com/iii-hq/workers/pull/3093) | feat(ade): turn a chat's folder into a project | `ba48493949` |
| [#3096](https://github.com/iii-hq/workers/pull/3096) | feat(ade): the effort one level up or down with a key | `835dd0230b` |
| [#3097](https://github.com/iii-hq/workers/pull/3097) | refactor(ade): the email prompt looks like the other dialogs | `adbc60344e` |
| [#3098](https://github.com/iii-hq/workers/pull/3098) | feat(ade): say at once that a HEIC photo can't be converted here | `52d2f4e9a7` |
| [#3100](https://github.com/iii-hq/workers/pull/3100) | feat(ade): a chat that waits for something only you can do says so at its end | `8b9202bc88` |
| [#3102](https://github.com/iii-hq/workers/pull/3102) | refactor(ade): two pickers nothing draws any more are gone | `99d459d422` |
| [#3105](https://github.com/iii-hq/workers/pull/3105) | feat(ade): a new workspace opens with the chat alone | `727c2952ce` |
| [#3107](https://github.com/iii-hq/workers/pull/3107) | feat(tailscale): addresses and sign-in emails are covered on its page | `ba70d6f981` |
| [#3108](https://github.com/iii-hq/workers/pull/3108) | feat(ade): "Needs you" in the chat list for what only you can do | `ef67f679fe` |
| [#3112](https://github.com/iii-hq/workers/pull/3112) | refactor(ade): the context meter uses the shared popover as it is | `b468622c41` |
| [#3114](https://github.com/iii-hq/workers/pull/3114) | fix(ade): the files under a reply are the ones that changed | `5c12a463be` |
| [#3115](https://github.com/iii-hq/workers/pull/3115) | feat(ade,harness,providers): compact a long chat when you return to it | `426457dc49` |
| [#3116](https://github.com/iii-hq/workers/pull/3116) | fix(ade): a footnote and a link to a heading lead to their place | `7d322344cf` |
| [#3117](https://github.com/iii-hq/workers/pull/3117) | feat(ade): the card of a skill opens its instructions | `aa67ec58e8` |
| [#3118](https://github.com/iii-hq/workers/pull/3118) | feat(ade): the rich text composer's / menu lists everything, best match first | `094bb7a756` |
| [#3120](https://github.com/iii-hq/workers/pull/3120) | test(ade): the row at the end of a chat, with the real shell on a real engine | `8ce10430f6` |
| [#3121](https://github.com/iii-hq/workers/pull/3121) | feat(ade): a localhost link in a chat opens in iii's browser | `6a7db8fcab` |
| [#3125](https://github.com/iii-hq/workers/pull/3125) | feat(ade,ide): one shared terminal on Ghostty's engine, and the IDE on it | `4482e38782` |
| [#3126](https://github.com/iii-hq/workers/pull/3126) | fix(ade): what somebody opened in a chat is still open when they come back | `cf5604766d` |
| [#3127](https://github.com/iii-hq/workers/pull/3127) | feat(ade): dictated words light up a skill | `664e63f606` |
| [#3128](https://github.com/iii-hq/workers/pull/3128) | fix(ade): Enter that finishes a word in an input method doesn't run a search result | `bea8a0228e` |
| [#3130](https://github.com/iii-hq/workers/pull/3130) | feat(ade): a whole chat can be copied or saved | `9b28710e38` |
| [#3132](https://github.com/iii-hq/workers/pull/3132) | fix(ade): the palette's search finds chats, not their sub-agents | `b7fa3dfad0` |
| [#3133](https://github.com/iii-hq/workers/pull/3133) | fix(ade): saving a worker's settings keeps what changed elsewhere | `3ff7df5a15` |
| [#3136](https://github.com/iii-hq/workers/pull/3136) | refactor(ade): the console's warnings are drawn by one part | `ee4a3ff704` |
| [#3139](https://github.com/iii-hq/workers/pull/3139) | feat(ade): a search hit opens the chat at its message | `bb8a916c92` |
| [#3140](https://github.com/iii-hq/workers/pull/3140) | fix(ade): saving a provider's settings keeps what changed elsewhere | `b5a808954f` |
| [#3141](https://github.com/iii-hq/workers/pull/3141) | fix(ade): a reply without recalled memories has no empty line above it | `6d4c74fced` |
| [#3144](https://github.com/iii-hq/workers/pull/3144) | feat(ade, harness): a pasted API key stays out of the message | `7ba3b2a1c2` |
| [#3145](https://github.com/iii-hq/workers/pull/3145) | fix(ade): on a phone, Return starts a new line and the button sends | `478b0769e5` |
| [#3146](https://github.com/iii-hq/workers/pull/3146) | fix(ade,workers): a phone's keyboard leaves names, commands and addresses as typed | `47fa55231f` |
| [#3147](https://github.com/iii-hq/workers/pull/3147) | fix(ade): Android's Back closes what is open instead of leaving the page | `1622cf0f5d` |
| [#3148](https://github.com/iii-hq/workers/pull/3148) | feat(ade): share a reply from the phone's share sheet | `a5231f0581` |
| [#3150](https://github.com/iii-hq/workers/pull/3150) | fix(ade): one Escape does one thing in a running chat | `1a8b438865` |
| [#3154](https://github.com/iii-hq/workers/pull/3154) | fix(ade): on a phone, pulling the conversation down puts the keyboard away | `a209a20bc2` |
| [#3156](https://github.com/iii-hq/workers/pull/3156) | feat(pages): a risky button says what it does | `db36fd2a45` |
| [#3158](https://github.com/iii-hq/workers/pull/3158) | feat(ade): the chat header shows its meter and its dot only when they say something | `9989f81bcf` |
| [#3161](https://github.com/iii-hq/workers/pull/3161) | feat(ade): the folder picker works with the arrow keys | `9236fdc2c3` |
| [#3166](https://github.com/iii-hq/workers/pull/3166) | feat(ade): a new chat asks what to build in the project | `719d803443` |
| [#3167](https://github.com/iii-hq/workers/pull/3167) | feat(ade): copy a link to a chat or to one message | `fbfe52ac8f` |
| [#3168](https://github.com/iii-hq/workers/pull/3168) | feat: a project can have an icon of its own | `ac142b1c4d` |
| [#3173](https://github.com/iii-hq/workers/pull/3173) | feat(ade): a Markdown block can be shown as the finished text | `e6d2f37943` |
| [#3174](https://github.com/iii-hq/workers/pull/3174) | feat(ade): the chat's header says where the chat belongs | `2bd5a487c5` |
| [#3176](https://github.com/iii-hq/workers/pull/3176) | feat(ade,ide): a terminal button for every chat | `503f355aea` |
| [#3179](https://github.com/iii-hq/workers/pull/3179) | feat(ade): every source in "Add project" | `7357dc7a17` |
| [#3181](https://github.com/iii-hq/workers/pull/3181) | feat(ade): the rich text composer's menus show the chosen row in full | `d40eab81d5` |
| [#3182](https://github.com/iii-hq/workers/pull/3182) | refactor(ade): the warning in "Add engine" is a StatusPanel | `4f05cacae1` |
| [#3183](https://github.com/iii-hq/workers/pull/3183) | feat(ade): $ lists the skills in the rich text composer, and : puts in a skill's text | `c677652fc8` |
| [#3184](https://github.com/iii-hq/workers/pull/3184) | feat(ade): # finds the repository's pull requests in the rich text composer | `227e857536` |
| [#3185](https://github.com/iii-hq/workers/pull/3185) | perf(ade): dragging a divider moves the widths and draws nothing else | `8b8766d704` |
| [#3186](https://github.com/iii-hq/workers/pull/3186) | feat(ade): each browser tab of the console has its own layout | `29e7acf0c1` |
| [#3190](https://github.com/iii-hq/workers/pull/3190) | feat(ade): the pull requests pages have no clock for what their worker watches | `4016e4eec8` |
| [#3191](https://github.com/iii-hq/workers/pull/3191) | feat(ade): a link to a chat shows the chat | `1db669c1a3` |
| [#3192](https://github.com/iii-hq/workers/pull/3192) | feat(ade): a worker's page can put an entry into the bar over marked text | `6986bcef03` |
| [#3196](https://github.com/iii-hq/workers/pull/3196) | feat(ade): GitHub's notes are drawn as notes | `3d655ffa10` |
| [#3198](https://github.com/iii-hq/workers/pull/3198) | feat(ade): the browser's tab names the open chat | `f7c82d14b0` |
| [#3199](https://github.com/iii-hq/workers/pull/3199) | feat(ade): archiving the open chat opens the next one | `be1b823969` |
| [#3201](https://github.com/iii-hq/workers/pull/3201) | feat(ade): the way to an answer is one line | `5a2da059e2` |
| [#3202](https://github.com/iii-hq/workers/pull/3202) | feat(ade): several chats of the list at once | `938cfcbf1f` |
| [#3203](https://github.com/iii-hq/workers/pull/3203) | feat(ade): archive and pin the open chat by key | `e4cf0b2df0` |
| [#3204](https://github.com/iii-hq/workers/pull/3204) | fix(ade): pictures reach the model in the order the sentence names them | `22dc6fb257` |
| [#3208](https://github.com/iii-hq/workers/pull/3208) | fix(ade): a tap in the phone composer's row gets its click in WebKit | `3d438de539` |
| [#3211](https://github.com/iii-hq/workers/pull/3211) | feat(ade): go through the chats by keyboard | `69b588bcd8` |
| [#3212](https://github.com/iii-hq/workers/pull/3212) | feat(ade): a new chat says what waits for you and where you left off | `6b7e3d5724` |
| [#3214](https://github.com/iii-hq/workers/pull/3214) | feat(ade): what goes wrong around the model is one quiet row | `ba6f10f45e` |
| [#3217](https://github.com/iii-hq/workers/pull/3217) | feat(ade): the chat list is there at once after a reload | `4333dfad71` |
| [#3218](https://github.com/iii-hq/workers/pull/3218) | feat(ade): what you attached stays in your sentence | `caa45f3a8f` |
| [#3223](https://github.com/iii-hq/workers/pull/3223) | refactor(ade): the limit card and the failed turn's card look like the other warnings | `d59a00ec63` |
| [#3224](https://github.com/iii-hq/workers/pull/3224) | feat(ade): a pull request or an issue opens beside the chat | `9797deabb0` |
| [#3226](https://github.com/iii-hq/workers/pull/3226) | feat(ade): the chat list starts with one row: Search, view options, New chat | `12dcdc0c1d` |
| [#3227](https://github.com/iii-hq/workers/pull/3227) | feat(ade): the command palette finds settings | `d080c2552f` |
| [#3228](https://github.com/iii-hq/workers/pull/3228) | feat(ade): a new chat's project is picked in the command palette | `04cf5c20c8` |
| [#3229](https://github.com/iii-hq/workers/pull/3229) | feat(ade): the command palette finds projects | `8d231144e0` |
| [#3230](https://github.com/iii-hq/workers/pull/3230) | feat(ade): the ways to add a project are found where projects are | `e03f6ebe29` |
| [#3231](https://github.com/iii-hq/workers/pull/3231) | fix(ade): a file an undo brings back into a draft is stored again | `ca1ede9f80` |
| [#3232](https://github.com/iii-hq/workers/pull/3232) | fix(ade): an open tooltip no longer uses up the Escape | `8e7bcf2d00` |
| [#3233](https://github.com/iii-hq/workers/pull/3233) | feat(ade): a folded message opens for the hit in it | `bc75275e8d` |
| [#3235](https://github.com/iii-hq/workers/pull/3235) | feat(ade): a page can tell which console window it is in | `711f5edd14` |
| [#3236](https://github.com/iii-hq/workers/pull/3236) | feat(ade): the @ menu finds names with spaces | `6180cb197e` |
| [#3237](https://github.com/iii-hq/workers/pull/3237) | feat(ade): a chat dragged from the list into a chat is mentioned there | `5d344f0036` |
| [#3238](https://github.com/iii-hq/workers/pull/3238) | feat(ade): a setting whether the files of a pull request start folded | `7dfcc99113` |
| [#3239](https://github.com/iii-hq/workers/pull/3239) | feat(ade): #123, @name and a commit are links on the pull requests pages | `f5544af51c` |
| [#3240](https://github.com/iii-hq/workers/pull/3240) | feat(ade): the order of comments on a pull request is remembered | `59c3600744` |
| [#3241](https://github.com/iii-hq/workers/pull/3241) | feat(ade): what is attached to a pull request has a tab | `6e94a6a0e5` |
| [#3249](https://github.com/iii-hq/workers/pull/3249) | feat(ade,cron): an agent's reminders stand beside the chat's schedules | `ee36bd3bba` |
| [#3250](https://github.com/iii-hq/workers/pull/3250) | fix(ade): a message just sent keeps its bubble | `8abeb4227b` |
| [#3251](https://github.com/iii-hq/workers/pull/3251) | feat(ade): work without an answer yet folds as "so far" | `5867ad6a6a` |
| [#3252](https://github.com/iii-hq/workers/pull/3252) | feat(ade): an update that a newer answer replaces folds away | `9f1442480f` |
| [#3254](https://github.com/iii-hq/workers/pull/3254) | feat(ade, harness): a sub-agent's chat says where to write, and a card says who asks | `4dc5c400e9` |
| [#3255](https://github.com/iii-hq/workers/pull/3255) | feat: a project shows the icon from its repository, or letters | `fe3d36b7ef` |
| [#3259](https://github.com/iii-hq/workers/pull/3259) | feat(ade): the model's button says the level by its name, and the picker says who serves it | `0b23ad2fd5` |
| [#3269](https://github.com/iii-hq/workers/pull/3269) | feat(ade): a default merge method, for all projects or for one | `2b75466d25` |
| [#3276](https://github.com/iii-hq/workers/pull/3276) | feat(ade): a table in a reply can be copied | `b2aafa48d8` |
| [#3279](https://github.com/iii-hq/workers/pull/3279) | feat(ade): a folded heading says what waits inside, and its name has the whole line | `8c668407f0` |
| [#3282](https://github.com/iii-hq/workers/pull/3282) | feat(ade): the code of a pull request without its tests, and source first | `f5b4e9b965` |
| [#3283](https://github.com/iii-hq/workers/pull/3283) | feat(ade): a sentence that means a skill gets an offer | `caaf6e3bff` |
| [#3284](https://github.com/iii-hq/workers/pull/3284) | fix(ade): a chat whose folder is gone stays where it is | `16003621b0` |
| [#3285](https://github.com/iii-hq/workers/pull/3285) | fix(ade): the chat doesn't jump on an iPhone when the finger lifts | `23740ac2a0` |
| [#3294](https://github.com/iii-hq/workers/pull/3294) | feat(ade): your own CSS, for the text of the chat on this device | `77c5f33c2d` |
| [#3296](https://github.com/iii-hq/workers/pull/3296) | fix(ade): Arabic and Hebrew in a message read from the right | `d7ec096c6b` |
| [#3297](https://github.com/iii-hq/workers/pull/3297) | feat(ade): one side panel width in every chat, for whoever wants it | `ed341c1943` |
| [#3300](https://github.com/iii-hq/workers/pull/3300) | feat(ade): Cmd+Enter in a chat sends and goes to the next one | `a7e36700f6` |
| [#3302](https://github.com/iii-hq/workers/pull/3302) | refactor(ade): the error card and the web request card use the shared parts, and long headers can be read | `befaadda74` |
| [#3303](https://github.com/iii-hq/workers/pull/3303) | feat(ade): the effort beside the model as a word or as bars | `48b0b4ac07` |
| [#3304](https://github.com/iii-hq/workers/pull/3304) | feat(ade): a picture of your own behind the messages | `66b129428c` |
| [#3305](https://github.com/iii-hq/workers/pull/3305) | feat(ade): formulas in replies, for a device that turns them on | `c2a1e63ef6` |
| [#3306](https://github.com/iii-hq/workers/pull/3306) | feat(ade): a card shows how a new chat's worktree is set up | `b6ac4a1d8e` |
| [#3309](https://github.com/iii-hq/workers/pull/3309) | feat(ade): agent credits are taken out of what a merge writes | `76e4a857ee` |
| [#3311](https://github.com/iii-hq/workers/pull/3311) | feat(ade): a new chat says which pull requests wait for you | `ac3ddb4303` |
| [#3312](https://github.com/iii-hq/workers/pull/3312) | feat(ade): a new chat suggests what iii can do for you | `868d709e79` |
| [#3319](https://github.com/iii-hq/workers/pull/3319) | perf(traces-ui): the traces strip rests while nothing moves | `014b4aa08c` |
| [#3320](https://github.com/iii-hq/workers/pull/3320) | feat(ade): a marked part of a chat is copied as Markdown | `34b30597c2` |
| [#3325](https://github.com/iii-hq/workers/pull/3325) | feat(ade): ask an agent to arrange the chat rows, and undo it | `b3d6541365` |
| [#3327](https://github.com/iii-hq/workers/pull/3327) | fix(ade): a table, document or notebook named in a reply opens | `b5c75bdf9e` |
| [#3329](https://github.com/iii-hq/workers/pull/3329) | feat(ade): the copy button of your own message stands under the bubble | `048ce3250a` |
| [#3330](https://github.com/iii-hq/workers/pull/3330) | feat(ade): a chat dragged from the list is mentioned in the rich composer too | `e26f0365f6` |
| [#3331](https://github.com/iii-hq/workers/pull/3331) | refactor(ade): the folder browser and the memory chip use the shared parts as they are | `cbad897250` |
| [#3335](https://github.com/iii-hq/workers/pull/3335) | feat(ade): a notice in the header while the machine runs out | `644734929b` |
| [#3336](https://github.com/iii-hq/workers/pull/3336) | feat(ade): share into the console from an Android phone | `a9d45618c9` |
| [#3337](https://github.com/iii-hq/workers/pull/3337) | feat(system): the machine's processor, memory and disk in a chat's side panel | `828057924f` |
| [#3338](https://github.com/iii-hq/workers/pull/3338) | feat(ade): add a secret to a message on purpose | `c0e99defd2` |
| [#3340](https://github.com/iii-hq/workers/pull/3340) | fix(ade): on a phone, an address opens its page in front | `3d5598ca3d` |
| [#3344](https://github.com/iii-hq/workers/pull/3344) | feat(ade): a chat whose worktree was cleaned up gets it back | `49f7959864` |
| [#3348](https://github.com/iii-hq/workers/pull/3348) | feat(ade): drag a chat onto another project, and search where to move it | `0f9b76657b` |
| [#3351](https://github.com/iii-hq/workers/pull/3351) | feat(ade): a double click marks a whole piece of inline code | `b5c086a6c9` |
| [#3353](https://github.com/iii-hq/workers/pull/3353) | feat(ade): a schedule's name on its message opens it | `d3a1661032` |
| [#3358](https://github.com/iii-hq/workers/pull/3358) | fix(ade): an Enter right after a reply is no longer dropped | `15cf659916` |
| [#3359](https://github.com/iii-hq/workers/pull/3359) | feat(ade): what is read is the same on every device | `9224a4ae39` |
| [#3364](https://github.com/iii-hq/workers/pull/3364) | docs(ade): only the engine's environment turns telemetry off | `6506ad3805` |
| [#3366](https://github.com/iii-hq/workers/pull/3366) | feat(ade): phrases light up in /goal and the agent's own commands | `8053840f95` |
| [#3367](https://github.com/iii-hq/workers/pull/3367) | feat(ade): the rich text composer's @ menu finds names with spaces | `5618eca418` |
| [#3368](https://github.com/iii-hq/workers/pull/3368) | feat(ade): a person's own permission lists in Settings | `5ca360b148` |
| [#3371](https://github.com/iii-hq/workers/pull/3371) | fix(ade): a file sent while it is still being stored is stored once | `de640ee230` |
| [#3372](https://github.com/iii-hq/workers/pull/3372) | feat(ade): Traces comes back the way it was left, per chat | `98b8f34040` |
| [#3377](https://github.com/iii-hq/workers/pull/3377) | fix(ade): a finished call keeps its row when a later one has the same id | `671f7d42d8` |
| [#3381](https://github.com/iii-hq/workers/pull/3381) | feat(ade): a project switches skills and MCP servers on or off for itself | `b1247ea698` |
| [#3382](https://github.com/iii-hq/workers/pull/3382) | feat(ade): swipe a chat in the list to archive, snooze or pin it | `9671654a98` |
| [#3383](https://github.com/iii-hq/workers/pull/3383) | feat(ade): a new chat in this project, or without one, with one key | `8f1d8dd079` |
| [#3385](https://github.com/iii-hq/workers/pull/3385) | fix(ade): a folder dropped on a chat says that it can't be attached | `9c69acc003` |
| [#3387](https://github.com/iii-hq/workers/pull/3387) | feat(harness, ade): the page names the agents that don't go by the switches | `fb4f1e0b81` |
| [#3393](https://github.com/iii-hq/workers/pull/3393) | feat(ade): the boxes of a pull request and an issue can have a text written | `a58e37cd25` |
| [#3394](https://github.com/iii-hq/workers/pull/3394) | fix(ade): the times of a hidden Traces tab don't show through | `2e434a1f21` |
| [#3398](https://github.com/iii-hq/workers/pull/3398) | feat(ade): the palette's search finds archived chats | `1518d2e4f3` |
| [#3399](https://github.com/iii-hq/workers/pull/3399) | refactor(ade): the sidebar of the Workers page uses the page's own search box | `ab47a16815` |
| [#3401](https://github.com/iii-hq/workers/pull/3401) | fix(ade): many rows at once show no empty frame, and a jump lands on its approval | `77bc919c32` |
| [#3402](https://github.com/iii-hq/workers/pull/3402) | fix(ade): a question for approval stands at its own call | `853d609c53` |
| [#3405](https://github.com/iii-hq/workers/pull/3405) | feat(ade): a skill that is off leaves the / menu, and its full name brings it once | `6446fdf358` |
| [#3411](https://github.com/iii-hq/workers/pull/3411) | feat(harness, ade): edit a waiting message beside a draft, and lose neither | `6c0c1cc683` |
| [#3412](https://github.com/iii-hq/workers/pull/3412) | fix(ade): long paths in seven more tool cards can be read, and the cards use the shared parts | `3d6d6b570b` |
| [#3414](https://github.com/iii-hq/workers/pull/3414) | test(ade): the side chat test holds its reads back until it has sent | `d3e70ee865` |
| [#3415](https://github.com/iii-hq/workers/pull/3415) | feat(ade): an agent's open asks the page whose it is | `ce70fba9c6` |
| [#3416](https://github.com/iii-hq/workers/pull/3416) | feat(ade): waiting messages stand at the end of the chat, in full | `9c7ba01fbd` |
| [#3417](https://github.com/iii-hq/workers/pull/3417) | fix(ade): the rich composer says that a folder can't be attached, too | `735b710ec0` |
| [#3421](https://github.com/iii-hq/workers/pull/3421) | feat(ade): a file link in a chat can open in a window over the chat | `18a66e307a` |
| [#3430](https://github.com/iii-hq/workers/pull/3430) | feat(ade): name a folder outside the project in a message | `3345ff83e2` |
| [#3433](https://github.com/iii-hq/workers/pull/3433) | feat(ade): a call the harness asks about can be answered in the chat | `813f0d609c` |
| [#3435](https://github.com/iii-hq/workers/pull/3435) | feat(ade): the chat you were in is there to read at once after a reload | `4b64734b1f` |
| [#3444](https://github.com/iii-hq/workers/pull/3444) | feat(ade): a finished chat can be settled, and settled chats fold away | `aa5b202ab1` |
| [#3445](https://github.com/iii-hq/workers/pull/3445) | refactor(ade): sixteen small places use the shared parts as they are | `c4e0f389ac` |
| [#3447](https://github.com/iii-hq/workers/pull/3447) | feat(ade): a file link in a chat has a menu with Download | `e8366d8965` |
| [#3449](https://github.com/iii-hq/workers/pull/3449) | feat(ade): a link to a pull request of the chat shows its checks | `9715579d18` |
| [#3450](https://github.com/iii-hq/workers/pull/3450) | feat(ade): a model's word for more effort shows in the message box | `d1884e5010` |
| [#3451](https://github.com/iii-hq/workers/pull/3451) | feat(ade): a link to a picture opens it over the chat | `c8e21210e2` |
| [#3453](https://github.com/iii-hq/workers/pull/3453) | feat(ade): whose account pays and which mode an agent needs stands above the first message | `ceed69f520` |
| [#3456](https://github.com/iii-hq/workers/pull/3456) | test(writing): the item pages' texts are among the weekly cases | `a995117ad0` |
| [#3460](https://github.com/iii-hq/workers/pull/3460) | feat(ade): Settings say what your hooks do in each harness | `6170b05990` |
| [#3464](https://github.com/iii-hq/workers/pull/3464) | feat(ade): a text file of any kind can be attached | `250a38baee` |
| [#3466](https://github.com/iii-hq/workers/pull/3466) | fix(ade): a draft from another browser is there when its chat is opened | `0aec751008` |
| [#3468](https://github.com/iii-hq/workers/pull/3468) | feat(ade): "or start without a project" shows its key, and leaves the project | `34ef23412c` |
| [#3474](https://github.com/iii-hq/workers/pull/3474) | feat(ade): what agents and programs send reaches the person in the console | `4c88ff9abc` |
| [#3479](https://github.com/iii-hq/workers/pull/3479) | feat(ade): find your secrets with $ in the rich text composer | `96270e7517` |
| [#3481](https://github.com/iii-hq/workers/pull/3481) | perf(ade): the relay holds no small message back | `72223af2e6` |
| [#3482](https://github.com/iii-hq/workers/pull/3482) | perf(ade): the dots of a chat at work only fade | `57b7120811` |
| [#3486](https://github.com/iii-hq/workers/pull/3486) | fix(ade): a page behind another one in its column paints nothing | `81a1f50cfa` |
| [#3488](https://github.com/iii-hq/workers/pull/3488) | feat(ade): a file link with a short path opens the file it means | `a316d527d5` |
| [#3494](https://github.com/iii-hq/workers/pull/3494) | fix(ade): a copy that fails says so | `e2d8f80baa` |
| [#3503](https://github.com/iii-hq/workers/pull/3503) | perf(ade): a long transcript is put together at once | `85abba2e12` |
| [#3512](https://github.com/iii-hq/workers/pull/3512) | feat(ade): a panel fills the workspace and goes back | `78713f245e` |
| [#3516](https://github.com/iii-hq/workers/pull/3516) | feat(ade): the keys a terminal needs, beside a phone's keyboard | `5406128006` |
| [#3525](https://github.com/iii-hq/workers/pull/3525) | feat(ade): a picture opened from a chat goes into the message with one click | `e535c693c3` |
| [#3526](https://github.com/iii-hq/workers/pull/3526) | feat(ade): "Add project" clones with the connected GitHub account | `5373dee8ca` |
| [#3527](https://github.com/iii-hq/workers/pull/3527) | feat(ade): with two chats side by side, a panel says whose it is | `0a9420a5cf` |
| [#3528](https://github.com/iii-hq/workers/pull/3528) | feat(ade, ide): a file added to a message again replaces its older copy | `8c199acefe` |
| [#3529](https://github.com/iii-hq/workers/pull/3529) | feat(ade, ide): a file link opens what the chat changed in the file | `e65f6c9a45` |
| [#3531](https://github.com/iii-hq/workers/pull/3531) | feat(claude-code,pi): the pages draw on the console's shared terminal | `05b5cc4260` |
| [#3532](https://github.com/iii-hq/workers/pull/3532) | feat(ade): a chat that waits for its provider doesn't look failed in the list | `14c58c9091` |
| [#3534](https://github.com/iii-hq/workers/pull/3534) | feat(ade): the sign-in window draws on the shared terminal | `6800c2b824` |
| [#3535](https://github.com/iii-hq/workers/pull/3535) | feat(ade): a file link also looks where the agent worked | `d355d43037` |
| [#3542](https://github.com/iii-hq/workers/pull/3542) | fix(ade): running times are right on a device whose clock is off | `67cec635c1` |
| [#3543](https://github.com/iii-hq/workers/pull/3543) | feat(ade): several files fit a link, and a menu lets you choose | `cbd505915b` |
| [#3544](https://github.com/iii-hq/workers/pull/3544) | feat(ade): an agent opens its chat's Traces with a filter | `7d3577f65e` |
| [#3546](https://github.com/iii-hq/workers/pull/3546) | fix(ade): a reload no longer loses what you were sending or changing | `c77f23de83` |
| [#3548](https://github.com/iii-hq/workers/pull/3548) | A page opens without reading the engine's whole function list | `95627f274d` |
| [#3550](https://github.com/iii-hq/workers/pull/3550) | CI fails when an open chat receives more than it has to | `37103af5c2` |
| [#3557](https://github.com/iii-hq/workers/pull/3557) | feat(ade): a chat that will settle by itself says when | `494e51b61b` |
| [#3558](https://github.com/iii-hq/workers/pull/3558) | fix(ade): a text button is readable in the dark theme | `8c1abe14bb` |
| [#3561](https://github.com/iii-hq/workers/pull/3561) | feat(ade): "Scroll to end" in a chat you have scrolled up | `1d3a0fa299` |
| [#3565](https://github.com/iii-hq/workers/pull/3565) | fix(ade): the chat list hides no single chat behind "1 more" | `22ff2c4488` |
| [#3570](https://github.com/iii-hq/workers/pull/3570) | fix(ade): floating pictures leave an open list on a phone to itself | `94fa190f91` |
| [#3571](https://github.com/iii-hq/workers/pull/3571) | feat(ade): a model's name in the picker has the row to itself | `222112605d` |
| [#3572](https://github.com/iii-hq/workers/pull/3572) | fix(ade): a click in the chat list opens the chat you aimed at | `738b50c6ec` |
| [#3573](https://github.com/iii-hq/workers/pull/3573) | feat(ade): pinned chats are the same on every device | `b2faaa6114` |
| [#3581](https://github.com/iii-hq/workers/pull/3581) | fix(ade): a stray click beside a dialog no longer throws away what you typed | `7fdd906eb6` |
| [#3582](https://github.com/iii-hq/workers/pull/3582) | feat(ade): the code of a pull request comes back at the line you left | `cc840bbbd0` |
| [#3583](https://github.com/iii-hq/workers/pull/3583) | feat(ade): line breaks, raised numbers and parts that fold in a reply | `d0fd0ba65b` |
| [#3589](https://github.com/iii-hq/workers/pull/3589) | feat(ade): a failed check's log opens beside the pull request, and one check runs again | `bf7963a3ed` |
| [#3592](https://github.com/iii-hq/workers/pull/3592) | fix(ade): a link that leads nowhere is text | `d7a1bdd719` |
| [#3596](https://github.com/iii-hq/workers/pull/3596) | fix(ade): pasted text that ends in /word opens no menu | `5be59d0c27` |
| [#3604](https://github.com/iii-hq/workers/pull/3604) | feat(ade): "Steer" above a message that joined the running turn | `3e52d8eb4f` |
| [#3605](https://github.com/iii-hq/workers/pull/3605) | fix(ade): a diff pasted into the message box is sent as it was pasted | `434d45d757` |
| [#3608](https://github.com/iii-hq/workers/pull/3608) | feat(ade): a pull request's row shows its branch, and a search counts every word it shows | `44246c42bf` |
| [#3609](https://github.com/iii-hq/workers/pull/3609) | feat(ade): you say which workers' pages the ADE loads | `f657cb3798` |
| [#3612](https://github.com/iii-hq/workers/pull/3612) | feat(ade): the top left and the tab's icon say which build runs | `11f3ac835e` |
| [#3622](https://github.com/iii-hq/workers/pull/3622) | feat(ade): a voice memo in a message can be played, and the agent gets its words | `aac549dc88` |
| [#3624](https://github.com/iii-hq/workers/pull/3624) | feat(ade): your own keyboard shortcuts | `8492bf6e39` |
| [#3650](https://github.com/iii-hq/workers/pull/3650) | feat(ade): drag a tab to another pane, or split and stack panes with it | a part: tabs that can be dragged and stacked |

## harness (118)

| Pull request | What | At |
|---|---|---|
| [#2664](https://github.com/iii-hq/workers/pull/2664) | feat(harness): pull requests, issues and tickets are linked to a chat | `1b2238be6f` |
| [#2684](https://github.com/iii-hq/workers/pull/2684) | feat(harness,ade,harness-tui): a small model names every chat, once | `9f3559b179` |
| [#2697](https://github.com/iii-hq/workers/pull/2697) | feat(harness): a project says whether new chats get a worktree, and holds its scripts | `b5126f8be9` |
| [#2698](https://github.com/iii-hq/workers/pull/2698) | feat(harness,ade): the pre-turn hook reads the prompt, and its refusal says so | `0d0e275528` |
| [#2699](https://github.com/iii-hq/workers/pull/2699) | feat(harness, ade): what you queued waits after a restart instead of sending itself | `243fd0c279` |
| [#2708](https://github.com/iii-hq/workers/pull/2708) | fix(harness): a question card without a stored entry is answered once | `35c55e1488` |
| [#2728](https://github.com/iii-hq/workers/pull/2728) | feat(harness, ade): Stop leaves your queued messages in the queue, paused | `c9725f06fc` |
| [#2729](https://github.com/iii-hq/workers/pull/2729) | feat(harness, session-manager): a message remembers which chat sent it | `88b9409455` |
| [#2730](https://github.com/iii-hq/workers/pull/2730) | feat(harness): a run remembers which chat stopped it | `31b744b006` |
| [#2731](https://github.com/iii-hq/workers/pull/2731) | feat(harness): the agent is told that another chat wrote to it | `6109937db4` |
| [#2733](https://github.com/iii-hq/workers/pull/2733) | feat(harness): a key ties another harness's agent to its chat | `fc04abff85` |
| [#2744](https://github.com/iii-hq/workers/pull/2744) | feat(harness): hooks before the agent adds or completes a task | `6c228cfdf4` |
| [#2745](https://github.com/iii-hq/workers/pull/2745) | feat(harness,ade): a hook before a compaction stops it or says what it keeps | `c230ce807c` |
| [#2746](https://github.com/iii-hq/workers/pull/2746) | feat(harness, provider-claude-code): an option of a question can show a preview | `b8f29131af` |
| [#2748](https://github.com/iii-hq/workers/pull/2748) | feat(harness,session-manager): a conversation says who started it | `78a1a69118` |
| [#2749](https://github.com/iii-hq/workers/pull/2749) | feat(cron): a saved schedule starts an agent of any harness | `53717872eb` |
| [#2753](https://github.com/iii-hq/workers/pull/2753) | feat(harness): a question can leave the agent working | `7706f144ac` |
| [#2754](https://github.com/iii-hq/workers/pull/2754) | feat(harness, provider-claude-code): an answer can carry files | `d6e191ea5e` |
| [#2762](https://github.com/iii-hq/workers/pull/2762) | feat(harness,ade): a hook after a batch of calls | `9e838ef4bf` |
| [#2774](https://github.com/iii-hq/workers/pull/2774) | feat(harness): harness::ask::list says how many entries it could not read | `9aa5ae7380` |
| [#2790](https://github.com/iii-hq/workers/pull/2790) | feat(harness, provider-claude-code): every stop keeps what waits in the queue | `d906b97ce3` |
| [#2793](https://github.com/iii-hq/workers/pull/2793) | fix(harness): a send no longer asks the engine for its function list | `b93d956a85` |
| [#2794](https://github.com/iii-hq/workers/pull/2794) | feat(harness): linked items show how they stand now | `3769969fb9` |
| [#2797](https://github.com/iii-hq/workers/pull/2797) | feat(harness): a pull request the agent opens is linked to its chat | `3b87990dca` |
| [#2803](https://github.com/iii-hq/workers/pull/2803) | feat(harness): the pull requests of a chat's branch are linked to it | `0e3da38d03` |
| [#2850](https://github.com/iii-hq/workers/pull/2850) | fix(harness): Stop answers at once, whatever the turn waits for | `ae2d114b52` |
| [#2857](https://github.com/iii-hq/workers/pull/2857) | feat(harness): a sub-agent can have a git worktree of its own | `034dec0540` |
| [#2923](https://github.com/iii-hq/workers/pull/2923) | feat(harness): old worktrees go by themselves, when the person wants that | `e32b182e58` |
| [#2926](https://github.com/iii-hq/workers/pull/2926) | feat(harness): the model, effort and options a new chat starts with | `08f2647913` |
| [#2929](https://github.com/iii-hq/workers/pull/2929) | feat(harness): messages and chats name the worker or the agent behind them | `f0a18b948d` |
| [#2930](https://github.com/iii-hq/workers/pull/2930) | feat(harness): the pre-call hook says which chat started this one | `50dc1d42e0` |
| [#2934](https://github.com/iii-hq/workers/pull/2934) | fix(harness, acp-client): side chats work in every agent's conversation | `6bf0517684` |
| [#2937](https://github.com/iii-hq/workers/pull/2937) | feat(harness): a project from a repository's address, or from nothing | `49dbb7a885` |
| [#2946](https://github.com/iii-hq/workers/pull/2946) | feat(harness): the harness decides once what the person is told, and where | `366abe6a61` |
| [#2947](https://github.com/iii-hq/workers/pull/2947) | feat(harness): what the person is told can go to a phone | `9ca7dbf7ea` |
| [#2953](https://github.com/iii-hq/workers/pull/2953) | fix(harness): what another chat sent is not listed as the person's | `7792a4e99d` |
| [#2956](https://github.com/iii-hq/workers/pull/2956) | fix(harness): a question card of a later harness can be closed | `4862f7ef20` |
| [#2966](https://github.com/iii-hq/workers/pull/2966) | feat(harness): archiving a conversation pauses the observers that notify it | `101b668f4c` |
| [#2969](https://github.com/iii-hq/workers/pull/2969) | feat(harness): a hook before a sub-agent starts, and its parent at the end | `1adfe1acc7` |
| [#2970](https://github.com/iii-hq/workers/pull/2970) | feat(harness): a hook at a session's start | `7ce64b9122` |
| [#2973](https://github.com/iii-hq/workers/pull/2973) | feat(harness): hooks before and after a model switch | `97a237a017` |
| [#2980](https://github.com/iii-hq/workers/pull/2980) | feat(harness, session-manager): fork a chat into a chat of its own | `e24e70bdd4` |
| [#2983](https://github.com/iii-hq/workers/pull/2983) | feat(harness): a chat at its usage limit carries on by itself | `30f368cc25` |
| [#2992](https://github.com/iii-hq/workers/pull/2992) | feat(harness,session-manager,ade): a chat's title can be written again | `6236b347ba` |
| [#2994](https://github.com/iii-hq/workers/pull/2994) | feat(harness, ide, provider-claude-code): one list of what a chat waits for | `700e74c412` |
| [#2996](https://github.com/iii-hq/workers/pull/2996) | feat(harness,provider-claude-code): /clear starts a fresh session | `9e56bc8307` |
| [#3012](https://github.com/iii-hq/workers/pull/3012) | test(harness): a side chat with a real ACP worker, end to end | `1b0eeeb754` |
| [#3016](https://github.com/iii-hq/workers/pull/3016) | fix(harness): the turn loop leaves room on the stack in a debug build | `79363fc067` |
| [#3018](https://github.com/iii-hq/workers/pull/3018) | test(harness): a forked chat goes on, end to end | `3dc6fe78d5` |
| [#3020](https://github.com/iii-hq/workers/pull/3020) | feat(ade): fork a chat from any reply | `d7d26d69ff` |
| [#3026](https://github.com/iii-hq/workers/pull/3026) | test(harness): real-engine scenarios for the sub-agent and the batch hook | `b15821ff6f` |
| [#3030](https://github.com/iii-hq/workers/pull/3030) | feat(harness): the queue waits along at a usage limit, and goes on after the answer | `80cdf325e1` |
| [#3033](https://github.com/iii-hq/workers/pull/3033) | feat(harness): /goal keeps the agent going until it is met | `e838befdd6` |
| [#3034](https://github.com/iii-hq/workers/pull/3034) | feat(harness): what the person might write next in an open chat | `699ce0dc59` |
| [#3041](https://github.com/iii-hq/workers/pull/3041) | feat(harness): name a model or a project in a chat with @ | `45fdfc808c` |
| [#3062](https://github.com/iii-hq/workers/pull/3062) | feat(harness): a private card for a secret | `5af8e03fa6` |
| [#3073](https://github.com/iii-hq/workers/pull/3073) | feat(acp-client): a failed turn can be tried again | `7df7b72961` |
| [#3080](https://github.com/iii-hq/workers/pull/3080) | fix(harness): a finished answer is kept while the session store is away | `f86a01b5cf` |
| [#3094](https://github.com/iii-hq/workers/pull/3094) | feat(harness): an agent can say what only the person can do | `5490162f3e` |
| [#3111](https://github.com/iii-hq/workers/pull/3111) | fix(harness): a picture the provider refuses is left out, and the chat goes on | `cfe5a6ba0c` |
| [#3187](https://github.com/iii-hq/workers/pull/3187) | feat(harness): a chat without a project gets a folder of its own | `c53ce819a7` |
| [#3194](https://github.com/iii-hq/workers/pull/3194) | fix(harness): why an answer failed stays out of the next request | `539a74f369` |
| [#3205](https://github.com/iii-hq/workers/pull/3205) | feat(harness, session-manager, ade): "Edit from here" takes a chat back to one of your messages | `b9439bc108` |
| [#3207](https://github.com/iii-hq/workers/pull/3207) | feat(harness, ade): choose whether a message joins the running turn, and send a waiting one now | `94bdb0a4f8` |
| [#3213](https://github.com/iii-hq/workers/pull/3213) | feat(harness): on-pre-call hooks can cover other harnesses' chats | `4d59e23d09` |
| [#3215](https://github.com/iii-hq/workers/pull/3215) | feat(harness): an agent can show a message in full while its turn runs | `a6f255df96` |
| [#3222](https://github.com/iii-hq/workers/pull/3222) | feat(harness): hooks for a turn that failed and a call that was refused | `48e8e51f55` |
| [#3242](https://github.com/iii-hq/workers/pull/3242) | feat(harness): the person is asked after 60 sub-agents in a day | `da05e07d53` |
| [#3243](https://github.com/iii-hq/workers/pull/3243) | feat(harness): an agent hears that its sub-agent was stopped, and gets a late report | `cef1dbe5ad` |
| [#3247](https://github.com/iii-hq/workers/pull/3247) | feat(harness,ade): the summary of a long chat can be written in the background | `64a68f72b3` |
| [#3260](https://github.com/iii-hq/workers/pull/3260) | feat(harness): the hook list names the events other workers announce | `6f048c0515` |
| [#3261](https://github.com/iii-hq/workers/pull/3261) | feat(harness): a hook before a slash command | `9945ded3e8` |
| [#3263](https://github.com/iii-hq/workers/pull/3263) | feat(harness): a hook after a conversation moved to another folder | `e3ce70ff09` |
| [#3264](https://github.com/iii-hq/workers/pull/3264) | feat(harness,context-manager): the compaction hook is asked inside a turn too | `b19a4965ad` |
| [#3265](https://github.com/iii-hq/workers/pull/3265) | feat(harness): a hook that sets a folder up once | `1ca2ff1a79` |
| [#3266](https://github.com/iii-hq/workers/pull/3266) | feat(harness,ade): a hook decides what is shown of a reply | `5d733c5ed9` |
| [#3270](https://github.com/iii-hq/workers/pull/3270) | test(harness): a switch of accounts comes after the sign-in it belongs to | `c6a887cd06` |
| [#3275](https://github.com/iii-hq/workers/pull/3275) | feat(harness, ade): the agent knows which day it is | `431917ab8c` |
| [#3277](https://github.com/iii-hq/workers/pull/3277) | feat(harness): a notice says when only the person can do it | `d27fdb6242` |
| [#3278](https://github.com/iii-hq/workers/pull/3278) | fix(harness): a new worker's functions are there at once | `cce883cde3` |
| [#3293](https://github.com/iii-hq/workers/pull/3293) | feat(harness): skills and MCP servers on or off, per project | `bffb650ab2` |
| [#3307](https://github.com/iii-hq/workers/pull/3307) | feat(ade): switch skills and MCP servers off in the settings | `394355d7ef` |
| [#3339](https://github.com/iii-hq/workers/pull/3339) | feat(harness,session-manager,ade): an agent knows which device a message was written on | `508a8648e1` |
| [#3342](https://github.com/iii-hq/workers/pull/3342) | feat(harness): ask whether a chat would run into its usage limit | `61323e622a` |
| [#3349](https://github.com/iii-hq/workers/pull/3349) | fix(harness): a held call that uses an id again shows its card | `f6b214dab5` |
| [#3356](https://github.com/iii-hq/workers/pull/3356) | feat(cron): a schedule waits while its model is at its limit, then runs once | `141d89d28e` |
| [#3370](https://github.com/iii-hq/workers/pull/3370) | fix(harness): a local model's path stays out of the usage reports | `5899dce12e` |
| [#3375](https://github.com/iii-hq/workers/pull/3375) | feat(harness): the background summary reads the chat from the provider's cache | `d166721437` |
| [#3403](https://github.com/iii-hq/workers/pull/3403) | feat(harness, acp-client): a fork can go on in a copy of the agent's own session | `f13727f5bd` |
| [#3404](https://github.com/iii-hq/workers/pull/3404) | perf(harness): a step that asks Memory reads a compacted chat from its last summary | `1258a471c5` |
| [#3410](https://github.com/iii-hq/workers/pull/3410) | fix(harness): a side chat reads a notification as one, not as the person's words | `30d5a54d8f` |
| [#3413](https://github.com/iii-hq/workers/pull/3413) | fix(harness): a stop reaches a sub-agent that is just starting | `6471bf1cba` |
| [#3420](https://github.com/iii-hq/workers/pull/3420) | feat(harness,ade): a picture of the app an MCP tool brings | `b35108c956` |
| [#3424](https://github.com/iii-hq/workers/pull/3424) | feat(harness): a standing rule keeps the user's own words | `a43d3d571a` |
| [#3425](https://github.com/iii-hq/workers/pull/3425) | feat(ade): the device of a message stands in the row under its bubble | `c36d561b63` |
| [#3429](https://github.com/iii-hq/workers/pull/3429) | test(harness): a hook refuses a call another harness's agent wants to make | `c4dca687b8` |
| [#3431](https://github.com/iii-hq/workers/pull/3431) | feat(harness): an observer can collect what comes too fast | `a39f489768` |
| [#3439](https://github.com/iii-hq/workers/pull/3439) | feat(harness): a hook can tell another harness's agent something with a message | `019bbc2b10` |
| [#3454](https://github.com/iii-hq/workers/pull/3454) | test(harness): a schedule waits for its limit, with the real cron and harness | `e815bff8ae` |
| [#3459](https://github.com/iii-hq/workers/pull/3459) | feat(harness, provider-claude-code, ade): a message says whether the agent has read it | `11308ce277` |
| [#3465](https://github.com/iii-hq/workers/pull/3465) | feat(harness): harness::status can say what a turn answered | `272a907296` |
| [#3470](https://github.com/iii-hq/workers/pull/3470) | feat(harness,ade): the summary of a quiet chat is written before its cache ends | `cf38de046a` |
| [#3472](https://github.com/iii-hq/workers/pull/3472) | feat(harness): the usage over a window also by day | `d637d26a7a` |
| [#3485](https://github.com/iii-hq/workers/pull/3485) | feat(harness): a message nobody sits in front of waits for its provider | `98f12e197b` |
| [#3490](https://github.com/iii-hq/workers/pull/3490) | feat(harness): a schedule compacts a long chat that went cold | `d5d63fb3c8` |
| [#3496](https://github.com/iii-hq/workers/pull/3496) | feat(harness): an agent can say that its own conversation is done, also once something happens | `faeb2825de` |
| [#3505](https://github.com/iii-hq/workers/pull/3505) | fix(harness): a message the agent may already have does not go out twice | `248c85d89a` |
| [#3506](https://github.com/iii-hq/workers/pull/3506) | feat(harness, ide, ade): the person enters a secret for a command that failed without one | `8cf8290645` |
| [#3514](https://github.com/iii-hq/workers/pull/3514) | fix(harness): a chat no longer says that it tries again after the harness went down | `68e9cab9cf` |
| [#3517](https://github.com/iii-hq/workers/pull/3517) | test(harness): a scheduled run waits for a sign-in, with the real cron and harness | `16c068875a` |
| [#3522](https://github.com/iii-hq/workers/pull/3522) | feat(harness): a project remembers the account its repository was cloned with | `da73148fcd` |
| [#3538](https://github.com/iii-hq/workers/pull/3538) | feat(harness, ade): /compact waits its turn in the queue | `ee434ffd2b` |
| [#3549](https://github.com/iii-hq/workers/pull/3549) | feat(harness): an agent's call to a tool for its app's page only is refused | `e29646adb0` |
| [#3562](https://github.com/iii-hq/workers/pull/3562) | fix(harness): the person's last message goes along when a chat moves to another agent | `91428515f0` |
| [#3575](https://github.com/iii-hq/workers/pull/3575) | feat(harness): a chat at its usage limit looks again as soon as there is room | `a732369df6` |
| [#3588](https://github.com/iii-hq/workers/pull/3588) | feat(harness,ade): the question before an update names the chats it interrupts | `974ca0db46` |
| [#3597](https://github.com/iii-hq/workers/pull/3597) | fix(harness): deleting a chat ends the commands its agent left running | `98415bedf0` |
| [#3602](https://github.com/iii-hq/workers/pull/3602) | feat(harness,provider-claude-code): a full Claude Code chat goes on by itself | `dfbc64e16f` |

## ide (56)

| Pull request | What | At |
|---|---|---|
| [#2695](https://github.com/iii-hq/workers/pull/2695) | feat(ide): the worker makes git worktrees, from the remote's newest commit | `6358b3faa7` |
| [#2734](https://github.com/iii-hq/workers/pull/2734) | feat(ide): a CSV or TSV file opens as a table | `e195e01b17` |
| [#2810](https://github.com/iii-hq/workers/pull/2810) | feat(ide): sound, video and font files open | `8860f84f32` |
| [#2815](https://github.com/iii-hq/workers/pull/2815) | feat(ide): a Jupyter notebook opens as a notebook | `843c05990e` |
| [#2828](https://github.com/iii-hq/workers/pull/2828) | feat(ide): Office files and e-books open as text | `2739c9c61a` |
| [#2851](https://github.com/iii-hq/workers/pull/2851) | feat(ide): a PDF opens in the browser's viewer | `25dd680975` |
| [#2881](https://github.com/iii-hq/workers/pull/2881) | feat(ide): a chat's terminals come back with it | `6df77c44ce` |
| [#2913](https://github.com/iii-hq/workers/pull/2913) | fix(ide): replayed output does not answer terminal queries a second time | `bc1d4b243c` |
| [#2921](https://github.com/iii-hq/workers/pull/2921) | feat(ide): a new worktree shares its files with a kept checkout | `570732efc9` |
| [#2922](https://github.com/iii-hq/workers/pull/2922) | feat(ide): the worker removes the worktrees it made, when nothing gets lost | `e7007a21c2` |
| [#2924](https://github.com/iii-hq/workers/pull/2924) | feat(ide): what a worktree costs in disk space is known before | `451271d0cf` |
| [#2925](https://github.com/iii-hq/workers/pull/2925) | feat(ide): the worker clones repositories in the background | `2fbcb4e504` |
| [#2933](https://github.com/iii-hq/workers/pull/2933) | test(ide): the test of moved and deleted trees waits for what it needs | `b6db36952e` |
| [#2935](https://github.com/iii-hq/workers/pull/2935) | fix(ide): a big deletion no longer hides the files a call writes after it | `41024ce806` |
| [#2936](https://github.com/iii-hq/workers/pull/2936) | feat(ide): the worker makes a new repository from a name | `6c8b4cfda0` |
| [#2943](https://github.com/iii-hq/workers/pull/2943) | feat(ide, harness): a chat's running servers, live, and Stop for the right one | `1e29ca3f0c` |
| [#2997](https://github.com/iii-hq/workers/pull/2997) | feat(ide, provider-claude-code): a background command that a restart ends or loses says so in its chat | `c6b401a1eb` |
| [#3051](https://github.com/iii-hq/workers/pull/3051) | feat(ide): a command can use a secret its caller isn't given | `29f4db00d4` |
| [#3065](https://github.com/iii-hq/workers/pull/3065) | feat(ide): env of shell::exec takes fewer variables | `82335f305d` |
| [#3104](https://github.com/iii-hq/workers/pull/3104) | fix(ide): shell::exec returns at its limit when a process can't be killed | `fda984407e` |
| [#3113](https://github.com/iii-hq/workers/pull/3113) | fix(ide): Source Control commits no conflict markers and can finish a merge | `fbb37dbf2c` |
| [#3123](https://github.com/iii-hq/workers/pull/3123) | fix(ide): rolling back one file no longer touches files its name matches | `ee8d6eba7d` |
| [#3134](https://github.com/iii-hq/workers/pull/3134) | fix(ide): a refused commit leaves the staging as it was | `f8cc8d8390` |
| [#3135](https://github.com/iii-hq/workers/pull/3135) | fix(ide): every way to revert a turn asks first | `c711698583` |
| [#3178](https://github.com/iii-hq/workers/pull/3178) | feat(ide): a worktree that was cleaned up can come back | `2016e8a14e` |
| [#3271](https://github.com/iii-hq/workers/pull/3271) | feat: more places for a project icon, and a picture dropped or pasted | `531a6493a7` |
| [#3272](https://github.com/iii-hq/workers/pull/3272) | feat(ade,ide): find text in the terminal | `812172a81d` |
| [#3287](https://github.com/iii-hq/workers/pull/3287) | feat(ide): Generate names branches and stashes, in the person's style | `09b8e2a461` |
| [#3301](https://github.com/iii-hq/workers/pull/3301) | feat(ide): the steps of a worktree that is being made, and a way to stop it | `5b1f71e28c` |
| [#3310](https://github.com/iii-hq/workers/pull/3310) | feat: a repository suggests its project's name, colour and icon | `391f925355` |
| [#3315](https://github.com/iii-hq/workers/pull/3315) | fix(ide): undoing a turn deletes no file that was there before | `5983e5ed86` |
| [#3322](https://github.com/iii-hq/workers/pull/3322) | fix(ide): background jobs end with a worker that is killed or crashes | `59260a02d7` |
| [#3326](https://github.com/iii-hq/workers/pull/3326) | feat(ide): a Mermaid file opens as its diagram | `32171baa8b` |
| [#3376](https://github.com/iii-hq/workers/pull/3376) | fix(ide): Generate only names protected files | `62ad62a74b` |
| [#3384](https://github.com/iii-hq/workers/pull/3384) | fix(ide): "Undo this turn" brings back links and permissions, and stays within the turn's files | `178083a8b2` |
| [#3395](https://github.com/iii-hq/workers/pull/3395) | test(ide): the fast checkout's tests can't skip themselves in CI | `c949e26a6a` |
| [#3397](https://github.com/iii-hq/workers/pull/3397) | feat(ade,ide): a file path in the terminal opens in the editor | `955dda72d9` |
| [#3422](https://github.com/iii-hq/workers/pull/3422) | feat(ide): a file can be downloaded | `8726a22fba` |
| [#3423](https://github.com/iii-hq/workers/pull/3423) | fix(ide): an open picture shows its new version | `672f6420ec` |
| [#3436](https://github.com/iii-hq/workers/pull/3436) | fix(ade, ide): a `~/` path in a chat opens from the home folder | `79cd85f5b6` |
| [#3438](https://github.com/iii-hq/workers/pull/3438) | refactor(ide): pages ask the worker for a repository's name and host | `2501e5551f` |
| [#3442](https://github.com/iii-hq/workers/pull/3442) | feat: a private repository is cloned with the connected GitHub account | `b9e06d9e04` |
| [#3480](https://github.com/iii-hq/workers/pull/3480) | feat(ide): removing a worktree names the files git ignores | `3f942b5ca1` |
| [#3497](https://github.com/iii-hq/workers/pull/3497) | fix(ide): removing a worktree names the changed files git was told to overlook | `3b4b5821cb` |
| [#3500](https://github.com/iii-hq/workers/pull/3500) | fix(ide): a terminal on a slow line keeps up, and Ctrl+C shows | `288201e060` |
| [#3515](https://github.com/iii-hq/workers/pull/3515) | feat(ide): Markdown can open as finished text | `bcf57ca865` |
| [#3523](https://github.com/iii-hq/workers/pull/3523) | feat(ide): the open file goes into the message with one click | `fb93b2b212` |
| [#3530](https://github.com/iii-hq/workers/pull/3530) | fix(ide): every way to undo a turn asks first | `aeb65156a1` |
| [#3537](https://github.com/iii-hq/workers/pull/3537) | fix(ide): a turn's list says when it isn't complete | `84fd76acfd` |
| [#3574](https://github.com/iii-hq/workers/pull/3574) | fix(ide): push sends a branch to one of its own name, not into the one it was made from | `440f320f17` |
| [#3584](https://github.com/iii-hq/workers/pull/3584) | fix(ide): changes and diffs keep up while an agent works | `43a4620357` |
| [#3593](https://github.com/iii-hq/workers/pull/3593) | fix(ide): the page asks git to answer in English, since it reads why git refused | `784bfc4828` |
| [#3607](https://github.com/iii-hq/workers/pull/3607) | fix(ide): no branch switch, merge or removal under another chat that is working there | `cbe3f7f260` |
| [#3610](https://github.com/iii-hq/workers/pull/3610) | fix(ide): a diff comes back at the line its tab was left at | `4259a7ca70` |
| [#3611](https://github.com/iii-hq/workers/pull/3611) | feat(ide): an event when a git worktree is made, moved or removed | `8f2d6d3227` |
| [#3613](https://github.com/iii-hq/workers/pull/3613) | feat(ide): a setting for the hosts repositories are cloned from | `c9c081bc73` |

## acp-client (43)

| Pull request | What | At |
|---|---|---|
| [#2656](https://github.com/iii-hq/workers/pull/2656) | feat(harness, provider-claude-code, acp-client): agents link the chats they name | `1628cbcabf` |
| [#2691](https://github.com/iii-hq/workers/pull/2691) | feat(acp-client, ade): the chat's permission mode sets Codex's own mode | `9998161739` |
| [#2732](https://github.com/iii-hq/workers/pull/2732) | feat(acp-client): each model of an agent lists its options, and a message can pick them | `15218b52ac` |
| [#2775](https://github.com/iii-hq/workers/pull/2775) | fix(acp-client, harness-tui): a sub-agent keeps the name a person gave it | `6f2188b33d` |
| [#2876](https://github.com/iii-hq/workers/pull/2876) | fix(acp-client): a Codex chat keeps its session when the adapter changes | `3494eb0daa` |
| [#2879](https://github.com/iii-hq/workers/pull/2879) | feat(acp-client): a connection to Codex's own app server | `11dc732637` |
| [#2986](https://github.com/iii-hq/workers/pull/2986) | feat(acp-client): the harness hears who ended a turn it did not stop | `6c04ed3972` |
| [#2989](https://github.com/iii-hq/workers/pull/2989) | feat(acp-client): the built-in Codex can run without its adapter | `84cc86261d` |
| [#3014](https://github.com/iii-hq/workers/pull/3014) | feat(acp-client): look through the ACP registry and install an agent from it | `100d62e408` |
| [#3031](https://github.com/iii-hq/workers/pull/3031) | fix(acp-client): a turn shows under its chat in the console's Traces | `7bd4ce46da` |
| [#3072](https://github.com/iii-hq/workers/pull/3072) | feat(acp-client): a used-up usage limit ends the turn as one, with its reset | `adea3b5db5` |
| [#3078](https://github.com/iii-hq/workers/pull/3078) | feat(acp-client): Antigravity's used-up limit says when it resets, and a turn left open ends | `e500c7b50f` |
| [#3079](https://github.com/iii-hq/workers/pull/3079) | feat(acp-client): Muse Code is found when it is installed | `bf51ddde38` |
| [#3082](https://github.com/iii-hq/workers/pull/3082) | feat(acp-client): nine more agents are found when they are installed | `5fbbd09715` |
| [#3087](https://github.com/iii-hq/workers/pull/3087) | feat(acp-client): a permission card says what the agent wants to do | `fc35240a92` |
| [#3090](https://github.com/iii-hq/workers/pull/3090) | feat(acp-client): Kiro's sub-agents have their own cards, and /compact compacts | `8ae7f15297` |
| [#3095](https://github.com/iii-hq/workers/pull/3095) | feat(acp-client): OpenCode asks in a chat on Manual or Auto | `369b186c0f` |
| [#3101](https://github.com/iii-hq/workers/pull/3101) | feat(acp-client): pi asks before its tools run | `efdb91d218` |
| [#3124](https://github.com/iii-hq/workers/pull/3124) | fix(acp-client): a Codex command that does several things shows without its shell | `564d2b5c70` |
| [#3177](https://github.com/iii-hq/workers/pull/3177) | fix(acp-client): in a conversation with limits, a yes holds for one command | `d785f17673` |
| [#3195](https://github.com/iii-hq/workers/pull/3195) | feat(acp-client): Codex loads a picked skill itself | `9ee45d31a7` |
| [#3244](https://github.com/iii-hq/workers/pull/3244) | feat(acp-client): Codex's questions are cards without its adapter | `40b0bf87b3` |
| [#3245](https://github.com/iii-hq/workers/pull/3245) | feat(acp-client): Codex's sub-agents are chats of their own without its adapter | `49561e67c6` |
| [#3246](https://github.com/iii-hq/workers/pull/3246) | feat(acp-client): Codex's slash commands without its adapter | `568db4eaec` |
| [#3256](https://github.com/iii-hq/workers/pull/3256) | fix(acp-client): a warning an agent gives twice in a row shows once | `4f0172c6e9` |
| [#3274](https://github.com/iii-hq/workers/pull/3274) | feat(acp-client): a library can be installed, and a program of iii's own runs it | `26b580bc37` |
| [#3292](https://github.com/iii-hq/workers/pull/3292) | feat(acp-client, harness): an iii agent starts a sub-agent in Codex | `d015b45ec3` |
| [#3308](https://github.com/iii-hq/workers/pull/3308) | feat(acp-client): what is off for a project is off in Codex | `245c526fec` |
| [#3380](https://github.com/iii-hq/workers/pull/3380) | test(acp-client): the real OpenCode and pi are run each week, with a made-up model | `17945642de` |
| [#3400](https://github.com/iii-hq/workers/pull/3400) | fix(acp-client, session-manager): an answer that failed marks why | `1f8f9ecbb3` |
| [#3434](https://github.com/iii-hq/workers/pull/3434) | feat(harness, acp-client): a harness can say what to know before its first message | `2fb47ae9f8` |
| [#3452](https://github.com/iii-hq/workers/pull/3452) | feat(acp-client): the program that runs Cursor's library as an agent, on Full only | `7d55970e2a` |
| [#3461](https://github.com/iii-hq/workers/pull/3461) | feat(acp-client): models, limits and pictures for the agent on Cursor's library | `dfe76fbf30` |
| [#3471](https://github.com/iii-hq/workers/pull/3471) | feat(acp-client): a hook can refuse what an agent asks permission for | `9ec654e134` |
| [#3475](https://github.com/iii-hq/workers/pull/3475) | feat(acp-client): Grok Build on your Cursor account, with a sign-in in the browser | `085d53f037` |
| [#3491](https://github.com/iii-hq/workers/pull/3491) | feat(acp-client): fx follows the chat's permission mode, and saves nothing of it | `860d0ad228` |
| [#3492](https://github.com/iii-hq/workers/pull/3492) | feat(acp-client): the harness hears whether a message sent while Codex works was read | `4b99a02e79` |
| [#3501](https://github.com/iii-hq/workers/pull/3501) | fix(acp-client): Codex without its adapter answers a message once it was read | `aa7032e2ee` |
| [#3564](https://github.com/iii-hq/workers/pull/3564) | fix(acp-client): a chat with Kilo no longer hangs when its model wants to ask something | `ed6624627e` |
| [#3569](https://github.com/iii-hq/workers/pull/3569) | fix(acp-client): commands quoted in the earlier conversation don't start anything in Antigravity | `2034807c07` |
| [#3587](https://github.com/iii-hq/workers/pull/3587) | fix(acp-client): Codex runs commands in a linked folder on macOS | `cd39044a05` |
| [#3591](https://github.com/iii-hq/workers/pull/3591) | fix(acp-client, harness): commands quoted in messages no person wrote don't start anything in Antigravity | `535827ae6d` |
| [#3615](https://github.com/iii-hq/workers/pull/3615) | feat(acp-client): Codex lists its old sessions without the adapter | `4bebc47d22` |

## github (23)

| Pull request | What | At |
|---|---|---|
| [#2700](https://github.com/iii-hq/workers/pull/2700) | feat(github): typed github::gist::* functions for gists, their revisions and comments | `9d56ab9f57` |
| [#2747](https://github.com/iii-hq/workers/pull/2747) | feat(github): read title, state and checks of many linked items at once | `428c5dea67` |
| [#2758](https://github.com/iii-hq/workers/pull/2758) | feat(github): let an approval policy tell pull requests apart by repository | `7339690916` |
| [#2807](https://github.com/iii-hq/workers/pull/2807) | feat(github): watch a pull request without webhooks | `c4c47961a4` |
| [#2811](https://github.com/iii-hq/workers/pull/2811) | feat(github): a watch tells only what needs somebody, and loses nothing in between | `806ef4cedb` |
| [#2816](https://github.com/iii-hq/workers/pull/2816) | feat(github): a watch ends by itself and says why | `47614ce555` |
| [#2837](https://github.com/iii-hq/workers/pull/2837) | feat(github): watch an issue until it is closed | `9bf03636b6` |
| [#2838](https://github.com/iii-hq/workers/pull/2838) | feat(github): an event for whatever concerns the signed-in account | `2945640996` |
| [#2960](https://github.com/iii-hq/workers/pull/2960) | feat(github): linked items know their stack, and a branch finds its pull requests | `9325350144` |
| [#3039](https://github.com/iii-hq/workers/pull/3039) | feat(github): list pull requests and issues over all repositories, and tell what changed | `169fb8d098` |
| [#3042](https://github.com/iii-hq/workers/pull/3042) | feat(github): read one item whole, with what can be done with it now | `4c4ab3259d` |
| [#3045](https://github.com/iii-hq/workers/pull/3045) | feat(github): work on a pull request or an issue without leaving iii | `e9e8e7d85c` |
| [#3046](https://github.com/iii-hq/workers/pull/3046) | feat(github): read the code of a pull request, and comment on the line that was read | `be4fc1aebb` |
| [#3047](https://github.com/iii-hq/workers/pull/3047) | feat(github): a merge names the commit that was read, and a lost answer is no refusal | `64a3a7c4dc` |
| [#3313](https://github.com/iii-hq/workers/pull/3313) | feat(github): the worker looks, and a page needs no timer | `a8db1897d4` |
| [#3560](https://github.com/iii-hq/workers/pull/3560) | test(github): the account's checks on a real engine | `8a9ff25d4b` |
| [#3567](https://github.com/iii-hq/workers/pull/3567) | fix(github): a watch says all passed again when a workflow ran twice for one commit | `8831d45488` |
| [#3598](https://github.com/iii-hq/workers/pull/3598) | fix(github): "all passed" waits for required checks that never reported | `aa9970b61b` |
| [#3599](https://github.com/iii-hq/workers/pull/3599) | feat(github): a check has its own log and can run again alone | `d0b65c509d` |
| [#3617](https://github.com/iii-hq/workers/pull/3617) | feat(github): a watch says when the required checks have passed, and no check hides another of its name | `66f850a16c` |
| [#3618](https://github.com/iii-hq/workers/pull/3618) | feat(github): a watch tells a bot's edits once, and nobody about their own merge | `d6e657218e` |
| [#3619](https://github.com/iii-hq/workers/pull/3619) | feat(github): a glance says which watched pull requests moved, and the worker's looks leave the login its hour | `ad7f2b704d` |
| [#3620](https://github.com/iii-hq/workers/pull/3620) | feat(github): a page reads what is attached to a pull request | `31f439be64` |

## session-manager (22)

| Pull request | What | At |
|---|---|---|
| [#2711](https://github.com/iii-hq/workers/pull/2711) | feat(session-manager): a session remembers which harnesses ran it before | `4827d2ac0f` |
| [#2738](https://github.com/iii-hq/workers/pull/2738) | feat(session-manager): find a chat by its pull request | `905c8bab37` |
| [#2759](https://github.com/iii-hq/workers/pull/2759) | perf(session-manager): trim superseded lines out of a chat's file | `70257a4312` |
| [#2777](https://github.com/iii-hq/workers/pull/2777) | feat(session-manager,ade,context-manager): what old tool output would go, and a chat that shows what is gone | `6bc97945d8` |
| [#2787](https://github.com/iii-hq/workers/pull/2787) | feat(session-manager): delete old tool output each night, if switched on | `5e2a6c291c` |
| [#2799](https://github.com/iii-hq/workers/pull/2799) | feat(session-manager): session::changes tells a client which sessions changed while it was away | `68f79e0ece` |
| [#2802](https://github.com/iii-hq/workers/pull/2802) | feat(harness, session-manager): merge a fork back into the chat it came from | `06c86faaf0` |
| [#2818](https://github.com/iii-hq/workers/pull/2818) | feat(session-manager): find a chat by its branch | `0fbee452c9` |
| [#2874](https://github.com/iii-hq/workers/pull/2874) | feat(session-manager, ade): a running answer sends only its new text | `cf82231c35` |
| [#2902](https://github.com/iii-hq/workers/pull/2902) | feat(session-manager, harness): conversations can be snoozed, and grouped | `1efa40ec37` |
| [#2967](https://github.com/iii-hq/workers/pull/2967) | feat(session-manager): a draft stays a draft until it is sent | `a4d5217034` |
| [#2991](https://github.com/iii-hq/workers/pull/2991) | feat(session-manager): find a text in one chat, page by page | `3a56f774e4` |
| [#3001](https://github.com/iii-hq/workers/pull/3001) | feat(session-manager): a reader can ask for the briefs of long results | `b2b3ba75ea` |
| [#3004](https://github.com/iii-hq/workers/pull/3004) | feat(session-manager): a long result reaches an open chat as its brief | `8ec0502973` |
| [#3077](https://github.com/iii-hq/workers/pull/3077) | feat(harness, session-manager): a failed session says why as a code, so a list can tell a used-up limit | `42608ae3a7` |
| [#3163](https://github.com/iii-hq/workers/pull/3163) | feat(session-manager): a session says since when it has its status | `25c687f4ac` |
| [#3268](https://github.com/iii-hq/workers/pull/3268) | feat(session-manager): take a chat out whole and put it back, on this engine or another | `8e2e6adc16` |
| [#3298](https://github.com/iii-hq/workers/pull/3298) | fix(session-manager): the search reads a link by its words, not its address | `4a33ff6725` |
| [#3343](https://github.com/iii-hq/workers/pull/3343) | feat(session-manager): what the person has read is kept with the conversation | `6fb54b9479` |
| [#3426](https://github.com/iii-hq/workers/pull/3426) | feat(session-manager): a conversation can be settled, done and still there | `f836f5fccb` |
| [#3428](https://github.com/iii-hq/workers/pull/3428) | feat(session-manager, ade): searches while you type don't pile up | `2cb2cf390b` |
| [#3568](https://github.com/iii-hq/workers/pull/3568) | feat(session-manager): pinned conversations, in the same order for every client | `ef135d5142` |

## voice (22)

| Pull request | What | At |
|---|---|---|
| [#2414](https://github.com/iii-hq/workers/pull/2414) | feat(voice): speech presets and per-language voices in one settings record | `5bae9b04f3` |
| [#2415](https://github.com/iii-hq/workers/pull/2415) | feat(voice): a Voices section for presets, language voices and speed | `4141be8ca7` |
| [#2416](https://github.com/iii-hq/workers/pull/2416) | feat(voice): use a dictionary's words for hints, replacements and pronunciation | `c9d055be75` |
| [#2778](https://github.com/iii-hq/workers/pull/2778) | fix(voice): name a failed service only when there is such a provider | `4913bb36e6` |
| [#3142](https://github.com/iii-hq/workers/pull/3142) | feat(voice): the clean-up follows the model chosen for writing | `ab32f608f1` |
| [#3169](https://github.com/iii-hq/workers/pull/3169) | feat(voice): the word you hear lights up, and a click reads on from there | `cbdfdddf2c` |
| [#3170](https://github.com/iii-hq/workers/pull/3170) | feat(voice): read aloud under every reply, and from any marked place | `3a551f3feb` |
| [#3171](https://github.com/iii-hq/workers/pull/3171) | feat(voice): a player for what is read aloud: pause, speed, volume, back to the word | `0c5f494ab2` |
| [#3314](https://github.com/iii-hq/workers/pull/3314) | fix(voice): only the shortcut that started a dictation finishes it, not the next capital letter | `2f34564b7b` |
| [#3316](https://github.com/iii-hq/workers/pull/3316) | fix(voice): Escape ends the recording and not the agent, and a recording is always in sight | `8a11e63581` |
| [#3317](https://github.com/iii-hq/workers/pull/3317) | feat(voice): a dictation that failed is kept, and a microphone that hears nothing says so | `69754c8251` |
| [#3318](https://github.com/iii-hq/workers/pull/3318) | feat(ade, voice): speak and send in one press | `f66d0a1618` |
| [#3361](https://github.com/iii-hq/workers/pull/3361) | feat(voice): a mic in every box where sentences are written | `ba04849643` |
| [#3362](https://github.com/iii-hq/workers/pull/3362) | feat(voice): how you like to be read to, per person: speed, volume, voice, language, what is left out | `9219217550` |
| [#3363](https://github.com/iii-hq/workers/pull/3363) | feat(voice): one switch each for dictation, reading aloud and voice chat; off means gone | `0345dda590` |
| [#3379](https://github.com/iii-hq/workers/pull/3379) | feat(voice): the agent can know what somebody speaks on | `3bc64ebc44` |
| [#3489](https://github.com/iii-hq/workers/pull/3489) | fix(voice): a German dictation is cleaned up | `399a19a9af` |
| [#3521](https://github.com/iii-hq/workers/pull/3521) | fix(voice): a slow old read no longer replaces newer settings | `e7e1de03cb` |
| [#3563](https://github.com/iii-hq/workers/pull/3563) | fix(voice): the end of a dictation is kept when the page is busy as it stops | `3b52c4f892` |
| [#3621](https://github.com/iii-hq/workers/pull/3621) | feat(voice): the Voice page transcribes recordings from a phone | `1f5955f9a9` |
| [#3625](https://github.com/iii-hq/workers/pull/3625) | feat(voice): pause and stop reading aloud from the lock screen | `abec27850f` |
| [#3626](https://github.com/iii-hq/workers/pull/3626) | feat(voice): Voice can listen for your project names and skill phrases | `a804611fee` |

## provider-claude-code (20)

| Pull request | What | At |
|---|---|---|
| [#2619](https://github.com/iii-hq/workers/pull/2619) | fix(provider-claude-code): a message sent as the worker starts is not lost | `1f4750d4b1` |
| [#2687](https://github.com/iii-hq/workers/pull/2687) | feat(provider-claude-code): the picker has Claude Code's own models and efforts | `d0070bd984` |
| [#2709](https://github.com/iii-hq/workers/pull/2709) | feat(provider-claude-code): Ultracode, fast mode, thinking and the context window can be picked | `d2fd073add` |
| [#3007](https://github.com/iii-hq/workers/pull/3007) | feat(acp-client): Kiro, fx and Antigravity do in a chat what the chat shows | `e65cb2fcd1` |
| [#3085](https://github.com/iii-hq/workers/pull/3085) | feat(acp-client): fx is found when it is installed, with its models | `8069e76e55` |
| [#3131](https://github.com/iii-hq/workers/pull/3131) | feat(provider-claude-code): the chat says when Claude Code runs another model or speed than you picked | `0fac96d91c` |
| [#3137](https://github.com/iii-hq/workers/pull/3137) | fix(provider-claude-code): an answer that broke off and was asked for again stands in the chat once | `8d46b377bf` |
| [#3138](https://github.com/iii-hq/workers/pull/3138) | fix(provider-claude-code): a conversation no longer hangs on a dead connection after sleep or a change of Wi-Fi | `d8d7993fbe` |
| [#3180](https://github.com/iii-hq/workers/pull/3180) | fix(provider-claude-code): a project's disableAllHooks no longer turns off the hooks iii adds | `5e3db85642` |
| [#3216](https://github.com/iii-hq/workers/pull/3216) | feat(provider-claude-code): iii's hooks can refuse Claude Code's tool calls | `e4bc86a935` |
| [#3219](https://github.com/iii-hq/workers/pull/3219) | fix(provider-claude-code): a photo Claude Code can't open is the picture the app made of it | `204ead3587` |
| [#3288](https://github.com/iii-hq/workers/pull/3288) | fix(provider-claude-code): a background sub-agent keeps its question when the turn finishes | `ae773faba9` |
| [#3291](https://github.com/iii-hq/workers/pull/3291) | fix(provider-claude-code): an answer given right after a restart is not lost | `910100c16f` |
| [#3483](https://github.com/iii-hq/workers/pull/3483) | feat(provider-claude-code): a failed turn says which kind of API error it met | `e7af98fe1b` |
| [#3508](https://github.com/iii-hq/workers/pull/3508) | fix(provider-claude-code): a file in a linked folder gets one card | `6d710589dd` |
| [#3509](https://github.com/iii-hq/workers/pull/3509) | fix(provider-claude-code): a Stop is over once Claude Code sits idle | `ef72e654c4` |
| [#3553](https://github.com/iii-hq/workers/pull/3553) | fix(provider-claude-code): a new chat whose terminal got no screen starts all the same | `eedf2ef22e` |
| [#3555](https://github.com/iii-hq/workers/pull/3555) | fix(provider-claude-code): a stopped command with a long text leaves no name in the prompt | `24f8671920` |
| [#3603](https://github.com/iii-hq/workers/pull/3603) | feat(harness,provider-claude-code,ade): Auto-compact reaches Claude Code chats | `30de397972` |
| [#3623](https://github.com/iii-hq/workers/pull/3623) | fix(provider-claude-code): Claude Code goes on in the folder its chat is given | `c8253e7cb8` |

## cron (19)

| Pull request | What | At |
|---|---|---|
| [#3005](https://github.com/iii-hq/workers/pull/3005) | feat(cron): a late run tells its agent when it was planned | `4a04423b47` |
| [#3017](https://github.com/iii-hq/workers/pull/3017) | feat(cron): a schedule can start a new chat for each run | `7c6a1b2f23` |
| [#3019](https://github.com/iii-hq/workers/pull/3019) | feat(cron): a run that finds nothing says so, and one that waits for a person too | `997201e982` |
| [#3037](https://github.com/iii-hq/workers/pull/3037) | feat(cron): a saved schedule can run once, at a time written in plain words | `e8d31de4e6` |
| [#3189](https://github.com/iii-hq/workers/pull/3189) | feat(cron): a chat's side panel lists the schedules that write into it | `bd46c14ee6` |
| [#3210](https://github.com/iii-hq/workers/pull/3210) | feat(cron): every scheduled run of an agent says what time it is | `59c56febe5` |
| [#3253](https://github.com/iii-hq/workers/pull/3253) | fix(cron): what a chat observed before a scheduled run does not hold it | `956d79dadc` |
| [#3289](https://github.com/iii-hq/workers/pull/3289) | feat(cron): a schedule's time zone goes to the harness with each run | `57f61be825` |
| [#3290](https://github.com/iii-hq/workers/pull/3290) | feat(cron): a setting lets saved schedules start agents only | `a0d87e0f60` |
| [#3323](https://github.com/iii-hq/workers/pull/3323) | feat(cron): the page lists the saved schedules and edits them | `f52c82eb91` |
| [#3324](https://github.com/iii-hq/workers/pull/3324) | fix(harness,cron): timers are not late by the time the computer slept | `b6f8aae55f` |
| [#3373](https://github.com/iii-hq/workers/pull/3373) | feat(cron): the form offers a new chat for each run, and quiet runs | `d405bd1889` |
| [#3378](https://github.com/iii-hq/workers/pull/3378) | refactor(cron): the harness says whether a limit is the run's own | `ab7090dbe0` |
| [#3437](https://github.com/iii-hq/workers/pull/3437) | feat(cron): the console says that a schedule waits for its limit, and until when | `ebb4bdfec5` |
| [#3455](https://github.com/iii-hq/workers/pull/3455) | feat(cron): no prompt is added while the agent of the last run is still at it | `21c7104c61` |
| [#3477](https://github.com/iii-hq/workers/pull/3477) | feat(cron): the Schedules page comes back the way you left it | `e7ffd4b6a8` |
| [#3504](https://github.com/iii-hq/workers/pull/3504) | feat(cron): a run whose provider is away or signed out waits, and is tried again without a second prompt | `0763434b79` |
| [#3513](https://github.com/iii-hq/workers/pull/3513) | feat(cron): the console says that a run waits for its provider, or for somebody to sign in | `1705d05c04` |
| [#3595](https://github.com/iii-hq/workers/pull/3595) | fix(cron): deleting a schedule's chat doesn't stop the schedule | `6a4b56c51b` |

## browser (16)

| Pull request | What | At |
|---|---|---|
| [#2531](https://github.com/iii-hq/workers/pull/2531) | fix(browser): logins in regular tabs outlive sleep, restarts and a stop | `91ff0d0743` |
| [#2701](https://github.com/iii-hq/workers/pull/2701) | feat(browser): blocked_hosts keeps tabs and scraping away from listed hosts | `5d99d7580d` |
| [#2707](https://github.com/iii-hq/workers/pull/2707) | fix(browser): a provider's download holds up neither a PDF render nor a stop | `534305e974` |
| [#2761](https://github.com/iii-hq/workers/pull/2761) | perf(browser,computer,database,iii-directory,memory,sandbox-code-runner,workflow,worktree): the pages leave out zod's texts in other languages | `398f0c6e08` |
| [#2875](https://github.com/iii-hq/workers/pull/2875) | feat(browser): a tab knows the chat it was opened from, and the page shows that chat's tabs | `255e7c5be0` |
| [#3109](https://github.com/iii-hq/workers/pull/3109) | feat(browser): show a tab's page in light or dark | `0e62ae9b31` |
| [#3129](https://github.com/iii-hq/workers/pull/3129) | feat(browser): a new tab lists the running servers, and a tab waits for one that isn't up yet | `767cf34017` |
| [#3175](https://github.com/iii-hq/workers/pull/3175) | feat(browser): pick the sites to load from a cookie file | `52b2152125` |
| [#3197](https://github.com/iii-hq/workers/pull/3197) | fix(browser): text typed into a text editor goes to its end | `088554ad3c` |
| [#3257](https://github.com/iii-hq/workers/pull/3257) | feat(browser): render-html draws an MCP App with the call it shows | `672a7d43e9` |
| [#3258](https://github.com/iii-hq/workers/pull/3258) | fix(browser): a download that ended before it began is no longer "in progress" | `c676c660a1` |
| [#3518](https://github.com/iii-hq/workers/pull/3518) | test(browser): the test's web server answers every connection at once | `ce5a3b6c1d` |
| [#3559](https://github.com/iii-hq/workers/pull/3559) | feat(browser): the settings can name the one Chromium that draws documents | `c1366c25a8` |
| [#3577](https://github.com/iii-hq/workers/pull/3577) | feat(browser): request addresses hide the values of known sign-in names | `041d57e927` |
| [#3586](https://github.com/iii-hq/workers/pull/3586) | fix(browser): every character can be typed into the live view, from a phone too | `b35c044e0f` |
| [#3594](https://github.com/iii-hq/workers/pull/3594) | fix(browser): the address bar searches times, code and addresses with words behind them | `f6bc6a2bae` |

## tailscale (13)

| Pull request | What | At |
|---|---|---|
| [#2663](https://github.com/iii-hq/workers/pull/2663) | feat(tailscale): `node_guard` limits what the worker may change on its node | `779ef1e5a1` |
| [#2736](https://github.com/iii-hq/workers/pull/2736) | feat(tailscale): node_guard covers the owner of this node, MagicDNS and HTTPS | `f9ff88eaed` |
| [#2760](https://github.com/iii-hq/workers/pull/2760) | feat(tailscale): read, validate and save the access policy, with rollback | `766301f58c` |
| [#2776](https://github.com/iii-hq/workers/pull/2776) | feat(tailscale): egress routes send a program's traffic out through an exit node | `98da96e49f` |
| [#2780](https://github.com/iii-hq/workers/pull/2780) | feat(tailscale): an egress route can make its node's auth key | `cf824a9ec3` |
| [#2792](https://github.com/iii-hq/workers/pull/2792) | feat(harness, acp-client): a stopped or failed chat can go on, in every harness | `82ee1eee57` |
| [#2796](https://github.com/iii-hq/workers/pull/2796) | feat(tailscale): a locked egress route stays as it is until the worker restarts | `dc0946d570` |
| [#3000](https://github.com/iii-hq/workers/pull/3000) | feat(tailscale): the page shows egress routes and chooses their exit node | `b415aafa52` |
| [#3024](https://github.com/iii-hq/workers/pull/3024) | fix(tailscale): a connection the exit node leaves unanswered gets a second one | `4802b3f9e3` |
| [#3143](https://github.com/iii-hq/workers/pull/3143) | feat(tailscale): a locked egress route cannot connect past its exit node | `661c8e4106` |
| [#3286](https://github.com/iii-hq/workers/pull/3286) | feat: 15 more workers say which functions need a person | `475e619db2` |
| [#3345](https://github.com/iii-hq/workers/pull/3345) | feat(tailscale): a worker without a default port publishes only on a port that is named | `ddedf31e88` |
| [#3493](https://github.com/iii-hq/workers/pull/3493) | feat(tailscale): the page comes back to the section it was left on | `d7165215c3` |

## kanban (10)

| Pull request | What | At |
|---|---|---|
| [#2724](https://github.com/iii-hq/workers/pull/2724) | docs(ade,kanban): agents that build a worker give it events and a watch | `e2a5336006` |
| [#2843](https://github.com/iii-hq/workers/pull/2843) | feat(ade): a chat keeps the folder it was started in, and the row to choose it goes | `95a07ac8d1` |
| [#2988](https://github.com/iii-hq/workers/pull/2988) | feat(ide): the writing worker writes the commit message, in your style | `1a41ff63be` |
| [#2999](https://github.com/iii-hq/workers/pull/2999) | perf(kanban): the agent tree hears that something happened, not all of it | `455fbfad60` |
| [#3011](https://github.com/iii-hq/workers/pull/3011) | feat(harness): a chat that moves to another agent says how that went | `82ee90c162` |
| [#3038](https://github.com/iii-hq/workers/pull/3038) | feat(ade): the side panel can show what is left of the limits and the context | `c32898ae42` |
| [#3057](https://github.com/iii-hq/workers/pull/3057) | feat(ade): the end of a chat says what it waits for | `f70ebcea06` |
| [#3165](https://github.com/iii-hq/workers/pull/3165) | feat(ade): a message names the schedule, workflow or worker that sent it | `bd7fb83301` |
| [#3321](https://github.com/iii-hq/workers/pull/3321) | feat(harness, acp-client): turns of other harnesses are in the usage over a window | `e3daa93be7` |
| [#3499](https://github.com/iii-hq/workers/pull/3499) | feat(ade): a schedule's chat says that it waits for its provider | `5c24102cf3` |

## approval-gate (9)

| Pull request | What | At |
|---|---|---|
| [#2519](https://github.com/iii-hq/workers/pull/2519) | feat(approval-gate): a list of the callers who may decide | `eaa412810b` |
| [#2520](https://github.com/iii-hq/workers/pull/2520) | feat(approval-gate): a single-use receipt for a person's allow | `0e59dddab8` |
| [#2821](https://github.com/iii-hq/workers/pull/2821) | feat(approval-gate): functions the policy judges in every mode (always_judge) | `40cf8dcdb9` |
| [#2916](https://github.com/iii-hq/workers/pull/2916) | feat(approval-gate): a worker can mark a function as needing a person | `ca88ac0ea4` |
| [#2917](https://github.com/iii-hq/workers/pull/2917) | feat(approval-gate,ade): a mark that no "always" lifts | `e82ff27054` |
| [#3060](https://github.com/iii-hq/workers/pull/3060) | feat(approval-gate): a held call says what it would do | `96f2c36f6b` |
| [#3350](https://github.com/iii-hq/workers/pull/3350) | feat(approval-gate, ade): a chat's changed permission settings are an event, and the console listens | `964fd8aca6` |
| [#3396](https://github.com/iii-hq/workers/pull/3396) | feat(approval-gate): mode full can ask about functions nobody marked | `4e90e788a4` |
| [#3409](https://github.com/iii-hq/workers/pull/3409) | feat(approval-gate): a shell command that only lists needs nobody | `e236f6debb` |

## iii-cloud (8)

| Pull request | What | At |
|---|---|---|
| [#2640](https://github.com/iii-hq/workers/pull/2640) | feat(ade): the console picks harness, model and options in T3 Code's picker | `a7bcdb41bc` |
| [#2654](https://github.com/iii-hq/workers/pull/2654) | feat(harness)!: agents write no chat description any more | `1ba386ac07` |
| [#2686](https://github.com/iii-hq/workers/pull/2686) | feat(llm-router,harness): what a model lets you choose, as one list | `500a29ba5e` |
| [#2785](https://github.com/iii-hq/workers/pull/2785) | feat(ade): a chat's whole family in one list | `843d169a2f` |
| [#2798](https://github.com/iii-hq/workers/pull/2798) | feat(ade): a message from another chat says which one, and so does a run it stopped | `dd6695fc17` |
| [#2871](https://github.com/iii-hq/workers/pull/2871) | fix(ade): the names of chats are read again after a break | `1e683b2f4d` |
| [#3151](https://github.com/iii-hq/workers/pull/3151) | feat(ade): code in a reply says which file it is from | `181f395b38` |
| [#3520](https://github.com/iii-hq/workers/pull/3520) | feat(harness,ade): send a recording to a model that takes audio, else its transcript | `c04746b4dd` |

## packages (8)

| Pull request | What | At |
|---|---|---|
| [#2764](https://github.com/iii-hq/workers/pull/2764) | build(traces-ui): publish types that nodenext can read | `1c89e4d008` |
| [#2817](https://github.com/iii-hq/workers/pull/2817) | fix(traces-ui): the times of a hidden trace no longer show through the tab in front | `b009e02bc3` |
| [#2909](https://github.com/iii-hq/workers/pull/2909) | feat(console-ui, database): a worker's page loads its code when it is opened | `a3e69ac7ed` |
| [#2938](https://github.com/iii-hq/workers/pull/2938) | perf(traces-ui): ask for nothing while the page is covered | `a6c509718c` |
| [#3354](https://github.com/iii-hq/workers/pull/3354) | feat(session-manager): a search finds a word with or without its accents, and inside Chinese text | `7da3c4c449` |
| [#3487](https://github.com/iii-hq/workers/pull/3487) | fix(claude-code,pi): the terminal waits for output that is only late | `5786bf1443` |
| [#3495](https://github.com/iii-hq/workers/pull/3495) | feat(ade): draw on a picture before it is sent | `7cb492461f` |
| [#3519](https://github.com/iii-hq/workers/pull/3519) | fix(traces): a time range goes on listing new traces | `113b46594e` |

## writing (8)

| Pull request | What | At |
|---|---|---|
| [#2647](https://github.com/iii-hq/workers/pull/2647) | feat(writing): one small model writes a title for any text | `a3ea54fe54` |
| [#2683](https://github.com/iii-hq/workers/pull/2683) | feat(writing): drafts of any kind of text, in the person's style | `3ee826f1dd` |
| [#2949](https://github.com/iii-hq/workers/pull/2949) | ci(writing): the prompts run with a real model every Monday | `78162292d9` |
| [#2995](https://github.com/iii-hq/workers/pull/2995) | feat(writing): one page in ADE's settings for how iii writes short texts | `62ac8ccce1` |
| [#3064](https://github.com/iii-hq/workers/pull/3064) | test(writing): the weekly run tries the suggested next prompt too | `26e9831da2` |
| [#3071](https://github.com/iii-hq/workers/pull/3071) | feat(writing): check whether an agent's turn shows that a goal is met | `2d1d0b4a3f` |
| [#3099](https://github.com/iii-hq/workers/pull/3099) | feat(ide): Generate follows the project's and the repository's writing settings | `c130ad634e` |
| [#3443](https://github.com/iii-hq/workers/pull/3443) | test(writing): branch names and stash messages are among the weekly cases | `9265da2ca5` |

## .github (6)

| Pull request | What | At |
|---|---|---|
| [#2447](https://github.com/iii-hq/workers/pull/2447) | fix(release): prepare the exact worker version before building | `ae7a245ad3` |
| [#2689](https://github.com/iii-hq/workers/pull/2689) | feat(ci): warn about a worker whose changes nobody can observe | `b4e6d86cd7` |
| [#2690](https://github.com/iii-hq/workers/pull/2690) | feat(ci): a worker that changes data needs an event | `dd5b820f17` |
| [#3075](https://github.com/iii-hq/workers/pull/3075) | ci: open pull requests get a label with their size | `7e8ab6f0ea` |
| [#3081](https://github.com/iii-hq/workers/pull/3081) | ci: warn about files and exports a pull request leaves unused | `a9ee7e3808` |
| [#3110](https://github.com/iii-hq/workers/pull/3110) | test(home): a new function elsewhere no longer breaks Home's tests | `40d974adea` |

## context-manager (6)

| Pull request | What | At |
|---|---|---|
| [#2975](https://github.com/iii-hq/workers/pull/2975) | feat(clients): the thinking levels are the model's own | `1a1b06a410` |
| [#3106](https://github.com/iii-hq/workers/pull/3106) | feat(ade): what the agent did reads as quiet lines | `55d4671c5d` |
| [#3328](https://github.com/iii-hq/workers/pull/3328) | feat(ade): a whole path with a line opens from running text | `7fdafa0854` |
| [#3341](https://github.com/iii-hq/workers/pull/3341) | feat(context-manager): a summary can be asked for in the chat's own request | `2590ab56d3` |
| [#3446](https://github.com/iii-hq/workers/pull/3446) | fix(context-manager): remembered limits are a mark of their own beside "fallback" | `50e206e532` |
| [#3511](https://github.com/iii-hq/workers/pull/3511) | feat(harness,context-manager): what a summary costs is counted | `3c5ff784a5` |

## llm-router (6)

| Pull request | What | At |
|---|---|---|
| [#2411](https://github.com/iii-hq/workers/pull/2411) | feat(llm-router,providers): tool_choice on the router | `b6d2342c0b` |
| [#2660](https://github.com/iii-hq/workers/pull/2660) | feat(llm-router): the model file is downloaded every hour | `32bc98591c` |
| [#2972](https://github.com/iii-hq/workers/pull/2972) | feat(providers): what a provider says about its models wins, and its levels are sent | `fc0deaf596` |
| [#3076](https://github.com/iii-hq/workers/pull/3076) | feat(llm-router, harness): older models fold away for every harness | `4e8def1fd8` |
| [#3157](https://github.com/iii-hq/workers/pull/3157) | feat(llm-router, provider-elevenlabs, provider-sarvam): names and terms a recogniser listens for | `c96140e837` |
| [#3365](https://github.com/iii-hq/workers/pull/3365) | fix(harness,llm-router): an answer's stream says why it ended early | `4163fd9cb6` |

## email (5)

| Pull request | What | At |
|---|---|---|
| [#2751](https://github.com/iii-hq/workers/pull/2751) | feat(email): an opt-in catch-up on mail that arrived while the IDLE listener was away | `777888924c` |
| [#3054](https://github.com/iii-hq/workers/pull/3054) | feat(email): a new mail's event has an id that stays the same | `cd35e80717` |
| [#3056](https://github.com/iii-hq/workers/pull/3056) | feat(email): new mail is announced on a server without IDLE too | `8cd99fcb5f` |
| [#3059](https://github.com/iii-hq/workers/pull/3059) | feat(email): a sent mail's Message-ID is known to its sender | `d349f4a5ad` |
| [#3580](https://github.com/iii-hq/workers/pull/3580) | fix(email): lettre 0.11.26 (RUSTSEC-2026-0665 to -0669) | `6dfb6110cd` |

## iii-directory (5)

| Pull request | What | At |
|---|---|---|
| [#2867](https://github.com/iii-hq/workers/pull/2867) | fix(iii-directory): a kit update no longer saves one conflict's text for the next one | `6292e93eaf` |
| [#2877](https://github.com/iii-hq/workers/pull/2877) | feat(iii-directory): a skill's row says where it comes from | `524d17bc47` |
| [#2993](https://github.com/iii-hq/workers/pull/2993) | feat(iii-directory): a skill can be asked for in plain words | `b6b04c9413` |
| [#3122](https://github.com/iii-hq/workers/pull/3122) | feat(iii-directory): the skill list says each skill's name | `adfc67e963` |
| [#3510](https://github.com/iii-hq/workers/pull/3510) | feat(iii-directory,harness): the skills index leaves out what it is told to | `73407cd61b` |

## mcp-client (4)

| Pull request | What | At |
|---|---|---|
| [#2713](https://github.com/iii-hq/workers/pull/2713) | feat(mcp-client): import the MCP servers Claude Code and Codex already have | `4da0f37e20` |
| [#2982](https://github.com/iii-hq/workers/pull/2982) | feat(mcp-client): a tool call that needs a person's approval waits for it on the page | `49467e826e` |
| [#3221](https://github.com/iii-hq/workers/pull/3221) | feat(mcp-client): sign in to an MCP server from the call that failed for it | `7798b8c52c` |
| [#3533](https://github.com/iii-hq/workers/pull/3533) | feat(harness,mcp-client,ade): the person decides whose apps show in the chat | `57e18695c5` |

## provider-openai (4)

| Pull request | What | At |
|---|---|---|
| [#2645](https://github.com/iii-hq/workers/pull/2645) | fix(provider-anthropic,provider-openai,provider-openai-codex): "Default" is the model's own effort | `4f7ffd9b2c` |
| [#2680](https://github.com/iii-hq/workers/pull/2680) | feat(provider-openai): each GPT model offers its own effort levels, max included | `4f4c616890` |
| [#3332](https://github.com/iii-hq/workers/pull/3332) | feat(llm-router,provider-openai): send audio to a model and a build that both take it | `c577631645` |
| [#3419](https://github.com/iii-hq/workers/pull/3419) | feat(llm-router,provider-openai): send audio through a gateway the operator lists | `77f9e78fff` |

## crates (3)

| Pull request | What | At |
|---|---|---|
| [#2944](https://github.com/iii-hq/workers/pull/2944) | feat(console-ui,judge): offer settings forms the console loads when opened | `2e92df69e9` |
| [#3193](https://github.com/iii-hq/workers/pull/3193) | feat(device-contract): what an app offers of the device it runs on | `3d90876aa0` |
| [#3578](https://github.com/iii-hq/workers/pull/3578) | fix(deps): serde_json 1.0.157 in 34 lock files (RUSTSEC-2026-0650) | `7a12dfc5e2` |

## ios-simulator (3)

| Pull request | What | At |
|---|---|---|
| [#2954](https://github.com/iii-hq/workers/pull/2954) | fix(ios-simulator): Xcode's own simulators use up no quota, and a failed boot hides no later one | `1261ed015d` |
| [#2957](https://github.com/iii-hq/workers/pull/2957) | feat(ios-simulator): a person can take control of a simulator, and agents wait until they give it back | `3f27e2b840` |
| [#2962](https://github.com/iii-hq/workers/pull/2962) | feat(ios-simulator): one chat uses a simulator at a time, unused ones shut down, and a boot says what is missing | `b649a8701c` |

## mcp-server (3)

| Pull request | What | At |
|---|---|---|
| [#3160](https://github.com/iii-hq/workers/pull/3160) | feat(mcp-server): list, read and wait for chats | `821654b58d` |
| [#3374](https://github.com/iii-hq/workers/pull/3374) | feat(mcp-server): an endpoint says which chats its callers may see | `462201b762` |
| [#3386](https://github.com/iii-hq/workers/pull/3386) | fix(mcp-server): full pages in the list of chats, and nothing about the ones not shown | `af6135acad` |

## slack (3)

| Pull request | What | At |
|---|---|---|
| [#2899](https://github.com/iii-hq/workers/pull/2899) | feat(slack): a message, an answer and a reaction say in one line what they do | `531fbb3308` |
| [#2977](https://github.com/iii-hq/workers/pull/2977) | feat(slack): slack::on-message says that a message arrived | `83f70c2146` |
| [#3155](https://github.com/iii-hq/workers/pull/3155) | feat(whatsapp,slack,email): say which functions need a person | `9ba39e2c25` |

## storage (3)

| Pull request | What | At |
|---|---|---|
| [#2755](https://github.com/iii-hq/workers/pull/2755) | feat(web): a chat can watch a website and is told when it changed | `dcd53a8107` |
| [#2978](https://github.com/iii-hq/workers/pull/2978) | feat(slack): a chat follows a channel, a thread or a person until it ends | `c3461fed5a` |
| [#3063](https://github.com/iii-hq/workers/pull/3063) | feat(email): a chat can wait for a reply, a sender or any new mail | `d7d323bc02` |

## usage (3)

| Pull request | What | At |
|---|---|---|
| [#3467](https://github.com/iii-hq/workers/pull/3467) | feat(usage): a worker that says what was used on an engine | `68cc115b66` |
| [#3539](https://github.com/iii-hq/workers/pull/3539) | feat(usage): a page with cost, tokens and calls per day | `a663c50922` |
| [#3552](https://github.com/iii-hq/workers/pull/3552) | feat(usage): an export of finished weeks, for an estimate | `6f336d2b5e` |

## computer (2)

| Pull request | What | At |
|---|---|---|
| [#3083](https://github.com/iii-hq/workers/pull/3083) | feat(computer): SnapShots, a shortcut that puts a picture of the front window into your draft | `767b1b47fc` |
| [#3576](https://github.com/iii-hq/workers/pull/3576) | fix(computer): zbus 5.19.1 and 6.9.0 (RUSTSEC-2026-0724) | `5a21c37a6a` |

## kits (2)

| Pull request | What | At |
|---|---|---|
| [#2725](https://github.com/iii-hq/workers/pull/2725) | feat(kits/base): "babysit this" watches one thing for a chat until it is done | `c957324d86` |
| [#3498](https://github.com/iii-hq/workers/pull/3498) | test(kits): an eval for babysit, with its first results from a real model | `36c2d2da78` |

## memory (2)

| Pull request | What | At |
|---|---|---|
| [#3448](https://github.com/iii-hq/workers/pull/3448) | feat(memory): rules and memories reach the agents of other harnesses | `86a9843847` |
| [#3484](https://github.com/iii-hq/workers/pull/3484) | feat(memory): the Memory page comes back to its bank | `70a9f38109` |

## oauth (2)

| Pull request | What | At |
|---|---|---|
| [#3360](https://github.com/iii-hq/workers/pull/3360) | feat(oauth): sign in to other services, and give workers a fresh token | `26cd04aeab` |
| [#3476](https://github.com/iii-hq/workers/pull/3476) | feat(oauth): who is signed in, for the workers that take people into a team | `4706a35a78` |

## provider-openai-codex (2)

| Pull request | What | At |
|---|---|---|
| [#2710](https://github.com/iii-hq/workers/pull/2710) | feat(provider-openai-codex): every speed tier of a Codex model, and max | `70b4ff555d` |
| [#2773](https://github.com/iii-hq/workers/pull/2773) | fix(provider-openai-codex): a used-up ChatGPT plan is a usage limit, with its reset | `63eb4c706e` |

## state (2)

| Pull request | What | At |
|---|---|---|
| [#3225](https://github.com/iii-hq/workers/pull/3225) | fix(state): a claim answers once it is saved | `6a41e099cd` |
| [#3458](https://github.com/iii-hq/workers/pull/3458) | feat(state): the State page comes back to its scope and key | `14f102a1db` |

## system (2)

| Pull request | What | At |
|---|---|---|
| [#3334](https://github.com/iii-hq/workers/pull/3334) | feat(system): say when the machine runs out of memory, disk or CPU | `f4024d7cc1` |
| [#3590](https://github.com/iii-hq/workers/pull/3590) | fix(system): on a Mac, memory in use no longer counts as available | `c891402461` |

## tmux (2)

| Pull request | What | At |
|---|---|---|
| [#3002](https://github.com/iii-hq/workers/pull/3002) | fix(tmux): keep an account's folder while Claude Code uses it | `6ace1eb5e5` |
| [#3478](https://github.com/iii-hq/workers/pull/3478) | fix(tmux): an overview is read with one configuration | `f89340b797` |

## whatsapp (2)

| Pull request | What | At |
|---|---|---|
| [#2806](https://github.com/iii-hq/workers/pull/2806) | fix(whatsapp): the page's statuses update by themselves again | `243d9ff81b` |
| [#3355](https://github.com/iii-hq/workers/pull/3355) | feat(whatsapp): the worker tells when it has taken over a configuration, and the page listens | `383f450fe1` |

## wrapped (2)

| Pull request | What | At |
|---|---|---|
| [#2898](https://github.com/iii-hq/workers/pull/2898) | feat(wrapped): count the year a person spent with their agents | `85ac77ce55` |
| [#2903](https://github.com/iii-hq/workers/pull/2903) | feat(wrapped): play the year as a story, with a card to share | `f5e49a0849` |

## a2ui (1)

| Pull request | What | At |
|---|---|---|
| [#2831](https://github.com/iii-hq/workers/pull/2831) | feat(github): mark the functions that only read | `fae762ce03` |

## backup (1)

| Pull request | What | At |
|---|---|---|
| [#2950](https://github.com/iii-hq/workers/pull/2950) | feat(backup): take encrypted Compose snapshots and verify isolated restores | `6e45490465` |

## bridge (1)

| Pull request | What | At |
|---|---|---|
| [#3462](https://github.com/iii-hq/workers/pull/3462) | fix(bridge): the remote function's own error reaches the caller | `16c6c24c75` |

## claude-code (1)

| Pull request | What | At |
|---|---|---|
| [#2981](https://github.com/iii-hq/workers/pull/2981) | fix(claude-code): each block of a sub-agent's reply is stored once | `368ca32329` |

## database (1)

| Pull request | What | At |
|---|---|---|
| [#3457](https://github.com/iii-hq/workers/pull/3457) | feat(database): the Database page comes back the way you left it | `802c868d3e` |

## document (1)

| Pull request | What | At |
|---|---|---|
| [#3601](https://github.com/iii-hq/workers/pull/3601) | fix(document): calamine 0.41 (RUSTSEC-2026-0628) | `aa788aecb2` |

## harness-tui (1)

| Pull request | What | At |
|---|---|---|
| [#3463](https://github.com/iii-hq/workers/pull/3463) | fix(harness-tui): the hint for an approval card names the keys it has | `9ade8875e8` |

## identity-oidc (1)

| Pull request | What | At |
|---|---|---|
| [#3536](https://github.com/iii-hq/workers/pull/3536) | feat(identity-oidc): people join a team with their company account (OpenID Connect) | `18db077c79` |

## judge (1)

| Pull request | What | At |
|---|---|---|
| [#3545](https://github.com/iii-hq/workers/pull/3545) | Worker pages ask the engine for the functions they show, not for all | `ecf1d03b88` |

## notifications (1)

| Pull request | What | At |
|---|---|---|
| [#3469](https://github.com/iii-hq/workers/pull/3469) | feat(notifications): agents, schedules and workers can tell the person something | `685dc1baa7` |

## onepassword (1)

| Pull request | What | At |
|---|---|---|
| [#3333](https://github.com/iii-hq/workers/pull/3333) | feat(onepassword): keep the secrets worker's values in a 1Password vault | `4ff072dc1b` |

## pnpm-lock.yaml (1)

| Pull request | What | At |
|---|---|---|
| [#2965](https://github.com/iii-hq/workers/pull/2965) | build: the worker pages type check with TypeScript 7 | `88cec028d9` |

## provider-anthropic (1)

| Pull request | What | At |
|---|---|---|
| [#2979](https://github.com/iii-hq/workers/pull/2979) | feat(provider-openai,provider-anthropic): a gateway with no account left is a usage limit | `00e55112c3` |

## provider-antigravity (1)

| Pull request | What | At |
|---|---|---|
| [#2905](https://github.com/iii-hq/workers/pull/2905) | feat(providers): declare which chat inputs each route maps | `7569487219` |

## provider-command-code (1)

| Pull request | What | At |
|---|---|---|
| [#2904](https://github.com/iii-hq/workers/pull/2904) | fix(provider-command-code): send the session ID Command Code requires | `a4b451edc9` |

## provider-openrouter (1)

| Pull request | What | At |
|---|---|---|
| [#2920](https://github.com/iii-hq/workers/pull/2920) | feat(providers): "Default" is the model's own effort with every provider | `adf2fc09a1` |

## rbac-proxy (1)

| Pull request | What | At |
|---|---|---|
| [#3579](https://github.com/iii-hq/workers/pull/3579) | feat(rbac-proxy): end the sessions of one key at once | `7bb81b2086` |

## reader (1)

| Pull request | What | At |
|---|---|---|
| [#3346](https://github.com/iii-hq/workers/pull/3346) | feat(reader): web::fetch reads PDFs and office files | `a627de4f94` |

## secrets (1)

| Pull request | What | At |
|---|---|---|
| [#3049](https://github.com/iii-hq/workers/pull/3049) | feat(secrets): values that one worker may read once | `ac1fc4b725` |

## template (1)

| Pull request | What | At |
|---|---|---|
| [#3616](https://github.com/iii-hq/workers/pull/3616) | docs(template): a worker page says whose it is | `fedebf72b6` |

## web (1)

| Pull request | What | At |
|---|---|---|
| [#2646](https://github.com/iii-hq/workers/pull/2646) | feat(llm-router,ade): Default says which effort it stands for | `9ee7baef58` |

## workflow (1)

| Pull request | What | At |
|---|---|---|
| [#2757](https://github.com/iii-hq/workers/pull/2757) | feat(workflow,harness): a node can run in another harness | `8ed25384a6` |

## worktree (1)

| Pull request | What | At |
|---|---|---|
| [#3600](https://github.com/iii-hq/workers/pull/3600) | fix(worktree): new files keep a worktree whatever git is set to show | `4442a85d88` |
