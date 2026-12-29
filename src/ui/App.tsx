import { useEffect, useState } from 'react';
import { Dashboard } from './components/Dashboard.js';
import { fetchHealth, isShutdownNotice } from './lib/api.js';

function ServerStoppedScreen() {
  return (
    <main className="flex min-h-screen items-center justify-center bg-surface-950 px-6 text-zinc-100">
      <div className="text-center">
        <div className="mx-auto mb-5 flex h-12 w-12 items-center justify-center rounded-full bg-surface-800 ring-1 ring-surface-700">
          <svg width="28" height="28" viewBox="0 0 32 32" aria-hidden="true" className="opacity-70">
            <path d="M4 9.33c6.67 0 8 13.34 14.67 13.34 4 0 5.33-4 9.33-4" stroke="#67E8F9" strokeWidth="3.4" fill="none" strokeLinecap="round" />
            <path d="M4 16h24" stroke="#67E8F9" strokeWidth="3.4" strokeLinecap="round" opacity=".55" />
          </svg>
        </div>
        <h1 className="text-lg font-semibold tracking-tight text-zinc-100">LLMQuota Server stopped</h1>
        <p className="mt-2 text-sm text-zinc-400">You can close this window now.</p>
      </div>
    </main>
  );
}

export function App() {
  const [stopped, setStopped] = useState(false);

  useEffect(() => {
    if (stopped) return;
    let cancelled = false;
    let timer = 0;
    const check = async () => {
      try {
        const h = await fetchHealth();
        if (cancelled) return;
        if (isShutdownNotice(h)) {
          setStopped(true);
          return;
        }
      } catch {
        // Transient errors or restarts keep the dashboard as-is.
      }
      if (!cancelled) timer = window.setTimeout(check, 1000);
    };
    timer = window.setTimeout(check, 1000);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [stopped]);

  if (stopped) return <ServerStoppedScreen />;
  return <Dashboard />;
}
