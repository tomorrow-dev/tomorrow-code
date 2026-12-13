import type { Act } from "./ActionMenu";

/** The types of objects that carry actions; each declares them once, here, through `defineActions`. */
export type Kind =
  | "session"
  | "session_page"
  | "sessions"
  | "ticket"
  | "decision"
  | "file"
  | "files"
  | "code"
  | "turn"
  | "project"
  | "pr"
  | "nav"
  | "group"
  | "tool"
  | "snippet"
  | "changed"
  | "journal"
  | "column"
  | "artifact"
  | "extension"
  | "capacity"
  | "notification"
  | "account";

const kinds = new Map<Kind, unknown>();

/**
 * The registry of actions (ADR 0024): the actions of a type of object, declared once with their label, icon, keys,
 * condition and effect. The right click, the long press, the "⋯" button and the palette all draw from it.
 */
export function defineActions<A extends unknown[]>(kind: Kind, of: (...a: A) => Act[]): (...a: A) => Act[] {
  kinds.set(kind, of);
  return of;
}

/** The kinds declared so far, for the tests and the palette. */
export const declaredKinds = (): Kind[] => [...kinds.keys()];
