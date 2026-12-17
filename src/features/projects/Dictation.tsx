import { useEffect, useRef, useState } from "react";
import { Mic, Square } from "lucide-react";

type Speech = {
  start(): void;
  abort(): void;
  onresult: ((event: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null;
  onerror: (() => void) | null;
  onend: (() => void) | null;
};
type SpeechHost = Window & { SpeechRecognition?: new () => Speech; webkitSpeechRecognition?: new () => Speech };

export function Dictation({ onText, onError }: { onText: (text: string) => void; onError: (error: string) => void }) {
  const host = window as SpeechHost;
  const Recognition = host.SpeechRecognition ?? host.webkitSpeechRecognition;
  const active = useRef<Speech | null>(null);
  const [listening, setListening] = useState(false);
  function cancel() {
    const session = active.current;
    if (!session) return;
    session.onresult = session.onend = session.onerror = null;
    session.abort();
    active.current = null;
  }
  useEffect(() => cancel, []);
  if (!Recognition) return null;

  function toggle() {
    if (active.current) { cancel(); setListening(false); return; }
    if (!Recognition || !window.confirm("Use the system speech recognition service? Your device may send audio to its speech provider for transcription.")) return;
    function failed() {
      onError("Dictation unavailable. Check speech support and microphone permissions, or type your goal.");
      setListening(false);
    }
    try {
      const session = new Recognition();
      active.current = session;
      session.onresult = (event) => onText(event.results[0][0].transcript);
      session.onerror = failed;
      session.onend = () => { active.current = null; setListening(false); };
      session.start();
      setListening(true);
    } catch { active.current = null; failed(); }
  }
  return <button type="button" aria-label={listening ? "Cancel dictation" : "Dictate goal"} title="Dictate goal" onClick={toggle}>
    {listening ? <><Square size={14} />Listening…</> : <Mic size={15} />}
  </button>;
}
