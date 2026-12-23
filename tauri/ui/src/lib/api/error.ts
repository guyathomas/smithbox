import type { AppError, ErrorCode } from '../../bindings/contract'

/** Why a command failed. Show `message`; decide by `code`. */
export class ApiError extends Error {
  override readonly name = 'ApiError'
  readonly code: ErrorCode
  readonly details: string | null

  constructor(error: AppError) {
    super(error.message)
    this.code = error.code
    this.details = error.details
  }

  /** Makes one of whatever a transport failed with. */
  static from(error: unknown): ApiError {
    if (error instanceof ApiError) return error
    if (isAppError(error)) return new ApiError(error)
    const text = error instanceof Error ? error.message : String(error)
    return new ApiError({ code: 'Internal', message: text, details: null })
  }
}

function isAppError(error: unknown): error is AppError {
  return typeof error === 'object' && error !== null && 'code' in error && 'message' in error && 'details' in error
}
