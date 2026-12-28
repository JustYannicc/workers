# Changelog

## Unreleased

### Added

- **Voice can use the words of a dictionary.** Name a trusted worker that serves
  `dictionary::list` under **Dictionary** in the settings, or set
  `dictionary: { worker: words }`. Its words go to the transcription service as
  hints, replace what was misheard and say how a word is pronounced. Off by
  default: the worker can change dictated text in any app and what a call sends to
  the agent. **Before going back to an older version, clear the field and save,
  and take `dictionary` out of any seed file.** Older versions do not start while
  the key is in the saved settings, also when the dictionary worker is gone, and
  ignore the whole of a seed file that has it.
- **`voice::cleanup`: the clean-up of a dictation, for a text an app already
  has.** It takes `text`, and `hints`, `agreed` and `cleanup` as
  `voice::dictation::stop` does, and answers `text`, `raw_text`, `cleanup_model`,
  `cleanup_error` and `cleanup_problem` with the same meaning. The model, the
  settings and the comparison with what was said are the same; the dictionary's
  replacements are not made, only a dictation has them. `text` can always
  be used: it is the one that was sent when nothing good comes of the clean-up.
  A text of over 5952 characters or 3000 words is not sent, and `cleanup_error`
  says so.
- **`voice::voices::sample` answers `text`**, the sentence it reads, so that a
  screen can show the words as they are said.
- **`agreed`: a call brings the yeses of its person.** `voice::dictation::start`
  and `stop`, `voice::transcribe`, `voice::speak` and `voice::call::start` take
  the ids of the services the person said yes to. Any other is refused with
  `not_agreed` before anything is sent, and in `stop` the words come as they were
  said, with `cleanup_problem`. Without the field all is as before.

### Changed

- **The error of a speech service names only codes and fields that Voice knows**,
  in the log too and also without a dictionary. Any other could repeat the text or
  the words of the dictionary.
- **A dictation with a step of a pipe in it says why its text stays as it was
  said**: `cleanup_problem` has the code `stays_on_engine` and offers no yes, also
  when `agreed` names nobody. It said `not_agreed`, and a yes would have changed
  nothing. Its sentence says that a step "had a part in" the dictation, which is
  true of `voice::cleanup` too.
- **`voice::choices::list` with a `language` offers the voice of Piper that reads
  it**, with the sizes of that voice, while something else reads. It was the
  configured one, in Brazilian Portuguese at first. `voice::choices::set` keeps the
  configured voice when none is named, so send the one that was shown. Where
  several read the language as well, Amy, Thorsten and Siwis come first, also in
  the refusal of a missing voice.
- **The text of a dictation that a step of `fp::pipe` or `fp::batch` opened or
  ends is not sent to a chat model outside the engine.** It stays as it was said,
  and `cleanup_error` says why. A model on the engine's own machine tidies it as
  before.
- **A dictation in which no word was understood says so.** `text` is empty as
  before, and `voice::dictation::stop` now answers `problem` with the code
  `no_words`. A quick tap without speech stays silent.
- **A pipe no longer reads aloud, transcribes or starts a dictation through a
  service or another address.** `voice::speak`, `voice::transcribe` and
  `voice::dictation::start` are refused as steps of `fp::pipe` and `fp::batch`
  while `tts.backend` (reading) or `stt.backend` (listening) is `router` or
  `openai`, a server of your own included: with a yes to the pipe, the text or
  the sound went there without a question, and may be charged. A routine that
  did this stops with an error that says so. To go on, call the function by
  itself, as the target of the schedule or of the observer instead of a step, or
  choose a voice or a model on this engine: with those nothing changes.
- **`voice::models::download` asks for the size outside the ADE and the iii
  app.** From an agent, `iii call` or another worker it takes `id` and
  `size` (`iii call voice::models::download id=whisper-tiny size="78 MB"`), as
  `voice::models::list` has it in `download_size`. Without them it brings
  nothing and says what to repeat. A script that downloads a model needs the new
  field.
- **Models are not downloaded or removed by a step** of `fp::pipe` or
  `fp::batch`: call `voice::models::download` and `voice::models::remove` by
  themselves.
- **Voice chat pins the router provider** shown when you turn it on.
  An empty model keeps the provider's default. A bare ID needs a single
  provider. If Voice cannot identify one, the button says why it is disabled.
  Choose `provider::model` or read manually. Automatic presets need a worker
  voice and qualified models for every reachable attempt, including fallbacks.

### Fixed

- **A German dictation is cleaned up.** The comparison with what was said knew
  Portuguese, English and Spanish words, so most good German replies were refused
  ("ähm schick das an Anna nein an Paul" stayed as it was), and some bad ones got
  through: "fünfzig" for "fünfzehn", "einen" for "keinen". It now knows German
  fillers, corrections, denials, numbers, times and days.
- **A yes can be given to a server with a long address.** The refusal of a call with
  `agreed` could name the service "agreed" in the place of its id.
- **A dictation no longer makes a caller without a name wait 5 seconds** at its
  start and again at its end. Such a caller is a client without an SDK. Now it
  starts within a quarter of a second, and only a text that would go to a service
  waits at the end.
- **The settings can be saved after the engine alone starts again.** The engine
  keeps the settings and not their schema, so it refused every change until
  Voice was started again too. Voice brings the schema as soon as it is back,
  and reads the settings again.
- **A cleaned dictation keeps its numbers.** "Um vírgula cinco por cento" could
  come back as "15%", and half an hour, May, two weeks, the day after tomorrow or
  next month as another time or date. What can't be told goes as it was said.
  The README lists what still gets through.
