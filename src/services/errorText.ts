// The backend rejects with a sentence written for the user. Anything else, such as a
// failed schema check, is a fault in the app whose details only help a developer.
export function errorText(error: unknown): string {
  if (typeof error === 'string') return error;
  console.error(error);
  return 'Something went wrong in StreamVault. Try again, and restart the app if it keeps happening.';
}
