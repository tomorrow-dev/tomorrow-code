import { For } from "solid-js";
import "./ui.css";

/** `text` with each place it holds `needle` (case ignored) marked. */
export function Mark(props: { text: string; needle: string }) {
  const parts = () => {
    const n = props.needle.trim();
    if (!n) return [props.text];
    const re = new RegExp(`(${n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")})`, "gi");
    return props.text.split(re);
  };
  return <For each={parts()}>{(p, i) => (i() % 2 === 1 ? <mark>{p}</mark> : p)}</For>;
}
