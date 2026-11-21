export interface LoginResponse {
  message: string
  user_id: number
}

export type LoginErrorKind = 'invalid-input' | 'invalid-credentials' | 'server' | 'network'

export class LoginError extends Error {
  readonly kind: LoginErrorKind

  constructor(kind: LoginErrorKind) {
    super(kind)
    this.name = 'LoginError'
    this.kind = kind
  }
}

/** Submit credentials to the same-origin API; the session stays in its HttpOnly cookie. */
export async function login(email: string, password: string): Promise<LoginResponse> {
  let response: Response

  try {
    response = await fetch('/api/login', {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/json' },
      // The browser handles the HttpOnly session cookie; frontend code never reads it.
      body: JSON.stringify({ email, password }),
    })
  } catch {
    throw new LoginError('network')
  }

  if (response.status === 400) throw new LoginError('invalid-input')
  if (response.status === 401) throw new LoginError('invalid-credentials')
  if (!response.ok) throw new LoginError('server')

  try {
    return (await response.json()) as LoginResponse
  } catch {
    throw new LoginError('server')
  }
}
