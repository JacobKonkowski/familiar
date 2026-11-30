// Mirrors `familiar_core::Event` and the app's `Status`, as serialized by serde.

export type AssistantState = "loading" | "asleep" | "listening" | "thinking" | "speaking";

export type AssistantEvent =
  | { type: "ready"; microphone: string; wake_phrase: string }
  | { type: "state"; state: AssistantState }
  | { type: "mic_level"; level: number }
  | { type: "wake"; phrase: string }
  | { type: "heard"; text: string; seconds: number }
  | { type: "muted"; muted: boolean }
  | { type: "error"; message: string };

export interface Status {
  state: AssistantState;
  microphone: string | null;
  wake_phrase: string | null;
  muted: boolean;
  error: string | null;
}

/** The channel the backend emits `AssistantEvent`s on. */
export const EVENTS = "familiar";
