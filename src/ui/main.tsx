import React from 'react';
import ReactDOM from 'react-dom/client';
import { App } from './App.js';
import { pickUpKey } from './lib/access.js';
import './index.css';

// A link's key moves out of the address bar before the first request.
pickUpKey();

const rootEl = document.getElementById('root');
if (!rootEl) {
  throw new Error('Root element #root not found in index.html');
}

ReactDOM.createRoot(rootEl).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);