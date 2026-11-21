import { useState, type SubmitEvent } from 'react'
import { LoginError, login } from './services/auth'

const MAX_CHARACTERS = 128

function limitCharacters(value: string): string {
  return Array.from(value).slice(0, MAX_CHARACTERS).join('')
}

function App() {
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [success, setSuccess] = useState(false)

  async function handleSubmit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault()
    setError('')
    if (!email.trim() || !password) {
      setError('Enter your email and password.')
      return
    }
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
      setError('Enter a valid email address.')
      return
    }
    setBusy(true)
    try {
      await login(email.trim(), password)
      setSuccess(true)
    } catch (cause) {
      if (cause instanceof LoginError) {
        const messages = {
          'invalid-input': 'Check your email and password, then try again.',
          'invalid-credentials': 'Email or password is incorrect.',
          server: 'We couldn’t sign you in right now. Try again later.',
          network: 'Could not connect. Check your connection and try again.',
        }
        setError(messages[cause.kind])
      } else setError('Something went wrong. Please try again.')
    } finally {
      setBusy(false)
    }
  }

  return (
    <main className="grid min-h-screen items-center justify-items-end bg-[#f4f6fb] bg-[url('/Boxes.png')] bg-cover bg-center bg-no-repeat p-30">
      <section className="w-full max-w-[420px] rounded-[18px] border border-[#e2e7f0] bg-white p-6 shadow-[0_18px_55px_#17255412] sm:p-10" aria-labelledby="login-title">
        <div className="grid size-11 place-items-center rounded-[13px] bg-[#273d91] text-[22px] font-extrabold text-white" aria-hidden="true">S</div>
        <p className="mb-2 mt-5 text-xs font-bold tracking-[.16em] text-[#5368b5]">SIRIUS</p>
        <h1 id="login-title" className="text-[30px] font-bold tracking-tight text-[#19213a]">Welcome back</h1>
        <p className="mb-7 mt-2.5 text-[#65708a]">Sign in to continue to your workspace.</p>
        {success ? <p className="mb-4 rounded-lg bg-[#eaf8ef] px-3.5 py-3 text-sm text-[#17643d]" role="status">You’re signed in.</p> : (
          <form onSubmit={handleSubmit} noValidate aria-busy={busy}>
            <div className="mb-5 grid gap-2">
              <label htmlFor="email">Email</label>
              <input className="h-12 w-full rounded-[9px] border border-[#cbd2e0] px-3.5 text-[#1c2540] focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-[#8195f4]" id="email" name="email" type="email" autoComplete="username" required value={email} onChange={e => setEmail(limitCharacters(e.target.value))} />
            </div>
            <div className="mb-5 grid gap-2">
              <label htmlFor="password">Password</label>
              <input className="h-12 w-full rounded-[9px] border border-[#cbd2e0] px-3.5 text-[#1c2540] focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-[#8195f4]" id="password" name="password" type="password" autoComplete="current-password" required value={password} onChange={e => setPassword(limitCharacters(e.target.value))} />
            </div>
            {error && <p className="mb-4 rounded-lg bg-[#fff0f0] px-3.5 py-3 text-sm text-[#982d35]" role="alert" aria-live="assertive" aria-atomic="true">{error}</p>}
            {busy && <p className="sr-only" role="status" aria-live="polite">Signing in. Please wait.</p>}
            <button className="h-12 w-full rounded-[9px] bg-[#344fae] font-bold text-white hover:bg-[#293f91] focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-[#8195f4] disabled:cursor-wait disabled:opacity-65" type="submit" disabled={busy}>{busy ? 'Signing in…' : 'Sign in'}</button>
          </form>
        )}
      </section>
    </main>
  )
}

export default App
