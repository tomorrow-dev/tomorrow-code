import {
  type ResourceActions,
  type ResourceFetcher,
  type ResourceOptions,
  createResource as solidResource,
} from "solid-js";

/**
 * `createResource` of Solid that suspends only for the first load. Refetched (a poll, a change of its source), it
 * keeps showing the last value until the new one is there: read plainly, a refreshing resource put the page back to
 * the Suspense fallback of the shell, an empty page, and the whole page blinked.
 */
export function createResource<T, R = unknown>(
  fetcher: ResourceFetcher<true, T, R>,
  options?: ResourceOptions<T, true>,
): Steady<T, R>;
export function createResource<T, S, R = unknown>(
  source: S | false | null | undefined | (() => S | false | null | undefined),
  fetcher: ResourceFetcher<S, T, R>,
  options?: ResourceOptions<T, S>,
): Steady<T, R>;
export function createResource(...args: unknown[]): Steady<unknown, unknown> {
  const [raw, actions] = (solidResource as (...a: unknown[]) => [Raw, ResourceActions<unknown, unknown>])(
    ...args,
  );
  // A failed load reads as `undefined`, never throws into the render: the page tells it from `.error`, with an ErrorCard.
  const read = () => (raw.state === "refreshing" ? raw.latest : raw.state === "errored" ? undefined : raw());
  Object.defineProperties(read, {
    state: { get: () => raw.state },
    loading: { get: () => raw.loading },
    error: { get: () => raw.error },
    latest: { get: () => (raw.state === "errored" ? undefined : raw.latest) },
  });
  return [read as Steady<unknown, unknown>[0], actions];
}

interface Raw {
  (): unknown;
  state: string;
  loading: boolean;
  error: unknown;
  latest: unknown;
}

export type Steady<T, R> = [
  (() => T | undefined) & { state: string; loading: boolean; error: unknown; latest: T | undefined },
  ResourceActions<T | undefined, R>,
];
