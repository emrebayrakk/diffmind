import React from 'react';
import ReactDOM from 'react-dom/client';
import { App } from '@/app/App';
import '@/styles/index.css';

async function start() {
  // Development-only demo mode (no Tauri runtime): http://localhost:1420/?demo
  if (import.meta.env.DEV && new URLSearchParams(window.location.search).has('demo')) {
    const { installDemoIpc } = await import('./demo/mockIpc.js');
    installDemoIpc();
  }
  ReactDOM.createRoot(document.getElementById('root')).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}

start();
