import { createSignal } from "solid-js";

/** Id of the decision shown in the drawer: the drawer code itself loads only when one opens. */
export const [openDecision, setOpenDecision] = createSignal<string | null>(null);

/** The batch review: the decisions that wait, one by one, on the decision screen. */
export const [reviewing, setReviewing] = createSignal(false);

/** The project whose questions the review walks through; `null` walks through all of them. */
export const [reviewScope, setReviewScope] = createSignal<string | null>(null);

/** Whether `d` is settled on the decision screen: an answer the recommendation gives, with no text to edit. */
export function onScreen(d: { kind: string; detail: { kind: string; proposal?: unknown } }): boolean {
  return (
    ["delivery", "budget", "trust", "permission", "question", "scoping"].includes(d.kind) &&
    !(d.detail.kind === "permission" && d.detail.proposal != null)
  );
}

/** A phone opens the screen for every decision it can settle; a wide window keeps the drawer. */
export const onPhone = (): boolean => matchMedia("(max-width: 640px)").matches;
