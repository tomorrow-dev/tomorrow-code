import { expect, test } from "vitest";
import { debouncer, reportOf } from "./clientErrors";

test("the report holds the message, a short stack and the page", () => {
  const e = new Error("boom");
  e.stack = Array.from({ length: 30 }, (_, n) => `at f${n}`).join("\n");
  const r = reportOf(e, "/systeme");
  expect(r.message).toBe("boom");
  expect(r.page).toBe("/systeme");
  expect(r.stack.split("\n")).toHaveLength(6);
  expect(reportOf("text", "/").message).toBe("text");
});

test("the same message is sent once in a while, the others at once", () => {
  let t = 0;
  const allow = debouncer(() => t);
  expect(allow("a")).toBe(true);
  expect(allow("a")).toBe(false);
  expect(allow("b")).toBe(true);
  t = 11_000;
  expect(allow("a")).toBe(true);
});
