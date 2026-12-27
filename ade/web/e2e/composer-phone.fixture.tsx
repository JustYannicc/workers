import { StrictMode, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { Composer } from '../src/components/chat/Composer'
import { TooltipProvider } from '../src/components/shadcn/tooltip'
import '../src/index.css'

const noop = () => {}
const MODEL = 'anthropic::claude-sonnet-5-6'

/** Stands in for the voice worker's microphone, with its class names. */
function Microphone() {
  const [presses, setPresses] = useState(0)
  return (
    <span className="voice-composer-action">
      <button
        type="button"
        aria-label="Dictate"
        className="voice-composer-btn"
        data-presses={presses}
        onClick={() => setPresses((n) => n + 1)}
      >
        mic
      </button>
    </span>
  )
}

/** A started chat on a phone: a long conversation above its message box. */
function Chat() {
  const [mode, setMode] = useState<'manual' | 'auto' | 'full'>('manual')
  const [sent, setSent] = useState<string[]>([])
  const [microphone, showMicrophone] = useState(true)
  Object.assign(window, { setPermissions: setMode, showMicrophone })
  return (
    <section
      data-chat-session-id="chat"
      className="conversation-surface flex h-dvh flex-col"
    >
      <div
        data-testid="conversation"
        className="min-h-0 flex-1 overflow-y-auto"
      >
        {Array.from({ length: 60 }, (_, line) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: the lines never move
          <p key={line}>Line {line} of the conversation</p>
        ))}
        <output data-testid="sent">{sent.join('|')}</output>
      </div>
      <footer className="px-3 pb-3">
        <Composer
          sessionId="chat"
          model={MODEL}
          modelOptions={[{ id: MODEL, label: 'Claude Sonnet 5.6' }]}
          permissionMode={mode}
          thinkingLevel="default"
          composerActions={microphone ? <Microphone /> : null}
          onModelChange={noop}
          onThinkingLevelChange={noop}
          onPermissionModeChange={setMode}
          onSubmit={({ text }) => setSent((all) => [...all, text])}
        />
      </footer>
    </section>
  )
}

createRoot(document.getElementById('root') as HTMLElement).render(
  <StrictMode>
    <TooltipProvider>
      <Chat />
    </TooltipProvider>
  </StrictMode>,
)
